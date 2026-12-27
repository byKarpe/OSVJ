//! Biblioteca de medios: decodificación de imágenes, GIF y secuencias, y
//! generación de visuales procedurales.
//!
//! # Responsabilidad
//!
//! Convertir un `MediaSource` en frames RGBA del tamaño de trabajo del motor.
//!
//! # Reglas
//!
//! - Depende de `project-model`, `render-graph` y `diagnostics`.
//! - Todo frame se reescala a la resolución de trabajo antes de devolverse.
//! - Hay límites duros de memoria y de número de fotogramas.

use image::AnimationDecoder;
use image::codecs::gif::GifDecoder;
use image::imageops::FilterType;
use project_model::{BuiltinVisual, MediaSource};
use rayon::prelude::*;
use render_graph::{Frame, resample_cover};
use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

/// Resolución de generación de los visuales internos (16:9).
pub const BUILTIN_WIDTH: u32 = 640;
/// Resolución de generación de los visuales internos (16:9).
pub const BUILTIN_HEIGHT: u32 = 360;

/// Máximo de fotogramas que se cargan de una secuencia.
pub const MAX_SEQUENCE_FRAMES: usize = 180;
/// Presupuesto de memoria para una sola secuencia (bytes).
pub const MAX_SEQUENCE_BYTES: usize = 512 * 1024 * 1024;

/// Contenido decodificado.
#[derive(Debug, Clone)]
pub struct DecodedMedia {
    /// Fotogramas ya reescalados al tamaño de trabajo.
    pub frames: Vec<Frame>,
    /// Duración de cada fotograma en milisegundos (misma longitud que `frames`).
    pub delays_ms: Vec<u32>,
}

impl DecodedMedia {
    /// Un único fotograma estático.
    #[must_use]
    pub fn still(frame: Frame) -> Self {
        Self {
            frames: vec![frame],
            delays_ms: vec![0],
        }
    }

    /// Indica si tiene animación.
    #[must_use]
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    /// Memoria estimada en bytes.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.frames.iter().map(|f| f.data.len()).sum()
    }
}

/// Error de carga de medios.
#[derive(Debug)]
pub enum MediaError {
    /// Error de entrada/salida.
    Io(String),
    /// El fichero no se pudo decodificar.
    Decode(String),
    /// Formato no soportado.
    Unsupported(String),
    /// Demasiado contenido para el presupuesto de memoria.
    TooLarge(String),
    /// La ruta no contiene nada utilizable.
    Empty(String),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "no se pudo leer: {e}"),
            Self::Decode(e) => write!(f, "no se pudo decodificar: {e}"),
            Self::Unsupported(e) => write!(f, "formato no soportado: {e}"),
            Self::TooLarge(e) => write!(f, "contenido demasiado grande: {e}"),
            Self::Empty(e) => write!(f, "vacío: {e}"),
        }
    }
}

impl std::error::Error for MediaError {}

impl From<image::ImageError> for MediaError {
    fn from(value: image::ImageError) -> Self {
        Self::Decode(value.to_string())
    }
}

impl From<std::io::Error> for MediaError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

/// Extensiones de imagen reconocidas.
pub const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "bmp"];
/// Extensiones de vídeo reconocidas (requieren `ffmpeg`).
pub const VIDEO_EXTENSIONS: [&str; 10] = [
    "mp4", "mov", "mkv", "webm", "avi", "m4v", "mpg", "mpeg", "wmv", "dxv",
];
/// Extensiones de audio reconocidas.
pub const AUDIO_EXTENSIONS: [&str; 7] = ["mp3", "wav", "flac", "ogg", "m4a", "aac", "opus"];

/// Clasifica una ruta en un origen de medio, si es reconocible.
#[must_use]
pub fn classify_path(path: &Path) -> Option<MediaSource> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext == "gif" {
        return Some(MediaSource::Animated(path.to_path_buf()));
    }
    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return Some(MediaSource::Image(path.to_path_buf()));
    }
    if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
        return Some(MediaSource::Video(path.to_path_buf()));
    }
    if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
        return Some(MediaSource::Audio(path.to_path_buf()));
    }
    None
}

/// Lista los ficheros de imagen de una carpeta, ordenados por nombre.
#[must_use]
pub fn list_sequence_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .map(|e| {
                    let e = e.to_string_lossy().to_lowercase();
                    IMAGE_EXTENSIONS.contains(&e.as_str())
                })
                .unwrap_or(false)
        })
        .collect();
    files.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    files
}

/// Lista ficheros de medio soportados dentro de una carpeta.
#[must_use]
pub fn scan_folder(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && classify_path(p).is_some())
        .collect();
    files.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    files
}

/// Carga un medio completo al tamaño indicado.
pub fn load(source: &MediaSource, size: (u32, u32)) -> Result<DecodedMedia, MediaError> {
    match source {
        MediaSource::Builtin(kind) => Ok(DecodedMedia::still(generate_builtin(
            *kind, size.0, size.1, 0.0,
        ))),
        MediaSource::Image(path) => Ok(DecodedMedia::still(load_image(path, size)?)),
        MediaSource::Animated(path) => load_gif(path, size),
        MediaSource::Sequence { dir, fps } => load_sequence(dir, *fps, size),
        MediaSource::Video(path) => Err(MediaError::Unsupported(format!(
            "el vídeo se decodifica en streaming: {}",
            path.display()
        ))),
        MediaSource::Audio(path) => Err(MediaError::Unsupported(format!(
            "el audio se reproduce en streaming: {}",
            path.display()
        ))),
    }
}

/// Carga una imagen fija cubriendo el tamaño destino.
pub fn load_image(path: &Path, size: (u32, u32)) -> Result<Frame, MediaError> {
    let img = image::open(path)?;
    Ok(image_to_frame(&img.to_rgba8(), size))
}

/// Carga todos los fotogramas de un GIF.
pub fn load_gif(path: &Path, size: (u32, u32)) -> Result<DecodedMedia, MediaError> {
    let file = BufReader::new(File::open(path)?);
    let decoder = GifDecoder::new(file)?;
    let frames = decoder.into_frames().collect_frames()?;
    if frames.is_empty() {
        return Err(MediaError::Empty(path.display().to_string()));
    }
    let mut out_frames = Vec::with_capacity(frames.len());
    let mut delays = Vec::with_capacity(frames.len());
    for frame in frames {
        let (num, den) = frame.delay().numer_denom_ms();
        let ms = num.checked_div(den).unwrap_or(100);
        let buffer = frame.into_buffer();
        out_frames.push(image_to_frame(&buffer, size));
        delays.push(ms.max(20));
    }
    Ok(DecodedMedia {
        frames: out_frames,
        delays_ms: delays,
    })
}

/// Carga una secuencia de imágenes numeradas.
pub fn load_sequence(dir: &Path, fps: f32, size: (u32, u32)) -> Result<DecodedMedia, MediaError> {
    let mut files = list_sequence_files(dir);
    if files.is_empty() {
        return Err(MediaError::Empty(dir.display().to_string()));
    }
    let per_frame = (size.0 as usize) * (size.1 as usize) * 4;
    let limit_by_memory = (MAX_SEQUENCE_BYTES / per_frame.max(1)).max(1);
    let limit = MAX_SEQUENCE_FRAMES.min(limit_by_memory).min(files.len());
    if files.len() > limit {
        log::warn!(
            "secuencia {} recortada de {} a {} fotogramas por presupuesto",
            dir.display(),
            files.len(),
            limit
        );
        files.truncate(limit);
    }

    let frames: Vec<Frame> = files
        .par_iter()
        .map(|path| {
            image::open(path)
                .map(|img| image_to_frame(&img.to_rgba8(), size))
                .map_err(|e| format!("{}: {e}", path.display()))
        })
        .collect::<Result<_, _>>()
        .map_err(MediaError::Decode)?;

    let delay = if fps > 0.1 {
        (1000.0 / fps).round() as u32
    } else {
        33
    };
    Ok(DecodedMedia {
        delays_ms: vec![delay; frames.len()],
        frames,
    })
}

/// Genera un visual procedural en el instante `t` (segundos).
#[must_use]
pub fn generate_builtin(kind: BuiltinVisual, width: u32, height: u32, t: f32) -> Frame {
    generate_builtin_with_bands(kind, width, height, t, &[0.0; 8])
}

/// Genera un visual procedural usando las bandas de espectro del audio.
#[must_use]
pub fn generate_builtin_with_bands(
    kind: BuiltinVisual,
    width: u32,
    height: u32,
    t: f32,
    bands: &[f32; 8],
) -> Frame {
    if kind == BuiltinVisual::Spectrum {
        return spectrum_frame(width, height, t, bands);
    }
    let mut frame = Frame::black(width.max(1), height.max(1));
    let w = frame.width as f32;
    let h = frame.height as f32;
    let stride = (frame.width as usize) * 4;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let inv_w = 1.0 / w;
    let inv_h = 1.0 / h;

    frame
        .data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(row, line)| {
            let y = row as f32;
            let ny = (y + 0.5) * inv_h;
            for (col, px) in line.chunks_exact_mut(4).enumerate() {
                let x = col as f32;
                let nx = (x + 0.5) * inv_w;
                let (r, g, b) = match kind {
                    BuiltinVisual::Plasma => {
                        let v = (x / 58.0 + t * 1.1).sin()
                            + (y / 43.0 - t * 0.8).sin()
                            + ((x + y) / 71.0 + t * 0.6).sin();
                        palette(v * 0.8, t * 0.05)
                    }
                    BuiltinVisual::Rings => {
                        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                        let v = (d / 26.0 - t * 3.0).sin();
                        palette(v * 1.4, 0.35)
                    }
                    BuiltinVisual::Stripes => {
                        let v = ((x + y) / 34.0 + t * 1.6).sin();
                        palette(v * 2.0, 0.5)
                    }
                    BuiltinVisual::Checker => {
                        let bx = (x / 48.0).floor() as i32;
                        let by = (y / 48.0).floor() as i32;
                        let shift = (t * 2.0) as i32;
                        if (bx + by + shift).rem_euclid(2) == 0 {
                            (0.92, 0.92, 0.96)
                        } else {
                            (0.06, 0.06, 0.10)
                        }
                    }
                    BuiltinVisual::Gradient => {
                        let hue = (nx + t * 0.06).rem_euclid(1.0);
                        let v = 0.55 + 0.45 * (ny * std::f32::consts::PI).sin();
                        hsv(hue * 360.0, 0.75, v)
                    }
                    BuiltinVisual::Starfield => starfield(x, y, t),
                    BuiltinVisual::Waves => {
                        let v = (y / 26.0 + (x / 47.0 + t).sin() * 3.0).sin();
                        palette(v, 0.62)
                    }
                    BuiltinVisual::Spiral => {
                        let dx = x - cx;
                        let dy = y - cy;
                        let d = (dx * dx + dy * dy).sqrt();
                        let a = dy.atan2(dx);
                        let v = (a * 3.0 + d / 22.0 - t * 2.2).sin();
                        palette(v, 0.2)
                    }
                    BuiltinVisual::Spectrum => (0.0, 0.0, 0.0),
                };
                px[0] = to_u8(r);
                px[1] = to_u8(g);
                px[2] = to_u8(b);
                px[3] = 255;
            }
        });

    frame
}

/// Barras de espectro con reflejo, alimentadas por las bandas del motor de audio.
fn spectrum_frame(width: u32, height: u32, t: f32, bands: &[f32; 8]) -> Frame {
    let mut frame = Frame::black(width.max(1), height.max(1));
    let w = frame.width as f32;
    let h = frame.height as f32;
    let base = h * 0.86;
    let margin = w * 0.06;
    let gap = (w * 0.012).max(2.0);
    let bar_w = ((w - margin * 2.0 - gap * 7.0) / 8.0).max(2.0);

    // Fondo con degradado vertical y rejilla tenue.
    for y in 0..frame.height {
        let ny = y as f32 / h;
        for x in 0..frame.width {
            let glow = (0.02 + 0.04 * (1.0 - ny)).min(1.0);
            let grid = if (x as f32 / (w / 16.0)).fract() < 0.03 {
                0.03
            } else {
                0.0
            };
            let r = (glow * 0.35 + grid) * 255.0;
            let g = (glow * 0.55 + grid) * 255.0;
            let b = (glow * 1.1 + grid) * 255.0;
            frame.put(
                x,
                y,
                [
                    r.clamp(0.0, 255.0) as u8,
                    g.clamp(0.0, 255.0) as u8,
                    b.clamp(0.0, 255.0) as u8,
                    255,
                ],
            );
        }
    }

    for (index, value) in bands.iter().enumerate() {
        let idle = 0.06 + 0.025 * (t * 2.1 + index as f32 * 0.7).sin();
        let env = value.clamp(0.0, 1.0).max(idle);
        let x0 = margin + index as f32 * (bar_w + gap);
        let bar_h = (base - h * 0.05) * env;
        let y0 = base - bar_h;
        let hue = 0.62 - index as f32 * 0.07;
        let (r, g, b) = hsv(hue * 360.0, 0.85, 1.0);
        for y in (y0 as u32)..(base as u32).min(frame.height) {
            let fade = 1.0 - (y as f32 - y0) / bar_h.max(1.0) * 0.35;
            for x in (x0 as u32)..((x0 + bar_w) as u32).min(frame.width) {
                frame.put(
                    x,
                    y,
                    [
                        (r * fade * 255.0) as u8,
                        (g * fade * 255.0) as u8,
                        (b * fade * 255.0) as u8,
                        255,
                    ],
                );
            }
        }
        // Reflejo inferior.
        let reflection = (bar_h * 0.30) as u32;
        for dy in 0..reflection {
            let y = base as u32 + dy;
            if y >= frame.height {
                break;
            }
            let fade = 1.0 - dy as f32 / reflection.max(1) as f32;
            for x in (x0 as u32)..((x0 + bar_w) as u32).min(frame.width) {
                let px = frame.get_clamped(x as i32, y as i32);
                let mix = 0.30 * fade;
                frame.put(
                    x,
                    y,
                    [
                        (f32::from(px[0]) * (1.0 - mix) + r * 255.0 * mix) as u8,
                        (f32::from(px[1]) * (1.0 - mix) + g * 255.0 * mix) as u8,
                        (f32::from(px[2]) * (1.0 - mix) + b * 255.0 * mix) as u8,
                        255,
                    ],
                );
            }
        }
        // Línea de pico.
        let peak_y = y0 as u32;
        if peak_y < frame.height {
            for x in (x0 as u32)..((x0 + bar_w) as u32).min(frame.width) {
                frame.put(x, peak_y, [255, 255, 255, 255]);
            }
        }
    }
    frame
}

fn starfield(x: f32, y: f32, t: f32) -> (f32, f32, f32) {
    let cell = 44.0;
    let gx = ((x + t * 34.0) / cell).floor() as i32;
    let gy = (y / cell).floor() as i32;
    let h = hash2(gx, gy);
    let fx = ((x + t * 34.0) % cell) / cell - 0.5;
    let fy = (y % cell) / cell - 0.5;
    let dist = (fx * fx + fy * fy).sqrt();
    let twinkle = (t * 2.0 + h * 12.0).sin() * 0.5 + 0.5;
    let size = 0.10 + h * 0.12;
    if dist < size && h > 0.35 {
        let v = (0.55 + 0.45 * twinkle).clamp(0.0, 1.0);
        (v * (0.8 + h * 0.2), v * 0.95, v)
    } else {
        (0.01, 0.01, 0.03)
    }
}

fn hash2(x: i32, y: i32) -> f32 {
    let mut h = (x.wrapping_mul(374_761_393)).wrapping_add(y.wrapping_mul(668_265_263));
    h = (h ^ (h >> 11)).wrapping_mul(1_274_126_177);
    let v = ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65_535.0;
    v.abs()
}

fn palette(v: f32, phase: f32) -> (f32, f32, f32) {
    let r = 0.5 + 0.5 * (std::f32::consts::TAU * (v + phase)).sin();
    let g = 0.5 + 0.5 * (std::f32::consts::TAU * (v + phase + 0.33)).sin();
    let b = 0.5 + 0.5 * (std::f32::consts::TAU * (v + phase + 0.66)).sin();
    (r * r, g * g, b * b)
}

fn hsv(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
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
    (r + m, g + m, b + m)
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Convierte una imagen a frame cubriendo el tamaño destino.
#[must_use]
pub fn image_to_frame(img: &image::RgbaImage, size: (u32, u32)) -> Frame {
    let (w, h) = size;
    if img.width() == w && img.height() == h {
        return Frame::from_rgba(w, h, img.as_raw().clone()).unwrap_or_else(|| Frame::black(w, h));
    }
    let (src_w, src_h) = img.dimensions();
    let scale = (w as f32 / src_w as f32).max(h as f32 / src_h as f32);
    let new_w = ((src_w as f32 * scale).ceil() as u32).max(1);
    let new_h = ((src_h as f32 * scale).ceil() as u32).max(1);
    let resized = image::imageops::resize(img, new_w, new_h, FilterType::Lanczos3);
    let x = (new_w.saturating_sub(w)) / 2;
    let y = (new_h.saturating_sub(h)) / 2;
    let cropped = image::imageops::crop_imm(&resized, x, y, w, h).to_image();
    Frame::from_rgba(w, h, cropped.into_raw()).unwrap_or_else(|| Frame::black(w, h))
}

/// Miniatura de un medio (primer fotograma).
pub fn thumbnail(source: &MediaSource, size: (u32, u32)) -> Result<Frame, MediaError> {
    match source {
        MediaSource::Builtin(kind) => Ok(generate_builtin(*kind, size.0, size.1, 0.0)),
        MediaSource::Image(path) => Ok(resample_cover(&load_image(path, size)?, size.0, size.1)),
        MediaSource::Animated(path) | MediaSource::Sequence { dir: path, .. } => {
            if let MediaSource::Animated(p) = source {
                let decoded = load_gif(&PathBuf::from(p), size)?;
                return Ok(decoded
                    .frames
                    .first()
                    .map_or_else(|| Frame::black(size.0, size.1), Clone::clone));
            }
            if let Some(first) = list_sequence_files(path).first() {
                return load_image(first, size);
            }
            Err(MediaError::Empty(path.display().to_string()))
        }
        MediaSource::Video(path) => Err(MediaError::Unsupported(format!(
            "miniatura de vídeo: {}",
            path.display()
        ))),
        MediaSource::Audio(_) => Ok(audio_thumbnail(size)),
    }
}

/// Miniatura decorativa para una pista de audio (no decodifica el fichero).
fn audio_thumbnail(size: (u32, u32)) -> Frame {
    let mut frame = Frame::black(size.0.max(1), size.1.max(1));
    let w = frame.width as f32;
    let h = frame.height as f32;
    let bars = 22;
    for i in 0..bars {
        let x0 = (i as f32 / bars as f32 * w) as u32;
        let x1 = (((i + 1) as f32 / bars as f32 * w) as u32).min(frame.width);
        let phase = i as f32 * 0.73;
        let amplitude = 0.18 + 0.65 * (phase.sin() * 0.5 + 0.5);
        let top = ((1.0 - amplitude) * h * 0.5) as u32;
        let bottom = (h - top as f32) as u32;
        let hue = 0.55 + 0.15 * (i as f32 / bars as f32);
        let (r, g, b) = hsv(hue * 360.0, 0.75, 0.95);
        let color = [to_u8(r), to_u8(g), to_u8(b), 255];
        for x in x0..x1.max(x0 + 1) {
            for y in top..bottom.min(frame.height) {
                frame.put(x, y, color);
            }
        }
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_frames_are_opaque_and_sized() {
        for kind in BuiltinVisual::all() {
            let f = generate_builtin(kind, 64, 36, 1.23);
            assert_eq!(f.width, 64);
            assert_eq!(f.height, 36);
            assert_eq!(f.get_clamped(10, 10)[3], 255);
        }
    }

    #[test]
    fn builtin_frames_animate() {
        let a = generate_builtin(BuiltinVisual::Plasma, 32, 18, 0.0);
        let b = generate_builtin(BuiltinVisual::Plasma, 32, 18, 1.0);
        assert_ne!(a.data, b.data);
    }

    #[test]
    fn classify_recognizes_extensions() {
        assert!(matches!(
            classify_path(Path::new("clip.mp4")),
            Some(MediaSource::Video(_))
        ));
        assert!(matches!(
            classify_path(Path::new("foto.PNG")),
            Some(MediaSource::Image(_))
        ));
        assert!(matches!(
            classify_path(Path::new("anim.gif")),
            Some(MediaSource::Animated(_))
        ));
        assert!(classify_path(Path::new("notas.txt")).is_none());
    }
}
