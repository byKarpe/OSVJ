//! Grafo de render en CPU: frames RGBA, transformaciones, muestreo bilineal y
//! modos de mezcla.
//!
//! # Responsabilidad
//!
//! Componer capas de imagen con calidad y coste predecibles, sin depender de la
//! UI ni de un backend gráfico. El resultado es un `Frame` que la shell sube a
//! textura para previsualizarlo.
//!
//! # Reglas
//!
//! - Depende solo de `diagnostics` y de `rayon` (paralelismo de datos).
//! - Ninguna función asigna memoria por frame salvo al crear buffers nuevos.
//! - Todo muestreo es bilineal y con clamp: nunca se lee fuera del frame.

use rayon::prelude::*;

/// Imagen RGBA8 con alfa recto (no premultiplicado).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Ancho en píxeles.
    pub width: u32,
    /// Alto en píxeles.
    pub height: u32,
    /// Píxeles en orden RGBA, fila a fila.
    pub data: Vec<u8>,
}

impl Frame {
    /// Frame negro opaco.
    #[must_use]
    pub fn black(width: u32, height: u32) -> Self {
        let mut data = vec![0u8; (width as usize) * (height as usize) * 4];
        for px in data.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Self {
            width,
            height,
            data,
        }
    }

    /// Frame desde datos RGBA. Devuelve `None` si el tamaño no cuadra.
    #[must_use]
    pub fn from_rgba(width: u32, height: u32, data: Vec<u8>) -> Option<Self> {
        if data.len() != (width as usize) * (height as usize) * 4 {
            return None;
        }
        Some(Self {
            width,
            height,
            data,
        })
    }

    /// Número de píxeles.
    #[must_use]
    pub fn pixels(&self) -> usize {
        (self.width as usize) * (self.height as usize)
    }

    /// Rellena con un color RGBA.
    pub fn fill(&mut self, rgba: [u8; 4]) {
        for px in self.data.chunks_exact_mut(4) {
            px.copy_from_slice(&rgba);
        }
    }

    /// Escribe el color de un píxel, sin comprobar límites.
    pub fn put(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        if x < self.width && y < self.height {
            let i = ((y as usize) * (self.width as usize) + x as usize) * 4;
            self.data[i..i + 4].copy_from_slice(&rgba);
        }
    }

    /// Color de un píxel con clamp.
    #[must_use]
    pub fn get_clamped(&self, x: i32, y: i32) -> [u8; 4] {
        let x = x.clamp(0, self.width as i32 - 1) as usize;
        let y = y.clamp(0, self.height as i32 - 1) as usize;
        let i = (y * self.width as usize + x) * 4;
        [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ]
    }
}

/// Transformación 2D de una capa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    /// Desplazamiento horizontal normalizado (-1 .. 1).
    pub x: f32,
    /// Desplazamiento vertical normalizado (-1 .. 1).
    pub y: f32,
    /// Escala (1 = cubre el frame).
    pub scale: f32,
    /// Rotación en grados, sentido horario.
    pub rotation_deg: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation_deg: 0.0,
        }
    }
}

/// Modo de mezcla, replicado del dominio para no acoplar el motor a la UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    /// Alfa normal.
    Normal,
    /// Suma saturada.
    Add,
    /// Producto.
    Multiply,
    /// Trama.
    Screen,
    /// Mínimo por canal.
    Darken,
    /// Máximo por canal.
    Lighten,
    /// Superposición de contraste.
    Overlay,
    /// Diferencia absoluta.
    Difference,
    /// Diferencia invertida.
    Exclusion,
    /// Aclarado (color dodge).
    ColorDodge,
    /// Oscurecido (color burn).
    ColorBurn,
    /// Luz fuerte.
    HardLight,
    /// Luz suave.
    SoftLight,
}

/// Componía `src` sobre `dst` aplicando transformación, opacidad y mezcla.
///
/// La parte de `src` que queda fuera del frame destino se recorta. Un píxel de
/// destino no cubierto por `src` conserva su valor.
pub fn draw_layer(dst: &mut Frame, src: &Frame, transform: Transform, opacity: f32, blend: Blend) {
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 || src.width == 0 || src.height == 0 || dst.width == 0 || dst.height == 0 {
        return;
    }
    let dw = dst.width as f32;
    let dh = dst.height as f32;
    let src_w = src.width as f32;
    let src_h = src.height as f32;
    let scale = transform.scale.max(0.01);
    let rad = transform.rotation_deg.to_radians();
    let (sin, cos) = rad.sin_cos();
    let stride = (dst.width as usize) * 4;

    // Ruta rápida: capa sin transformar y del mismo tamaño que el lienzo.
    // Es el caso habitual de vídeo decodificado a la resolución de trabajo y
    // evita trigonometría y muestreo bilineal por píxel.
    let identity = transform.rotation_deg.abs() < 1e-4
        && (transform.scale - 1.0).abs() < 1e-4
        && transform.x.abs() < 1e-4
        && transform.y.abs() < 1e-4
        && src.width == dst.width
        && src.height == dst.height;
    if identity {
        dst.data
            .par_chunks_mut(stride)
            .zip(src.data.par_chunks(stride))
            .for_each(|(line, sline)| {
                for (px, sp) in line.chunks_exact_mut(4).zip(sline.chunks_exact(4)) {
                    let alpha = (f32::from(sp[3]) / 255.0) * opacity;
                    if alpha <= 0.0 {
                        continue;
                    }
                    if blend == Blend::Normal && alpha >= 0.999 {
                        px.copy_from_slice(sp);
                        continue;
                    }
                    let sr = f32::from(sp[0]) / 255.0;
                    let sg = f32::from(sp[1]) / 255.0;
                    let sb = f32::from(sp[2]) / 255.0;
                    let dr = f32::from(px[0]) / 255.0;
                    let dg = f32::from(px[1]) / 255.0;
                    let db = f32::from(px[2]) / 255.0;
                    let (orr, org, ob) = if blend == Blend::Normal {
                        (
                            sr * alpha + dr * (1.0 - alpha),
                            sg * alpha + dg * (1.0 - alpha),
                            sb * alpha + db * (1.0 - alpha),
                        )
                    } else {
                        (
                            blend_channel(blend, dr, sr) * alpha + dr * (1.0 - alpha),
                            blend_channel(blend, dg, sg) * alpha + dg * (1.0 - alpha),
                            blend_channel(blend, db, sb) * alpha + db * (1.0 - alpha),
                        )
                    };
                    px[0] = to_u8(orr);
                    px[1] = to_u8(org);
                    px[2] = to_u8(ob);
                    px[3] = 255;
                }
            });
        return;
    }

    dst.data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(row, line)| {
            let v = ((row as f32 + 0.5) / dh) * 2.0 - 1.0;
            for (col, px) in line.chunks_exact_mut(4).enumerate() {
                let u = ((col as f32 + 0.5) / dw) * 2.0 - 1.0;

                // Coordenadas centradas, deshaciendo rotación y desplazamiento.
                let rx = u * cos + v * sin;
                let ry = -u * sin + v * cos;
                let sx = (rx - transform.x) / scale;
                let sy = (ry - transform.y) / scale;

                if !(-1.0..=1.0).contains(&sx) || !(-1.0..=1.0).contains(&sy) {
                    continue;
                }

                let fu = (sx + 1.0) * 0.5 * src_w - 0.5;
                let fv = (sy + 1.0) * 0.5 * src_h - 0.5;
                let sample = sample_bilinear(src, fu, fv);
                let alpha = (sample[3] as f32 / 255.0) * opacity;
                if alpha <= 0.0 {
                    continue;
                }

                let sr = sample[0] as f32 / 255.0;
                let sg = sample[1] as f32 / 255.0;
                let sb = sample[2] as f32 / 255.0;
                let dr = px[0] as f32 / 255.0;
                let dg = px[1] as f32 / 255.0;
                let db = px[2] as f32 / 255.0;

                let (orr, org, ob) = match blend {
                    Blend::Normal => (
                        sr * alpha + dr * (1.0 - alpha),
                        sg * alpha + dg * (1.0 - alpha),
                        sb * alpha + db * (1.0 - alpha),
                    ),
                    _ => (
                        blend_channel(blend, dr, sr) * alpha + dr * (1.0 - alpha),
                        blend_channel(blend, dg, sg) * alpha + dg * (1.0 - alpha),
                        blend_channel(blend, db, sb) * alpha + db * (1.0 - alpha),
                    ),
                };

                px[0] = to_u8(orr);
                px[1] = to_u8(org);
                px[2] = to_u8(ob);
                px[3] = 255;
            }
        });
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn blend_channel(mode: Blend, dst: f32, src: f32) -> f32 {
    match mode {
        Blend::Normal => src,
        Blend::Add => dst + src,
        Blend::Multiply => dst * src,
        Blend::Screen => dst + src - dst * src,
        Blend::Darken => dst.min(src),
        Blend::Lighten => dst.max(src),
        Blend::Overlay => {
            if dst <= 0.5 {
                2.0 * dst * src
            } else {
                1.0 - 2.0 * (1.0 - dst) * (1.0 - src)
            }
        }
        Blend::Difference => (dst - src).abs(),
        Blend::Exclusion => dst + src - 2.0 * dst * src,
        Blend::ColorDodge => {
            if src >= 1.0 {
                1.0
            } else {
                (dst / (1.0 - src)).min(1.0)
            }
        }
        Blend::ColorBurn => {
            if src <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - dst) / src).min(1.0)
            }
        }
        Blend::HardLight => {
            if src <= 0.5 {
                2.0 * src * dst
            } else {
                1.0 - 2.0 * (1.0 - src) * (1.0 - dst)
            }
        }
        Blend::SoftLight => {
            if src <= 0.5 {
                dst - (1.0 - 2.0 * src) * dst * (1.0 - dst)
            } else {
                let d = if dst <= 0.25 {
                    ((16.0 * dst - 12.0) * dst + 4.0) * dst
                } else {
                    dst.sqrt()
                };
                dst + (2.0 * src - 1.0) * (d - dst)
            }
        }
    }
}

/// Muestreo bilineal con clamp en los bordes.
#[must_use]
pub fn sample_bilinear(src: &Frame, x: f32, y: f32) -> [u8; 4] {
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let x0 = x0 as i32;
    let y0 = y0 as i32;

    let p00 = src.get_clamped(x0, y0);
    let p10 = src.get_clamped(x0 + 1, y0);
    let p01 = src.get_clamped(x0, y0 + 1);
    let p11 = src.get_clamped(x0 + 1, y0 + 1);

    let mut out = [0u8; 4];
    for c in 0..4 {
        let top = f32::from(p00[c]) * (1.0 - fx) + f32::from(p10[c]) * fx;
        let bottom = f32::from(p01[c]) * (1.0 - fx) + f32::from(p11[c]) * fx;
        out[c] = (top * (1.0 - fy) + bottom * fy + 0.5) as u8;
    }
    out
}

/// Reescala un frame cubriendo el destino (recorta el excedente, sin deformar).
#[must_use]
pub fn resample_cover(src: &Frame, width: u32, height: u32) -> Frame {
    if src.width == width && src.height == height {
        return src.clone();
    }
    let mut out = Frame::black(width, height);
    if src.width == 0 || src.height == 0 || width == 0 || height == 0 {
        return out;
    }
    let scale = (width as f32 / src.width as f32).max(height as f32 / src.height as f32);
    let src_w = src.width as f32;
    let src_h = src.height as f32;
    let stride = (width as usize) * 4;
    let out_w = width as f32;
    let out_h = height as f32;

    out.data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(row, line)| {
            for (col, px) in line.chunks_exact_mut(4).enumerate() {
                let du = (col as f32 + 0.5 - out_w * 0.5) / scale + src_w * 0.5;
                let dv = (row as f32 + 0.5 - out_h * 0.5) / scale + src_h * 0.5;
                let s = sample_bilinear(src, du - 0.5, dv - 0.5);
                px.copy_from_slice(&s);
            }
        });
    out
}

/// Copia `src` escalándola al tamaño de `dst` (deformando si hace falta).
pub fn blit_scaled(dst: &mut Frame, src: &Frame) {
    if dst.width == src.width && dst.height == src.height {
        dst.data.copy_from_slice(&src.data);
        return;
    }
    dst.data
        .par_chunks_mut((dst.width as usize) * 4)
        .enumerate()
        .for_each(|(row, line)| {
            let v = (row as f32 + 0.5) / dst.height as f32 * src.height as f32 - 0.5;
            for (col, px) in line.chunks_exact_mut(4).enumerate() {
                let u = (col as f32 + 0.5) / dst.width as f32 * src.width as f32 - 0.5;
                px.copy_from_slice(&sample_bilinear(src, u, v));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, color: [u8; 4]) -> Frame {
        let mut f = Frame::black(w, h);
        f.fill(color);
        f
    }

    #[test]
    fn opaque_layer_replaces_destination() {
        let mut dst = solid(8, 8, [0, 0, 0, 255]);
        let src = solid(8, 8, [255, 0, 0, 255]);
        draw_layer(&mut dst, &src, Transform::default(), 1.0, Blend::Normal);
        assert_eq!(dst.get_clamped(4, 4), [255, 0, 0, 255]);
    }

    #[test]
    fn half_opacity_blends_linearly() {
        let mut dst = solid(4, 4, [0, 0, 0, 255]);
        let src = solid(4, 4, [255, 255, 255, 255]);
        draw_layer(&mut dst, &src, Transform::default(), 0.5, Blend::Normal);
        let px = dst.get_clamped(1, 1);
        assert!((i32::from(px[0]) - 128).abs() <= 1);
    }

    #[test]
    fn offset_pushes_layer_out_and_leaves_background() {
        let mut dst = solid(8, 8, [0, 0, 0, 255]);
        let src = solid(8, 8, [0, 255, 0, 255]);
        draw_layer(
            &mut dst,
            &src,
            Transform {
                x: 3.0,
                ..Transform::default()
            },
            1.0,
            Blend::Normal,
        );
        assert_eq!(dst.get_clamped(1, 4), [0, 0, 0, 255]);
    }

    #[test]
    fn add_saturates() {
        let mut dst = solid(2, 2, [200, 200, 200, 255]);
        let src = solid(2, 2, [200, 200, 200, 255]);
        draw_layer(&mut dst, &src, Transform::default(), 1.0, Blend::Add);
        assert_eq!(dst.get_clamped(0, 0), [255, 255, 255, 255]);
    }

    #[test]
    fn new_blend_modes_behave_as_expected() {
        let dark = blend_channel(Blend::Darken, 0.8, 0.2);
        let light = blend_channel(Blend::Lighten, 0.8, 0.2);
        let diff = blend_channel(Blend::Difference, 0.8, 0.2);
        let excl = blend_channel(Blend::Exclusion, 0.5, 0.5);
        assert!((dark - 0.2).abs() < 1e-6);
        assert!((light - 0.8).abs() < 1e-6);
        assert!((diff - 0.6).abs() < 1e-6);
        assert!((excl - 0.5).abs() < 1e-6);
        assert!((blend_channel(Blend::ColorDodge, 0.5, 1.0) - 1.0).abs() < 1e-6);
        assert!(blend_channel(Blend::ColorBurn, 0.5, 0.0).abs() < 1e-6);
    }

    #[test]
    fn overlay_blend_draws_opaque_layer() {
        let mut dst = solid(4, 4, [64, 64, 64, 255]);
        let src = solid(4, 4, [192, 192, 192, 255]);
        draw_layer(&mut dst, &src, Transform::default(), 1.0, Blend::Overlay);
        let px = dst.get_clamped(1, 1);
        assert!(px[0] > 64, "px = {px:?}");
    }

    #[test]
    fn cover_keeps_center_color() {
        let src = solid(100, 50, [10, 20, 30, 255]);
        let out = resample_cover(&src, 40, 40);
        assert_eq!(out.get_clamped(20, 20), [10, 20, 30, 255]);
    }

    #[test]
    fn scaled_blit_fills_destination() {
        let src = solid(2, 2, [1, 2, 3, 255]);
        let mut dst = Frame::black(5, 3);
        blit_scaled(&mut dst, &src);
        assert_eq!(dst.get_clamped(4, 2), [1, 2, 3, 255]);
    }
}
