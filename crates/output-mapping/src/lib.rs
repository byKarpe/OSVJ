//! Mapeo de salida: convierte la composición en lienzos de pantalla aplicando
//! cortes (slices), recortes, posiciones y suavizado de bordes.
//!
//! # Responsabilidad
//!
//! Llevar un frame de composición a una o varias salidas físicas con geometría
//! editable, sin depender de la UI ni del backend gráfico.
//!
//! # Reglas
//!
//! - Depende de `project-model`, `render-graph` y `diagnostics`.
//! - Los cortes se dibujan en orden; el último tapa al anterior.
//! - Todo corte se recorta a los límites del lienzo.

use project_model::{OutputConfig, SliceConfig, SliceShape};
use rayon::prelude::*;
use render_graph::{Frame, sample_bilinear};

/// Renderiza una salida completa sobre `canvas`.
///
/// Si el tamaño de `canvas` no coincide con la salida, se reasigna.
pub fn render_output_into(comp: &Frame, output: &OutputConfig, canvas: &mut Frame) {
    let w = output.width.max(1);
    let h = output.height.max(1);
    if canvas.width != w || canvas.height != h {
        *canvas = Frame::black(w, h);
    } else {
        canvas.fill([0, 0, 0, 255]);
    }

    if output.test_pattern {
        draw_test_pattern(canvas);
        return;
    }

    for slice in &output.slices {
        if slice.enabled {
            draw_slice(canvas, comp, slice);
        }
    }
}

/// Renderiza una salida en un frame nuevo.
#[must_use]
pub fn render_output(comp: &Frame, output: &OutputConfig) -> Frame {
    let mut canvas = Frame::black(output.width.max(1), output.height.max(1));
    render_output_into(comp, output, &mut canvas);
    canvas
}

/// Cobertura (0..1) del área de un corte en coordenadas normalizadas `u,v`.
///
/// `aspect` es ancho/alto del destino, necesario para que un redondeo
/// expresado como fracción del lado menor se vea circular.
fn shape_coverage(u: f32, v: f32, shape: SliceShape, corner: f32, aspect: f32) -> f32 {
    match shape {
        SliceShape::Rect => {
            if corner <= 0.001 {
                return 1.0;
            }
            let aspect = aspect.max(0.0001);
            let px = u.clamp(0.0, 1.0) * aspect;
            let py = v.clamp(0.0, 1.0);
            let radius = corner.clamp(0.0, 0.5);
            let cx = px.clamp(radius, (aspect - radius).max(radius));
            let cy = py.clamp(radius, (1.0 - radius).max(radius));
            let dx = px - cx;
            let dy = py - cy;
            if dx * dx + dy * dy <= radius * radius {
                1.0
            } else {
                0.0
            }
        }
        SliceShape::Ellipse => {
            let dx = 2.0 * u - 1.0;
            let dy = 2.0 * v - 1.0;
            if dx * dx + dy * dy <= 1.0 { 1.0 } else { 0.0 }
        }
    }
}

fn draw_slice(canvas: &mut Frame, comp: &Frame, slice: &SliceConfig) {
    let cw = canvas.width as f32;
    let ch = canvas.height as f32;
    let x0 = slice.dst[0].clamp(0.0, cw);
    let y0 = slice.dst[1].clamp(0.0, ch);
    let x1 = (slice.dst[0] + slice.dst[2]).clamp(0.0, cw);
    let y1 = (slice.dst[1] + slice.dst[3]).clamp(0.0, ch);
    let dw = x1 - x0;
    let dh = y1 - y0;
    if dw < 1.0 || dh < 1.0 || comp.width == 0 || comp.height == 0 {
        return;
    }

    let opacity = slice.opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }

    // Recorte de origen, en píxeles del frame de composición.
    let sx = slice.src[0].clamp(0.0, 1.0) * comp.width as f32;
    let sy = slice.src[1].clamp(0.0, 1.0) * comp.height as f32;
    let sw = (slice.src[2].clamp(0.0, 1.0) * comp.width as f32).max(1.0);
    let sh = (slice.src[3].clamp(0.0, 1.0) * comp.height as f32).max(1.0);

    // Ruta rápida: corte a pantalla completa, sin deformar ni suavizar.
    if slice.shape == SliceShape::Rect
        && slice.corner <= 0.001
        && slice.softness <= 0.001
        && opacity >= 0.999
        && slice.warp.iter().all(|offset| offset.abs() <= 1e-5)
        && slice.src == [0.0, 0.0, 1.0, 1.0]
        && x0 <= 0.0
        && y0 <= 0.0
        && dw >= cw
        && dh >= ch
        && comp.width == canvas.width
        && comp.height == canvas.height
    {
        canvas.data.copy_from_slice(&comp.data);
        return;
    }

    let warped = slice.warp.iter().any(|offset| offset.abs() > 1e-5);
    if warped {
        let w = &slice.warp;
        let corners = [
            (x0 + w[0] * dw, y0 + w[1] * dh),
            (x1 + w[2] * dw, y0 + w[3] * dh),
            (x1 + w[4] * dw, y1 + w[5] * dh),
            (x0 + w[6] * dw, y1 + w[7] * dh),
        ];
        draw_warped_slice(canvas, comp, slice, corners, [sx, sy, sw, sh], opacity);
        return;
    }

    let ix0 = x0.floor().max(0.0) as u32;
    let iy0 = y0.floor().max(0.0) as u32;
    let ix1 = (x1.ceil() as u32).min(canvas.width);
    let iy1 = (y1.ceil() as u32).min(canvas.height);
    if ix1 <= ix0 || iy1 <= iy0 {
        return;
    }

    let stride = (canvas.width as usize) * 4;
    let softness = slice.softness.clamp(0.0, 0.5);
    let comp_w = comp.width as f32;
    let comp_h = comp.height as f32;
    let aspect = dw / dh;
    let shape = slice.shape;
    let corner = slice.corner.clamp(0.0, 0.5);

    canvas.data[(iy0 as usize) * stride..(iy1 as usize) * stride]
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(row, line)| {
            let py = iy0 as f32 + row as f32 + 0.5;
            if py < y0 || py >= y1 {
                return;
            }
            let v = (py - y0) / dh;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                if px < x0 || px >= x1 {
                    continue;
                }
                let u = (px - x0) / dw;

                let mut alpha = opacity * shape_coverage(u, v, shape, corner, aspect);
                if softness > 0.0 {
                    let edge_u = u.min(1.0 - u);
                    let edge_v = v.min(1.0 - v);
                    let edge = edge_u.min(edge_v) / softness;
                    alpha *= edge.clamp(0.0, 1.0);
                }
                if alpha <= 0.0 {
                    continue;
                }

                let cx = sx + u * sw - 0.5;
                let cy = sy + v * sh - 0.5;
                let src = sample_bilinear(
                    comp,
                    cx.clamp(0.0, comp_w - 1.0),
                    cy.clamp(0.0, comp_h - 1.0),
                );

                let o = (x as usize) * 4;
                let sa = (f32::from(src[3]) / 255.0) * alpha;
                for c in 0..3 {
                    let d = f32::from(line[o + c]) / 255.0;
                    let s = f32::from(src[c]) / 255.0;
                    line[o + c] = ((s * sa + d * (1.0 - sa)) * 255.0 + 0.5) as u8;
                }
                line[o + 3] = 255;
            }
        });
}

/// Dibuja un corte con las cuatro esquinas desplazadas (corrección de perspectiva).
fn draw_warped_slice(
    canvas: &mut Frame,
    comp: &Frame,
    slice: &SliceConfig,
    corners: [(f32, f32); 4],
    src: [f32; 4],
    opacity: f32,
) {
    let cw = canvas.width as f32;
    let ch = canvas.height as f32;
    let min_x = corners
        .iter()
        .map(|c| c.0)
        .fold(f32::MAX, f32::min)
        .max(0.0);
    let max_x = corners.iter().map(|c| c.0).fold(f32::MIN, f32::max).min(cw);
    let min_y = corners
        .iter()
        .map(|c| c.1)
        .fold(f32::MAX, f32::min)
        .max(0.0);
    let max_y = corners.iter().map(|c| c.1).fold(f32::MIN, f32::max).min(ch);

    let ix0 = min_x.floor().max(0.0) as u32;
    let iy0 = min_y.floor().max(0.0) as u32;
    let ix1 = (max_x.ceil() as u32).min(canvas.width);
    let iy1 = (max_y.ceil() as u32).min(canvas.height);
    if ix1 <= ix0 || iy1 <= iy0 || comp.width == 0 || comp.height == 0 {
        return;
    }

    let stride = (canvas.width as usize) * 4;
    let softness = slice.softness.clamp(0.0, 0.5);
    let comp_w = comp.width as f32;
    let comp_h = comp.height as f32;
    let [sx, sy, sw, sh] = src;
    let [tl, tr, br, bl] = corners;
    let aspect = (slice.dst[2].max(1.0)) / (slice.dst[3].max(1.0));
    let shape = slice.shape;
    let corner = slice.corner.clamp(0.0, 0.5);

    canvas.data[(iy0 as usize) * stride..(iy1 as usize) * stride]
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(row, line)| {
            let py = iy0 as f32 + row as f32 + 0.5;
            if py < min_y || py >= max_y {
                return;
            }
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                if px < min_x || px >= max_x {
                    continue;
                }
                let Some((mut u, mut v)) = inverse_bilinear((px, py), tl, tr, br, bl) else {
                    continue;
                };
                if u < -0.002 || u > 1.002 || v < -0.002 || v > 1.002 {
                    continue;
                }
                u = u.clamp(0.0, 1.0);
                v = v.clamp(0.0, 1.0);

                let mut alpha = opacity * shape_coverage(u, v, shape, corner, aspect);
                if softness > 0.0 {
                    let edge_u = u.min(1.0 - u);
                    let edge_v = v.min(1.0 - v);
                    let edge = edge_u.min(edge_v) / softness;
                    alpha *= edge.clamp(0.0, 1.0);
                }
                if alpha <= 0.0 {
                    continue;
                }

                let cx = sx + u * sw - 0.5;
                let cy = sy + v * sh - 0.5;
                let source = sample_bilinear(
                    comp,
                    cx.clamp(0.0, comp_w - 1.0),
                    cy.clamp(0.0, comp_h - 1.0),
                );

                let o = (x as usize) * 4;
                let sa = (f32::from(source[3]) / 255.0) * alpha;
                for c in 0..3 {
                    let d = f32::from(line[o + c]) / 255.0;
                    let s = f32::from(source[c]) / 255.0;
                    line[o + c] = ((s * sa + d * (1.0 - sa)) * 255.0 + 0.5) as u8;
                }
                line[o + 3] = 255;
            }
        });
}

fn cross(a: (f32, f32), b: (f32, f32)) -> f32 {
    a.0 * b.1 - a.1 * b.0
}

/// Invierte la interpolación bilineal de un cuadrilátero.
///
/// Devuelve las coordenadas `(u, v)` del punto dentro del cuadrilátero
/// `p00, p10, p11, p01` (0 .. 1 en cada eje), o `None` si no hay solución.
fn inverse_bilinear(
    p: (f32, f32),
    p00: (f32, f32),
    p10: (f32, f32),
    p11: (f32, f32),
    p01: (f32, f32),
) -> Option<(f32, f32)> {
    let b = (p10.0 - p00.0, p10.1 - p00.1);
    let c = (p01.0 - p00.0, p01.1 - p00.1);
    let d = (p00.0 - p10.0 + p11.0 - p01.0, p00.1 - p10.1 + p11.1 - p01.1);
    let e = (p.0 - p00.0, p.1 - p00.1);

    let a = cross(b, d);
    let bb = cross(b, c) - cross(e, d);
    let cc = -cross(e, c);

    let candidates: [f32; 2] = if a.abs() < 1e-7 {
        if bb.abs() < 1e-7 {
            return None;
        }
        [-cc / bb, f32::NAN]
    } else {
        let disc = bb * bb - 4.0 * a * cc;
        if disc < 0.0 {
            return None;
        }
        let root = disc.sqrt();
        [(-bb + root) / (2.0 * a), (-bb - root) / (2.0 * a)]
    };

    let mut fallback = None;
    for u in candidates {
        if !u.is_finite() {
            continue;
        }
        let den = (c.0 + d.0 * u, c.1 + d.1 * u);
        let len2 = den.0 * den.0 + den.1 * den.1;
        if len2 < 1e-9 {
            continue;
        }
        let num = cross((e.0 - b.0 * u, e.1 - b.1 * u), den);
        let v = num / len2;
        if (-0.05..=1.05).contains(&u) && (-0.05..=1.05).contains(&v) {
            return Some((u, v));
        }
        fallback.get_or_insert((u, v));
    }
    // Devuelve el candidato con `v` razonable para que el llamante decida.
    fallback
}

/// Patrón de prueba: barras de color, rejilla y cruz central.
fn draw_test_pattern(canvas: &mut Frame) {
    let w = canvas.width;
    let h = canvas.height;
    let bars: [[u8; 3]; 8] = [
        [255, 255, 255],
        [255, 255, 0],
        [0, 255, 255],
        [0, 255, 0],
        [255, 0, 255],
        [255, 0, 0],
        [0, 0, 255],
        [0, 0, 0],
    ];
    let bar_w = (w / bars.len() as u32).max(1);
    let bar_h = (h / 3).max(1);
    for y in 0..bar_h {
        for (i, color) in bars.iter().enumerate() {
            for x in 0..bar_w {
                canvas.put(i as u32 * bar_w + x, y, [color[0], color[1], color[2], 255]);
            }
        }
    }

    let step = (w / 16).max(16);
    for y in 0..h {
        for x in 0..w {
            if x % step == 0 || y % step == 0 {
                let px = canvas.get_clamped(x as i32, y as i32);
                let v = if px[0] > 100 { 0 } else { 90 };
                canvas.put(x, y, [v, v, v, 255]);
            }
        }
    }

    let cx = w / 2;
    let cy = h / 2;
    for d in 0..(w.min(h) / 6) {
        canvas.put(cx.saturating_sub(d), cy, [255, 60, 0, 255]);
        canvas.put((cx + d).min(w - 1), cy, [255, 60, 0, 255]);
        canvas.put(cx, cy.saturating_sub(d), [255, 60, 0, 255]);
        canvas.put(cx, (cy + d).min(h - 1), [255, 60, 0, 255]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use project_model::{OutputConfig, SliceConfig};

    fn full_output(w: u32, h: u32) -> OutputConfig {
        OutputConfig::full_frame("test", w, h)
    }

    #[test]
    fn default_slice_copies_whole_frame() {
        let mut comp = Frame::black(64, 36);
        comp.fill([10, 200, 30, 255]);
        let out = render_output(&comp, &full_output(64, 36));
        assert_eq!(out.get_clamped(32, 18), [10, 200, 30, 255]);
    }

    #[test]
    fn crop_takes_requested_region() {
        let mut comp = Frame::black(100, 100);
        comp.fill([0, 0, 0, 255]);
        for y in 0..50 {
            for x in 0..50 {
                comp.put(x, y, [255, 0, 0, 255]);
            }
        }
        let mut output = full_output(100, 100);
        output.slices[0].src = [0.0, 0.0, 0.5, 0.5];
        let out = render_output(&comp, &output);
        assert_eq!(out.get_clamped(50, 50), [255, 0, 0, 255]);
    }

    #[test]
    fn disabled_slice_leaves_black() {
        let mut comp = Frame::black(10, 10);
        comp.fill([255, 255, 255, 255]);
        let mut output = full_output(10, 10);
        output.slices[0].enabled = false;
        let out = render_output(&comp, &output);
        assert_eq!(out.get_clamped(5, 5), [0, 0, 0, 255]);
    }

    #[test]
    fn softness_fades_edges() {
        let mut comp = Frame::black(100, 100);
        comp.fill([255, 255, 255, 255]);
        let mut output = full_output(100, 100);
        output.slices[0].softness = 0.2;
        let out = render_output(&comp, &output);
        let edge = out.get_clamped(0, 50)[0];
        let center = out.get_clamped(50, 50)[0];
        assert!(edge < center, "edge = {edge}, center = {center}");
    }

    #[test]
    fn slice_outside_canvas_is_clipped() {
        let mut comp = Frame::black(20, 20);
        comp.fill([1, 2, 3, 255]);
        let mut output = full_output(20, 20);
        output.slices = vec![SliceConfig {
            name: "fuera".into(),
            enabled: true,
            src: [0.0, 0.0, 1.0, 1.0],
            dst: [-10.0, -10.0, 30.0, 30.0],
            opacity: 1.0,
            softness: 0.0,
            warp: [0.0; 8],
            shape: SliceShape::Rect,
            corner: 0.0,
        }];
        let out = render_output(&comp, &output);
        assert_eq!(out.get_clamped(0, 0), [1, 2, 3, 255]);
    }

    #[test]
    fn ellipse_shape_covers_center_only() {
        let mut comp = Frame::black(100, 100);
        comp.fill([250, 250, 250, 255]);
        let mut output = full_output(100, 100);
        output.slices[0].shape = SliceShape::Ellipse;
        let out = render_output(&comp, &output);
        assert_eq!(out.get_clamped(50, 50), [250, 250, 250, 255]);
        assert_eq!(out.get_clamped(2, 2), [0, 0, 0, 255]);
    }

    #[test]
    fn rounded_corners_cut_corner_pixels() {
        let mut comp = Frame::black(100, 100);
        comp.fill([200, 200, 200, 255]);
        let mut output = full_output(100, 100);
        output.slices[0].corner = 0.25;
        let out = render_output(&comp, &output);
        assert_eq!(out.get_clamped(2, 2), [0, 0, 0, 255]);
        assert_eq!(out.get_clamped(50, 50), [200, 200, 200, 255]);
    }

    #[test]
    fn warp_moves_corners() {
        let mut comp = Frame::black(100, 100);
        comp.fill([240, 240, 240, 255]);
        let mut output = full_output(100, 100);
        output.slices[0].warp = [0.3, 0.3, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let out = render_output(&comp, &output);
        assert_eq!(out.get_clamped(3, 3), [0, 0, 0, 255]);
        assert_eq!(out.get_clamped(50, 50), [240, 240, 240, 255]);
    }
}
