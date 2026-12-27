//! Efectos nativos en CPU sobre frames RGBA.
//!
//! # Responsabilidad
//!
//! Aplicar la cadena de efectos de una capa antes de mezclarla. Cada efecto es
//! una función pura sobre `Frame` con parámetros normalizados 0 .. 1.
//!
//! # Reglas
//!
//! - Depende de `project-model`, `render-graph` y `diagnostics`.
//! - Ningún efecto cambia el tamaño del frame.
//! - El coste está acotado y es proporcional al número de píxeles.

use project_model::{EffectConfig, EffectKind};
use rayon::prelude::*;
use render_graph::{Frame, sample_bilinear};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Preset declarativo de un plugin externo (`plugins/<nombre>.json`).
#[derive(Debug, Clone, serde::Deserialize)]
struct PluginPreset {
    #[serde(default = "one")]
    exposure: f32,
    #[serde(default = "one")]
    contrast: f32,
    #[serde(default = "one")]
    saturation: f32,
    #[serde(default = "white")]
    tint: [f32; 3],
    #[serde(default = "one")]
    mix: f32,
}

fn one() -> f32 {
    1.0
}

fn white() -> [f32; 3] {
    [1.0; 3]
}

impl Default for PluginPreset {
    fn default() -> Self {
        Self {
            exposure: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            tint: [1.0; 3],
            mix: 1.0,
        }
    }
}

impl PluginPreset {
    fn apply(&self, mut p: [f32; 3], strength: f32) -> [f32; 3] {
        let luma = p[0] * 0.299 + p[1] * 0.587 + p[2] * 0.114;
        for channel in &mut p {
            let saturated = luma + (*channel - luma) * self.saturation;
            let exposed = saturated * self.exposure;
            *channel = (exposed - 0.5) * self.contrast + 0.5;
        }
        for (channel, tint) in p.iter_mut().zip(self.tint) {
            *channel *= tint;
        }
        [
            (p[0] * strength).clamp(0.0, 1.0),
            (p[1] * strength).clamp(0.0, 1.0),
            (p[2] * strength).clamp(0.0, 1.0),
        ]
    }
}

fn plugin_cache() -> &'static Mutex<HashMap<String, Option<PluginPreset>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<PluginPreset>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn load_plugin(name: &str) -> Option<PluginPreset> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '))
    {
        return None;
    }
    let mut cache = plugin_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(entry) = cache.get(name) {
        return entry.clone();
    }
    let path = diagnostics::data_dir()
        .join("plugins")
        .join(format!("{name}.json"));
    let preset = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<PluginPreset>(&text).ok());
    cache.insert(name.to_owned(), preset.clone());
    preset
}

/// Aplica una ranura de efecto si está activada.
pub fn apply(frame: &mut Frame, config: &EffectConfig) {
    if !config.enabled {
        return;
    }
    match config.kind {
        EffectKind::BrightnessContrast => brightness_contrast(frame, config.amount, config.amount2),
        EffectKind::Saturation => saturation(frame, config.amount),
        EffectKind::HueShift => hue_shift(frame, config.amount),
        EffectKind::Blur => box_blur(frame, blur_radius(config.amount)),
        EffectKind::Pixelate => pixelate(frame, pixel_block(config.amount)),
        EffectKind::Invert => invert(frame, config.amount),
        EffectKind::Tint => tint(frame, config.amount, config.amount2),
        EffectKind::Posterize => posterize(frame, posterize_levels(config.amount)),
        EffectKind::Kaleidoscope => kaleidoscope(frame, config.amount, config.amount2),
        EffectKind::ChromaShift => chroma_shift(frame, config.amount),
        EffectKind::Edge => edge(frame, config.amount),
        EffectKind::Mirror => mirror(frame, config.amount),
        EffectKind::Plugin => {
            if let Some(name) = &config.plugin
                && let Some(preset) = load_plugin(name)
            {
                plugin_effect(frame, &preset, config.amount);
            }
        }
    }
}

/// Aplica una cadena completa en orden.
pub fn apply_chain(frame: &mut Frame, chain: &[EffectConfig]) {
    for config in chain {
        apply(frame, config);
    }
}

fn plugin_effect(frame: &mut Frame, preset: &PluginPreset, strength: f32) {
    let weight = strength.clamp(0.0, 1.0) * preset.mix.clamp(0.0, 1.0);
    if weight <= 0.0 {
        return;
    }
    let preset = preset.clone();
    for_each_pixel(frame, move |p| {
        let out = preset.apply([p[0], p[1], p[2]], weight);
        [out[0], out[1], out[2], p[3]]
    });
}

fn for_each_pixel(frame: &mut Frame, f: impl Fn([f32; 4]) -> [f32; 4] + Sync + Send) {
    let stride = (frame.width as usize) * 4;
    frame.data.par_chunks_mut(stride).for_each(|line| {
        for px in line.chunks_exact_mut(4) {
            let out = f([
                f32::from(px[0]) / 255.0,
                f32::from(px[1]) / 255.0,
                f32::from(px[2]) / 255.0,
                f32::from(px[3]) / 255.0,
            ]);
            px[0] = to_u8(out[0]);
            px[1] = to_u8(out[1]);
            px[2] = to_u8(out[2]);
            px[3] = to_u8(out[3]);
        }
    });
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn brightness_contrast(frame: &mut Frame, brightness: f32, contrast: f32) {
    let b = (brightness * 2.0 - 1.0) * 0.5;
    let c = 0.5 + contrast * 1.5;
    for_each_pixel(frame, move |p| {
        [
            ((p[0] - 0.5) * c + 0.5 + b).clamp(0.0, 1.0),
            ((p[1] - 0.5) * c + 0.5 + b).clamp(0.0, 1.0),
            ((p[2] - 0.5) * c + 0.5 + b).clamp(0.0, 1.0),
            p[3],
        ]
    });
}

fn saturation(frame: &mut Frame, amount: f32) {
    let s = amount * 2.0;
    for_each_pixel(frame, move |p| {
        let luma = p[0] * 0.299 + p[1] * 0.587 + p[2] * 0.114;
        [
            (luma + (p[0] - luma) * s).clamp(0.0, 1.0),
            (luma + (p[1] - luma) * s).clamp(0.0, 1.0),
            (luma + (p[2] - luma) * s).clamp(0.0, 1.0),
            p[3],
        ]
    });
}

fn hue_shift(frame: &mut Frame, amount: f32) {
    let angle = amount * std::f32::consts::TAU;
    let (sin, cos) = angle.sin_cos();
    let m = [
        0.213 + cos * 0.787 - sin * 0.213,
        0.715 - cos * 0.715 - sin * 0.715,
        0.072 - cos * 0.072 + sin * 0.928,
        0.213 - cos * 0.213 + sin * 0.143,
        0.715 + cos * 0.285 + sin * 0.140,
        0.072 - cos * 0.072 - sin * 0.283,
        0.213 - cos * 0.213 - sin * 0.787,
        0.715 - cos * 0.715 + sin * 0.715,
        0.072 + cos * 0.928 + sin * 0.072,
    ];
    for_each_pixel(frame, move |p| {
        [
            (p[0] * m[0] + p[1] * m[1] + p[2] * m[2]).clamp(0.0, 1.0),
            (p[0] * m[3] + p[1] * m[4] + p[2] * m[5]).clamp(0.0, 1.0),
            (p[0] * m[6] + p[1] * m[7] + p[2] * m[8]).clamp(0.0, 1.0),
            p[3],
        ]
    });
}

fn invert(frame: &mut Frame, amount: f32) {
    let m = amount.clamp(0.0, 1.0);
    for_each_pixel(frame, move |p| {
        [
            p[0] * (1.0 - m) + (1.0 - p[0]) * m,
            p[1] * (1.0 - m) + (1.0 - p[1]) * m,
            p[2] * (1.0 - m) + (1.0 - p[2]) * m,
            p[3],
        ]
    });
}

fn tint(frame: &mut Frame, hue: f32, strength: f32) {
    let color = hsv_to_rgb(hue * 360.0, 1.0, 1.0);
    let s = strength.clamp(0.0, 1.0);
    let mix = [
        1.0 - s + color[0] * s,
        1.0 - s + color[1] * s,
        1.0 - s + color[2] * s,
    ];
    for_each_pixel(frame, move |p| {
        [
            (p[0] * mix[0]).clamp(0.0, 1.0),
            (p[1] * mix[1]).clamp(0.0, 1.0),
            (p[2] * mix[2]).clamp(0.0, 1.0),
            p[3],
        ]
    });
}

fn posterize(frame: &mut Frame, levels: u8) {
    let n = f32::from(levels.max(2) - 1);
    for_each_pixel(frame, move |p| {
        [
            (p[0] * n).round() / n,
            (p[1] * n).round() / n,
            (p[2] * n).round() / n,
            p[3],
        ]
    });
}

fn kaleidoscope(frame: &mut Frame, amount: f32, rotation: f32) {
    let w = frame.width;
    let h = frame.height;
    if w == 0 || h == 0 {
        return;
    }
    let segments = 2.0 + (amount.clamp(0.0, 1.0) * 10.0).round();
    let wedge = std::f32::consts::TAU / segments;
    let center_x = w as f32 * 0.5;
    let center_y = h as f32 * 0.5;
    let rot = rotation * std::f32::consts::TAU;
    let src = frame.clone();
    let stride = (w as usize) * 4;
    frame
        .data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, line)| {
            let dy = y as f32 + 0.5 - center_y;
            for (x, px) in line.chunks_exact_mut(4).enumerate() {
                let dx = x as f32 + 0.5 - center_x;
                let radius = (dx * dx + dy * dy).sqrt();
                let angle = dy.atan2(dx) + rot;
                let folded = angle.rem_euclid(wedge);
                let sector = (angle / wedge).floor() as i32;
                let a = if sector.rem_euclid(2) == 1 {
                    wedge - folded
                } else {
                    folded
                };
                let sx = center_x + radius * a.cos() - 0.5;
                let sy = center_y + radius * a.sin() - 0.5;
                px.copy_from_slice(&sample_bilinear(&src, sx, sy));
            }
        });
}

fn chroma_shift(frame: &mut Frame, amount: f32) {
    let w = frame.width;
    if w == 0 {
        return;
    }
    let offset = (amount.clamp(0.0, 1.0) * 24.0).round() as i32;
    if offset == 0 {
        return;
    }
    let src = frame.clone();
    let stride = (w as usize) * 4;
    frame
        .data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, line)| {
            for (x, px) in line.chunks_exact_mut(4).enumerate() {
                let red = src.get_clamped(x as i32 - offset, y as i32);
                let blue = src.get_clamped(x as i32 + offset, y as i32);
                px[0] = red[0];
                px[2] = blue[2];
            }
        });
}

fn edge(frame: &mut Frame, amount: f32) {
    let w = frame.width as i32;
    let h = frame.height as i32;
    if w == 0 || h == 0 {
        return;
    }
    let strength = 1.0 + amount.clamp(0.0, 1.0) * 4.0;
    let src = frame.clone();
    let stride = frame.width as usize * 4;
    frame
        .data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, line)| {
            for (x, px) in line.chunks_exact_mut(4).enumerate() {
                let luma = |sx: i32, sy: i32| {
                    let p = src.get_clamped(sx, sy);
                    p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114
                };
                let gx = luma(x as i32 + 1, y as i32 - 1)
                    + 2.0 * luma(x as i32 + 1, y as i32)
                    + luma(x as i32 + 1, y as i32 + 1)
                    - luma(x as i32 - 1, y as i32 - 1)
                    - 2.0 * luma(x as i32 - 1, y as i32)
                    - luma(x as i32 - 1, y as i32 + 1);
                let gy = luma(x as i32 - 1, y as i32 + 1)
                    + 2.0 * luma(x as i32, y as i32 + 1)
                    + luma(x as i32 + 1, y as i32 + 1)
                    - luma(x as i32 - 1, y as i32 - 1)
                    - 2.0 * luma(x as i32, y as i32 - 1)
                    - luma(x as i32 + 1, y as i32 - 1);
                let magnitude = ((gx * gx + gy * gy).sqrt() * strength).clamp(0.0, 255.0) as u8;
                px[0] = magnitude;
                px[1] = magnitude;
                px[2] = magnitude;
            }
        });
}

fn mirror(frame: &mut Frame, axis: f32) {
    let w = frame.width;
    if w == 0 {
        return;
    }
    let axis = (axis.clamp(0.05, 0.95) * w as f32).round() as i32;
    let src = frame.clone();
    let stride = (w as usize) * 4;
    frame
        .data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, line)| {
            for (x, px) in line.chunks_exact_mut(4).enumerate() {
                let x = x as i32;
                let sx = if x <= axis {
                    x
                } else {
                    (2 * axis - x).clamp(0, w as i32 - 1)
                };
                px.copy_from_slice(&src.get_clamped(sx, y as i32));
            }
        });
}

fn blur_radius(amount: f32) -> u32 {
    (amount * 24.0).round().clamp(1.0, 24.0) as u32
}

fn pixel_block(amount: f32) -> u32 {
    2 + (amount * 46.0).round() as u32
}

fn posterize_levels(amount: f32) -> u8 {
    (2.0 + amount * 30.0).round() as u8
}

fn pixelate(frame: &mut Frame, block: u32) {
    let block = block.max(2);
    let w = frame.width;
    let h = frame.height;
    let mut out = vec![0u8; frame.data.len()];
    let blocks_x = w.div_ceil(block);
    let blocks_y = h.div_ceil(block);
    let row_bytes = (w as usize) * 4;
    let result: Vec<(usize, [u8; 4])> = (0..blocks_y as usize * blocks_x as usize)
        .into_par_iter()
        .map(|index| {
            let bx = (index % blocks_x as usize) as u32;
            let by = (index / blocks_x as usize) as u32;
            let x0 = bx * block;
            let y0 = by * block;
            let x1 = (x0 + block).min(w);
            let y1 = (y0 + block).min(h);
            let mut acc = [0u32; 4];
            let mut count = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = y as usize * row_bytes + x as usize * 4;
                    for c in 0..4 {
                        acc[c] += u32::from(frame.data[i + c]);
                    }
                    count += 1;
                }
            }
            let count = count.max(1);
            let color = [
                (acc[0] / count) as u8,
                (acc[1] / count) as u8,
                (acc[2] / count) as u8,
                (acc[3] / count) as u8,
            ];
            (index, color)
        })
        .collect();

    for (index, color) in result {
        let bx = (index % blocks_x as usize) as u32;
        let by = (index / blocks_x as usize) as u32;
        let x0 = bx * block;
        let y0 = by * block;
        let x1 = (x0 + block).min(w);
        let y1 = (y0 + block).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y as usize * row_bytes + x as usize * 4;
                out[i..i + 4].copy_from_slice(&color);
            }
        }
    }
    frame.data = out;
}

fn box_blur(frame: &mut Frame, radius: u32) {
    let radius = radius.max(1) as i32;
    let w = frame.width as i32;
    let h = frame.height as i32;
    if w == 0 || h == 0 {
        return;
    }

    // Pasada horizontal.
    let mut temp = vec![0u8; frame.data.len()];
    let stride = (frame.width as usize) * 4;
    temp.par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, line)| {
            let src_row = &frame.data[y * stride..(y + 1) * stride];
            for x in 0..w {
                let mut acc = [0u32; 4];
                let mut count = 0u32;
                for dx in -radius..=radius {
                    let sx = (x + dx).clamp(0, w - 1) as usize;
                    let i = sx * 4;
                    for c in 0..4 {
                        acc[c] += u32::from(src_row[i + c]);
                    }
                    count += 1;
                }
                let o = (x as usize) * 4;
                for c in 0..4 {
                    line[o + c] = (acc[c] / count) as u8;
                }
            }
        });

    // Pasada vertical sobre el temporal.
    frame
        .data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, line)| {
            for x in 0..w as usize {
                let mut acc = [0u32; 4];
                let mut count = 0u32;
                for dy in -radius..=radius {
                    let sy = (y as i32 + dy).clamp(0, h - 1) as usize;
                    let i = sy * stride + x * 4;
                    for c in 0..4 {
                        acc[c] += u32::from(temp[i + c]);
                    }
                    count += 1;
                }
                let o = x * 4;
                for c in 0..4 {
                    line[o + c] = (acc[c] / count) as u8;
                }
            }
        });
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(color: [u8; 4]) -> Frame {
        let mut f = Frame::black(16, 16);
        f.fill(color);
        f
    }

    #[test]
    fn plugin_preset_scales_channels() {
        let preset = PluginPreset {
            exposure: 1.0,
            contrast: 1.0,
            saturation: 0.0,
            tint: [1.0, 1.0, 1.0],
            mix: 1.0,
        };
        let out = preset.apply([1.0, 0.0, 0.0], 1.0);
        assert!((out[0] - out[1]).abs() < 1e-6);
        assert!((out[1] - out[2]).abs() < 1e-6);
        assert!(out[0] > 0.0 && out[0] < 1.0);
    }

    #[test]
    fn plugin_effect_changes_frame_and_keeps_alpha() {
        let mut f = solid([200, 40, 40, 255]);
        let preset = PluginPreset {
            saturation: 0.0,
            ..PluginPreset::default()
        };
        plugin_effect(&mut f, &preset, 1.0);
        let px = f.get_clamped(4, 4);
        assert_eq!(px[3], 255);
        assert!(px[0] == px[1] && px[1] == px[2]);
    }

    #[test]
    fn invert_full_changes_color() {
        let mut f = solid([0, 0, 0, 255]);
        invert(&mut f, 1.0);
        assert_eq!(f.get_clamped(3, 3), [255, 255, 255, 255]);
    }

    #[test]
    fn saturation_zero_is_gray() {
        let mut f = solid([255, 0, 0, 255]);
        saturation(&mut f, 0.0);
        let px = f.get_clamped(4, 4);
        assert!(px[0] == px[1] && px[1] == px[2]);
    }

    #[test]
    fn posterize_quantizes_levels() {
        let mut f = solid([100, 100, 100, 255]);
        posterize(&mut f, 2);
        let px = f.get_clamped(0, 0);
        assert!(px[0] == 0 || px[0] == 255);
    }

    #[test]
    fn pixelate_keeps_size_and_averages() {
        let mut f = Frame::black(20, 20);
        for y in 0..20 {
            for x in 0..20 {
                let v = if x < 10 { 0 } else { 200 };
                f.put(x, y, [v, v, v, 255]);
            }
        }
        pixelate(&mut f, 10);
        assert_eq!(f.get_clamped(2, 2)[0], 0);
        assert_eq!(f.get_clamped(15, 2)[0], 200);
    }

    #[test]
    fn blur_smooths_an_edge() {
        let mut f = Frame::black(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let v = if x < 16 { 0 } else { 255 };
                f.put(x, y, [v, v, v, 255]);
            }
        }
        box_blur(&mut f, 3);
        let px = f.get_clamped(15, 16);
        assert!(px[0] > 0 && px[0] < 255, "px = {px:?}");
    }

    #[test]
    fn disabled_effect_is_noop() {
        let mut f = solid([10, 20, 30, 255]);
        let mut cfg = EffectConfig::new(EffectKind::Invert);
        cfg.enabled = false;
        apply(&mut f, &cfg);
        assert_eq!(f.get_clamped(0, 0), [10, 20, 30, 255]);
    }

    #[test]
    fn kaleidoscope_keeps_size_and_alpha() {
        let mut f = solid([200, 40, 90, 255]);
        kaleidoscope(&mut f, 0.5, 0.0);
        assert_eq!((f.width, f.height), (16, 16));
        assert_eq!(f.get_clamped(8, 8)[3], 255);
    }

    #[test]
    fn chroma_shift_separates_red_and_blue() {
        let mut f = Frame::black(32, 8);
        f.fill([10, 10, 220, 255]);
        chroma_shift(&mut f, 0.5);
        let px = f.get_clamped(0, 0);
        assert_eq!(px[0], 10);
        assert_eq!(px[2], 220);
    }

    #[test]
    fn edge_detects_contrast_and_mirror_folds() {
        let mut f = Frame::black(16, 16);
        for y in 0..16 {
            for x in 0..16 {
                let v = if x < 8 { 0 } else { 255 };
                f.put(x, y, [v, v, v, 255]);
            }
        }
        edge(&mut f, 0.5);
        assert!(f.get_clamped(8, 8)[0] > 0);
        assert_eq!(f.get_clamped(0, 8)[0], 0);

        let mut m = Frame::black(16, 16);
        for y in 0..16 {
            for x in 0..16 {
                let v = if x < 8 { 40 } else { 200 };
                m.put(x, y, [v, v, v, 255]);
            }
        }
        mirror(&mut m, 0.5);
        assert_eq!(m.get_clamped(15, 8)[0], m.get_clamped(0, 8)[0]);
    }
}
