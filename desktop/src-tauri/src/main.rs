#![cfg_attr(windows, windows_subsystem = "windows")]

mod dxv_player;

use dxv_player::{DxvPlayerState, DxvProbeDto};
use osvj_dmx::lightshow::{
    FixtureProfile, FixtureVisualState, LightShow, LightShowController, PadInfo, UniverseStatus,
};
use osvj_live_inputs::mobile_cam::{MobileCamManager, MobileCamServerInfo};
use osvj_live_inputs::ndi::{NdiManager, NdiRuntimeStatus, NdiSourceInfo};
use osvj_live_inputs::rtmp::{LiveStreamInfo, RtmpBridgeManager};
use osvj_project_model::{
    BlendMode, BuiltinVisual, Clip, Composition, CrossfaderSide, Layer, MediaSource, OutputConfig,
    SliceConfig, SliceShape, TransformConfig,
};
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

struct BackendState {
    comp: Mutex<Composition>,
}

#[derive(Default)]
struct LiveOutputState {
    latest: Mutex<Option<serde_json::Value>>,
}

/// Raíces de medios autorizadas por el usuario.
///
/// Solo se pueden listar, previsualizar o convertir archivos dentro de la
/// carpeta personal o de carpetas elegidas explícitamente con el selector
/// nativo. Las rutas se canonizan antes de comparar para evitar `..` y enlaces.
#[derive(Default)]
struct MediaRoots {
    roots: Mutex<Vec<PathBuf>>,
}

fn friendly_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if let Some(unc) = rest.strip_prefix("UNC\\") {
            PathBuf::from(format!(r"\\{unc}"))
        } else {
            PathBuf::from(rest)
        }
    } else {
        path.to_path_buf()
    }
}

fn canonical_dir(path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(path).ok().filter(|p| p.is_dir())
}

fn home_root() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .and_then(|path| canonical_dir(&path))
}

impl MediaRoots {
    fn new() -> Self {
        let mut roots = Vec::new();
        if let Some(home) = home_root() {
            roots.push(home);
        }
        if let Some(list) = read_settings_value()
            .get("allowed_media_roots")
            .and_then(serde_json::Value::as_array)
        {
            roots.extend(
                list.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(PathBuf::from)
                    .filter_map(|path| canonical_dir(&path)),
            );
        }
        roots.sort();
        roots.dedup();
        Self {
            roots: Mutex::new(roots),
        }
    }

    fn persist(roots: &[PathBuf]) {
        let home = home_root();
        let list: Vec<String> = roots
            .iter()
            .filter(|root| home.as_ref() != Some(*root))
            .map(|root| friendly_path(root).display().to_string())
            .collect();
        let path = osvj_diagnostics::settings_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut value = read_settings_value();
        if !value.is_object() {
            value = serde_json::json!({});
        }
        if let Some(object) = value.as_object_mut() {
            object.insert("allowed_media_roots".to_owned(), serde_json::json!(list));
        }
        if let Ok(text) = serde_json::to_string_pretty(&value) {
            let _ = std::fs::write(&path, text);
        }
    }

    fn grant(&self, path: &Path) -> Result<PathBuf, String> {
        let canonical = std::fs::canonicalize(path)
            .map_err(|err| format!("No se pudo autorizar {}: {err}", path.display()))?;
        let dir = if canonical.is_dir() {
            canonical.clone()
        } else {
            canonical
                .parent()
                .map(Path::to_path_buf)
                .ok_or_else(|| "La ruta no tiene una carpeta válida".to_owned())?
        };
        {
            let mut roots = self
                .roots
                .lock()
                .map_err(|_| "Carpetas permitidas bloqueadas".to_owned())?;
            if !roots.iter().any(|root| dir.starts_with(root)) {
                roots.push(dir);
                Self::persist(&roots);
            }
        }
        Ok(friendly_path(&canonical))
    }

    fn ensure(&self, path: &Path) -> Result<PathBuf, String> {
        let canonical = std::fs::canonicalize(path)
            .map_err(|err| format!("Ruta no accesible {}: {err}", path.display()))?;
        let allowed = {
            let roots = self
                .roots
                .lock()
                .map_err(|_| "Carpetas permitidas bloqueadas".to_owned())?;
            roots.iter().any(|root| canonical.starts_with(root))
        };
        if allowed {
            Ok(canonical)
        } else {
            Err(format!(
                "Ruta fuera de las carpetas permitidas: {}. Usa «Elegir carpeta» para autorizarla.",
                friendly_path(&canonical).display()
            ))
        }
    }

    fn root_for(&self, canonical: &Path) -> Option<PathBuf> {
        let roots = self.roots.lock().ok()?;
        roots
            .iter()
            .filter(|root| canonical.starts_with(root))
            .min_by_key(|root| root.components().count())
            .cloned()
    }
}

#[derive(Default)]
struct ResourcesState {
    previous: Mutex<Option<CpuSample>>,
}

#[derive(Clone, Copy)]
struct CpuSample {
    idle: u64,
    kernel: u64,
    user: u64,
}

impl CpuSample {
    fn total(self) -> u64 {
        self.kernel.saturating_add(self.user)
    }
}

#[derive(Serialize, Clone)]
struct ResourceDto {
    cpu: f32,
    ram: f32,
}

#[derive(Serialize, Clone)]
struct ThumbResult {
    data: String,
    from_cache: bool,
}

#[derive(Serialize, Clone)]
struct EngineCacheDto {
    cached: bool,
    version: String,
}

const THUMB_CACHE_VERSION: &str = "v1";

fn cache_hash(parts: &[String]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Datos dinámicos que se pintan en los cuadros de la carta de ajuste.
#[derive(Deserialize, Clone, Default)]
struct PreviewInfo {
    #[serde(default)]
    clock: String,
    #[serde(default)]
    screen: String,
    #[serde(default)]
    slice_name: String,
    #[serde(default)]
    slice_size: String,
}

#[tauri::command]
async fn output_preview(output: OutputDto, info: Option<PreviewInfo>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        output_preview_impl(output, info.unwrap_or_default())
    })
    .await
    .ok()
    .flatten()
}

const PREVIEW_MAX_DIM: u32 = 640;
const TEST_CARD_BYTES: &[u8] = include_bytes!("../../src/assets/carta-ajuste.jpg");

const CARD_CYAN: [u8; 4] = [43, 212, 255, 255];
const CARD_WHITE: [u8; 4] = [244, 247, 255, 255];
const CARD_DIM: [u8; 4] = [145, 190, 210, 255];

fn fit_chars(value: &str, max: usize) -> String {
    let value = value.trim();
    if value.chars().count() <= max {
        return value.to_owned();
    }
    let mut out: String = value.chars().take(max.saturating_sub(3)).collect();
    out.push_str("...");
    out
}

fn glyph_rows(c: char) -> [u8; 7] {
    let c = match c {
        'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => 'A',
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'E',
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'I',
        'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'O',
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'U',
        'ñ' | 'Ñ' => 'N',
        'ç' | 'Ç' => 'C',
        other => other.to_ascii_uppercase(),
    };
    match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x06, 0x06],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        ' ' => [0x00; 7],
        _ => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
    }
}

fn text_width(text: &str, scale: u32) -> i32 {
    let count = text.chars().count() as i32;
    if count == 0 {
        0
    } else {
        count * 6 * scale as i32 - scale as i32
    }
}

fn draw_text_centered(
    frame: &mut osvj_render_graph::Frame,
    center_x: i32,
    top_y: i32,
    text: &str,
    scale: u32,
    color: [u8; 4],
) {
    let mut x = center_x - text_width(text, scale) / 2;
    let step = 6 * scale as i32;
    for ch in text.chars() {
        let rows = glyph_rows(ch);
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 0 {
                    continue;
                }
                let px = x + col as i32 * scale as i32;
                let py = top_y + row as i32 * scale as i32;
                for dy in 0..scale as i32 {
                    for dx in 0..scale as i32 {
                        let fx = px + dx;
                        let fy = py + dy;
                        if fx >= 0 && fy >= 0 {
                            frame.put(fx as u32, fy as u32, color);
                        }
                    }
                }
            }
        }
        x += step;
    }
}

fn draw_card_info(frame: &mut osvj_render_graph::Frame, info: &PreviewInfo) {
    let clock = if info.clock.trim().is_empty() {
        "--:--:--".to_owned()
    } else {
        fit_chars(&info.clock, 8)
    };
    let screen = if info.screen.trim().is_empty() {
        "SIN SALIDA".to_owned()
    } else {
        fit_chars(&info.screen, 11)
    };
    let slice_name = if info.slice_name.trim().is_empty() {
        "SIN CORTE".to_owned()
    } else {
        fit_chars(&info.slice_name, 17)
    };
    let slice_size = if info.slice_size.trim().is_empty() {
        "---".to_owned()
    } else {
        fit_chars(&info.slice_size, 11)
    };

    // Cuadro izquierdo (x 108..447, y 283..472 en la carta original).
    let left_x = 278;
    let mut y = 307;
    draw_text_centered(frame, left_x, y, "HORA", 3, CARD_CYAN);
    y += 21 + 6;
    draw_text_centered(frame, left_x, y, &clock, 6, CARD_WHITE);
    y += 42 + 10;
    draw_text_centered(frame, left_x, y, "PANTALLA", 3, CARD_CYAN);
    y += 21 + 5;
    draw_text_centered(frame, left_x, y, &screen, 5, CARD_WHITE);

    // Cuadro derecho (x 896..1235, y 283..472 en la carta original).
    let right_x = 1066;
    let mut y = 330;
    draw_text_centered(frame, right_x, y, &slice_name, 3, CARD_CYAN);
    y += 21 + 6;
    draw_text_centered(frame, right_x, y, &slice_size, 5, CARD_WHITE);
    y += 35 + 12;
    draw_text_centered(frame, right_x, y, "TAMANO EN PX", 3, CARD_DIM);
}

/// Carta de ajuste con los cuadros de información ya pintados.
///
/// La imagen base se decodifica una sola vez; cada vista previa solo clona el
/// frame y dibuja los textos dinámicos antes de aplicar los cortes.
fn test_card_frame(info: &PreviewInfo) -> Option<osvj_render_graph::Frame> {
    static CARD: OnceLock<Option<osvj_render_graph::Frame>> = OnceLock::new();
    let base = CARD.get_or_init(|| {
        let decoded = image::load_from_memory(TEST_CARD_BYTES).ok()?;
        let rgba = decoded.to_rgba8();
        let (w, h) = rgba.dimensions();
        osvj_render_graph::Frame::from_rgba(w, h, rgba.into_raw())
    });
    let mut frame = base.as_ref()?.clone();
    draw_card_info(&mut frame, info);
    Some(frame)
}

/// Reduce la salida para la vista previa interactiva sin cambiar la geometría
/// relativa de los cortes (el destino se escala en la misma proporción).
fn preview_output_config(output: &OutputDto) -> OutputConfig {
    let mut config = output_from_dto(output, None);
    config.test_pattern = false;
    let max_dim = config.width.max(config.height).max(1);
    if max_dim > PREVIEW_MAX_DIM {
        let scale = PREVIEW_MAX_DIM as f32 / max_dim as f32;
        config.width = ((config.width as f32 * scale).round() as u32).max(1);
        config.height = ((config.height as f32 * scale).round() as u32).max(1);
        for slice in &mut config.slices {
            slice.dst[0] *= scale;
            slice.dst[1] *= scale;
            slice.dst[2] *= scale;
            slice.dst[3] *= scale;
        }
    }
    config
}

fn neutral_mapping_frame(width: u32, height: u32) -> osvj_render_graph::Frame {
    let w = width.clamp(64, PREVIEW_MAX_DIM);
    let h = height.clamp(64, PREVIEW_MAX_DIM);
    let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let on_border = x < 2 || y < 2 || x + 2 >= w || y + 2 >= h;
            let on_grid = x % 40 == 0 || y % 40 == 0;
            let on_center = x.abs_diff(w / 2) <= 1 || y.abs_diff(h / 2) <= 1;
            let (r, g, b) = if on_border {
                (148, 86, 224)
            } else if on_center {
                (68, 128, 180)
            } else if on_grid {
                (36, 28, 62)
            } else {
                (18, 14, 34)
            };
            data[idx] = r;
            data[idx + 1] = g;
            data[idx + 2] = b;
            data[idx + 3] = 255;
        }
    }
    osvj_render_graph::Frame::from_rgba(w, h, data)
        .unwrap_or_else(|| osvj_render_graph::Frame::black(w, h))
}

fn output_preview_impl(output: OutputDto, info: PreviewInfo) -> Option<String> {
    let mut config = preview_output_config(&output);
    let has_enabled_slices = config.slices.iter().any(|s| s.enabled);
    let frame = if output.test_pattern {
        if !has_enabled_slices {
            config = OutputConfig::full_frame("Carta de ajuste", config.width, config.height);
        }
        test_card_frame(&info)?
    } else {
        neutral_mapping_frame(config.width, config.height)
    };
    let canvas = osvj_output_mapping::render_output(&frame, &config);
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(
        &mut png,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Sub,
    );
    image::ImageEncoder::write_image(
        encoder,
        &canvas.data,
        canvas.width,
        canvas.height,
        image::ExtendedColorType::Rgba8,
    )
    .ok()?;
    Some(format!("data:image/png;base64,{}", bytes_to_base64(&png)))
}

#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    let allowed = url
        .strip_prefix("https://github.com/byKarpe/OSVJ")
        .is_some_and(|rest| {
            rest.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_'))
        });
    if !allowed {
        return Err("URL no permitida".to_owned());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .spawn()
            .map_err(|err| err.to_string())?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn prepare_engine_cache() -> Result<EngineCacheDto, String> {
    let dir = osvj_diagnostics::data_dir().join("cache");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let version = env!("CARGO_PKG_VERSION").to_owned();
    let stamp = dir.join(format!("engine-shaders-v{version}.stamp"));
    let cached = stamp.exists();
    if !cached {
        let content = format!(
            "version={version}\nffmpeg={}\nthumb_cache={THUMB_CACHE_VERSION}\n",
            osvj_video_io::ffmpeg_path().is_some()
        );
        std::fs::write(&stamp, content).map_err(|err| err.to_string())?;
    }
    Ok(EngineCacheDto { cached, version })
}

#[cfg(windows)]
fn platform_sample() -> (Option<CpuSample>, Option<(u64, u64)>) {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    impl FileTime {
        fn value(self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }
    }
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }
    let cpu = unsafe {
        let mut idle = zeroed::<FileTime>();
        let mut kernel = zeroed::<FileTime>();
        let mut user = zeroed::<FileTime>();
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
            Some(CpuSample {
                idle: idle.value(),
                kernel: kernel.value(),
                user: user.value(),
            })
        } else {
            None
        }
    };
    let ram = unsafe {
        let mut status = zeroed::<MemoryStatusEx>();
        status.length = u32::try_from(size_of::<MemoryStatusEx>()).unwrap_or(0);
        if GlobalMemoryStatusEx(&mut status) != 0 && status.total_phys > 0 {
            Some((
                status.total_phys.saturating_sub(status.avail_phys),
                status.total_phys,
            ))
        } else {
            None
        }
    };
    (cpu, ram)
}

#[cfg(not(windows))]
fn platform_sample() -> (Option<CpuSample>, Option<(u64, u64)>) {
    (None, None)
}

#[tauri::command]
fn resource_usage(state: State<'_, ResourcesState>) -> ResourceDto {
    let (sample, ram) = platform_sample();
    let mut cpu = 0.0f32;
    if let Ok(mut previous) = state.previous.lock() {
        if let (Some(prev), Some(current)) = (*previous, sample) {
            let total = current.total().saturating_sub(prev.total());
            let idle = current.idle.saturating_sub(prev.idle);
            if total > 0 {
                cpu = (1.0 - idle as f64 / total as f64).clamp(0.0, 1.0) as f32;
            }
        }
        *previous = sample;
    }
    let ram = ram.map_or(0.0, |(used, total)| {
        if total > 0 {
            (used as f64 / total as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    });
    ResourceDto { cpu, ram }
}

#[derive(Serialize, Clone)]
struct DriveDto {
    name: String,
    path: String,
}

#[derive(Serialize, Clone)]
struct SettingsDto {
    work_size: [u32; 2],
    target_fps: f32,
    auto_dxv: bool,
    dxv_height: u32,
}

#[derive(Serialize, Deserialize, Clone)]
struct TransformDto {
    #[serde(default)]
    x: f32,
    #[serde(default)]
    y: f32,
    #[serde(default = "default_one")]
    scale: f32,
    #[serde(default)]
    rotation: f32,
}

fn default_one() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

impl Default for TransformDto {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
        }
    }
}

#[derive(Serialize, Clone)]
struct ClipDto {
    name: String,
    kind: String,
    path: Option<String>,
    subtitle: String,
    speed: f32,
    loop_play: bool,
}

#[derive(Serialize, Clone)]
struct LayerDto {
    name: String,
    opacity: f32,
    visible: bool,
    blend: String,
    crossfade: String,
    transform: TransformDto,
    clips: Vec<Option<ClipDto>>,
}

#[derive(Serialize, Clone)]
struct ProjectMediaDto {
    name: String,
    kind: String,
    path: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct SliceDto {
    name: String,
    enabled: bool,
    src: [f32; 4],
    dst: [f32; 4],
    opacity: f32,
    softness: f32,
    warp: [f32; 8],
    shape: String,
    corner: f32,
}

#[derive(Serialize, Deserialize, Clone)]
struct OutputDto {
    name: String,
    width: u32,
    height: u32,
    test_pattern: bool,
    monitor: Option<usize>,
    slices: Vec<SliceDto>,
}

#[derive(Serialize, Clone)]
struct ProjectDto {
    name: String,
    bpm: f64,
    crossfader: f32,
    master_opacity: f32,
    columns: usize,
    layers: Vec<LayerDto>,
    media: Vec<ProjectMediaDto>,
    outputs: Vec<OutputDto>,
    selected_output: usize,
}

#[derive(Serialize, Clone)]
struct BootstrapDto {
    app_name: String,
    version: String,
    data_dir: String,
    ffmpeg_available: bool,
    drives: Vec<DriveDto>,
    quick_dirs: Vec<DriveDto>,
    project: ProjectDto,
    settings: SettingsDto,
}

#[derive(Serialize, Clone)]
struct MediaItemDto {
    path: String,
    name: String,
    kind: String,
    is_dir: bool,
    size: u64,
}

#[derive(Serialize, Clone)]
struct CrumbDto {
    name: String,
    path: String,
}

#[derive(Serialize, Clone)]
struct ListingDto {
    dir: String,
    parent: Option<String>,
    crumbs: Vec<CrumbDto>,
    items: Vec<MediaItemDto>,
}

#[derive(Deserialize, Clone)]
struct ClipPayload {
    name: String,
    kind: String,
    path: Option<String>,
    #[serde(default = "default_one")]
    speed: f32,
    #[serde(default = "default_true")]
    loop_play: bool,
}

#[derive(Deserialize, Clone)]
struct LayerPayload {
    name: String,
    opacity: f32,
    visible: bool,
    #[serde(default)]
    blend: Option<String>,
    #[serde(default)]
    crossfade: Option<String>,
    #[serde(default)]
    transform: Option<TransformDto>,
    clips: Vec<Option<ClipPayload>>,
}

#[derive(Deserialize, Clone)]
struct ProjectPayload {
    name: String,
    bpm: f64,
    crossfader: f32,
    master_opacity: f32,
    layers: Vec<LayerPayload>,
    outputs: Vec<OutputDto>,
    selected_output: usize,
}

#[derive(Deserialize, Clone)]
struct SettingsPayload {
    work_size: [u32; 2],
    target_fps: f32,
    auto_dxv: bool,
    dxv_height: u32,
}

fn source_kind(source: &MediaSource) -> &'static str {
    match source {
        MediaSource::Builtin(_) => "builtin",
        MediaSource::Image(_) => "image",
        MediaSource::Animated(_) => "animated",
        MediaSource::Sequence { .. } => "sequence",
        MediaSource::Video(_) => "video",
        MediaSource::Audio(_) => "audio",
    }
}

fn source_path(source: &MediaSource) -> Option<String> {
    match source {
        MediaSource::Builtin(_) => None,
        MediaSource::Image(path)
        | MediaSource::Animated(path)
        | MediaSource::Video(path)
        | MediaSource::Audio(path) => Some(path.display().to_string()),
        MediaSource::Sequence { dir, .. } => Some(dir.display().to_string()),
    }
}

fn blend_to_str(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal => "normal",
        BlendMode::Add => "add",
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::Overlay => "overlay",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::HardLight => "hard-light",
        BlendMode::SoftLight => "soft-light",
    }
}

fn blend_from_str(value: &str) -> BlendMode {
    match value {
        "add" => BlendMode::Add,
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "overlay" => BlendMode::Overlay,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        "color-dodge" => BlendMode::ColorDodge,
        "color-burn" => BlendMode::ColorBurn,
        "hard-light" => BlendMode::HardLight,
        "soft-light" => BlendMode::SoftLight,
        _ => BlendMode::Normal,
    }
}

fn crossfade_to_str(side: CrossfaderSide) -> &'static str {
    match side {
        CrossfaderSide::A => "A",
        CrossfaderSide::B => "B",
        CrossfaderSide::Off => "Off",
    }
}

fn crossfade_from_str(value: &str) -> CrossfaderSide {
    match value {
        "A" => CrossfaderSide::A,
        "B" => CrossfaderSide::B,
        _ => CrossfaderSide::Off,
    }
}

fn clip_dto(clip: Option<&Clip>) -> Option<ClipDto> {
    clip.map(|clip| ClipDto {
        name: clip.name.clone(),
        kind: source_kind(&clip.source).to_owned(),
        path: source_path(&clip.source),
        subtitle: match &clip.source {
            MediaSource::Builtin(kind) => format!("Generador · {}", kind.label()),
            MediaSource::Video(_) => "Vídeo".to_owned(),
            MediaSource::Image(_) => "Imagen".to_owned(),
            MediaSource::Animated(_) => "Animación".to_owned(),
            MediaSource::Audio(_) => "Audio".to_owned(),
            MediaSource::Sequence { .. } => "Secuencia".to_owned(),
        },
        speed: clip.speed,
        loop_play: clip.loop_play,
    })
}

fn slice_dto(slice: &SliceConfig) -> SliceDto {
    SliceDto {
        name: slice.name.clone(),
        enabled: slice.enabled,
        src: slice.src,
        dst: slice.dst,
        opacity: slice.opacity,
        softness: slice.softness,
        warp: slice.warp,
        shape: match slice.shape {
            SliceShape::Rect => "rect".to_owned(),
            SliceShape::Ellipse => "ellipse".to_owned(),
        },
        corner: slice.corner,
    }
}

fn slice_from_dto(dto: &SliceDto) -> SliceConfig {
    SliceConfig {
        name: dto.name.clone(),
        enabled: dto.enabled,
        src: dto.src,
        dst: dto.dst,
        opacity: dto.opacity,
        softness: dto.softness,
        warp: dto.warp,
        shape: if dto.shape == "ellipse" {
            SliceShape::Ellipse
        } else {
            SliceShape::Rect
        },
        corner: dto.corner,
    }
}

fn output_dto(output: &OutputConfig) -> OutputDto {
    OutputDto {
        name: output.name.clone(),
        width: output.width,
        height: output.height,
        test_pattern: output.test_pattern,
        monitor: output.monitor,
        slices: output.slices.iter().map(slice_dto).collect(),
    }
}

fn output_from_dto(dto: &OutputDto, previous: Option<&OutputConfig>) -> OutputConfig {
    OutputConfig {
        name: dto.name.clone(),
        width: dto.width.max(1),
        height: dto.height.max(1),
        test_pattern: dto.test_pattern,
        slices: dto.slices.iter().map(slice_from_dto).collect(),
        effect: previous.and_then(|old| old.effect.clone()),
        monitor: dto.monitor,
    }
}

fn project_dto(comp: &Composition) -> ProjectDto {
    ProjectDto {
        name: comp.name.clone(),
        bpm: comp.bpm,
        crossfader: comp.crossfader,
        master_opacity: comp.master_opacity,
        columns: osvj_project_model::COLUMNS,
        layers: comp
            .layers
            .iter()
            .map(|layer| LayerDto {
                name: layer.name.clone(),
                opacity: layer.opacity,
                visible: layer.visible,
                blend: blend_to_str(layer.blend).to_owned(),
                crossfade: crossfade_to_str(layer.crossfade).to_owned(),
                transform: TransformDto {
                    x: layer.transform.x,
                    y: layer.transform.y,
                    scale: layer.transform.scale,
                    rotation: layer.transform.rotation,
                },
                clips: layer.clips.iter().map(|c| clip_dto(c.as_ref())).collect(),
            })
            .collect(),
        media: comp
            .media
            .iter()
            .map(|entry| ProjectMediaDto {
                name: entry.name.clone(),
                kind: source_kind(&entry.source).to_owned(),
                path: source_path(&entry.source),
            })
            .collect(),
        outputs: comp.outputs.iter().map(output_dto).collect(),
        selected_output: comp
            .selected_output
            .min(comp.outputs.len().saturating_sub(1)),
    }
}

fn read_settings_value() -> serde_json::Value {
    std::fs::read_to_string(osvj_diagnostics::settings_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(serde_json::Value::Null)
}

fn settings_dto() -> SettingsDto {
    let value = read_settings_value();
    let work_size = value
        .get("work_size")
        .and_then(|v| serde_json::from_value::<[u32; 2]>(v.clone()).ok())
        .unwrap_or([1280, 720]);
    SettingsDto {
        work_size,
        target_fps: value
            .get("target_fps")
            .and_then(serde_json::Value::as_f64)
            .map_or(60.0, |v| v as f32),
        auto_dxv: value
            .get("auto_dxv")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        dxv_height: value
            .get("dxv_height")
            .and_then(serde_json::Value::as_u64)
            .map_or(720, |v| v as u32),
    }
}

fn list_drives() -> Vec<DriveDto> {
    let mut drives = Vec::new();
    for letter in b'A'..=b'Z' {
        let path = format!("{}:\\", letter as char);
        if Path::new(&path).exists() {
            drives.push(DriveDto {
                name: format!("{}:", letter as char),
                path,
            });
        }
    }
    drives
}

fn quick_dirs() -> Vec<DriveDto> {
    let base = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let Some(base) = base else {
        return Vec::new();
    };
    [
        ("Vídeos", "Videos"),
        ("Imágenes", "Pictures"),
        ("Música", "Music"),
        ("Documentos", "Documents"),
        ("Descargas", "Downloads"),
        ("Escritorio", "Desktop"),
    ]
    .into_iter()
    .filter_map(|(label, dir)| {
        let path = base.join(dir);
        path.is_dir().then(|| DriveDto {
            name: label.to_owned(),
            path: path.display().to_string(),
        })
    })
    .collect()
}

fn bytes_to_base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[tauri::command]
fn bootstrap(state: State<'_, BackendState>) -> BootstrapDto {
    let comp = state
        .comp
        .lock()
        .map(|c| c.clone())
        .unwrap_or_else(|_| Composition::demo());
    BootstrapDto {
        app_name: "OpenSource VJ".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        data_dir: osvj_diagnostics::data_dir().display().to_string(),
        ffmpeg_available: osvj_video_io::ffmpeg_path().is_some(),
        drives: list_drives(),
        quick_dirs: quick_dirs(),
        project: project_dto(&comp),
        settings: settings_dto(),
    }
}

fn default_dir() -> PathBuf {
    if let Some(dir) = read_settings_value()
        .get("browser_last_dir")
        .and_then(serde_json::Value::as_str)
        .map(PathBuf::from)
        && dir.is_dir()
    {
        return dir;
    }
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn crumbs_for(dir: &Path, root: &Path) -> Vec<CrumbDto> {
    let mut crumbs = Vec::new();
    for ancestor in dir.ancestors() {
        if !ancestor.starts_with(root) {
            break;
        }
        let name = ancestor
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ancestor.display().to_string());
        crumbs.push(CrumbDto {
            name,
            path: ancestor.display().to_string(),
        });
        if ancestor == root {
            break;
        }
    }
    crumbs.reverse();
    crumbs
}

#[tauri::command]
async fn list_media(app: AppHandle, dir: Option<String>) -> Result<ListingDto, String> {
    let requested = dir.filter(|d| !d.trim().is_empty());
    let implicit = requested.is_none();
    let wanted = requested.map(PathBuf::from).unwrap_or_else(default_dir);
    let (path, root) = {
        let roots = app.state::<MediaRoots>();
        let canonical = match roots.ensure(&wanted) {
            Ok(path) => path,
            Err(_) if implicit => {
                let home =
                    home_root().ok_or_else(|| "No se encontró la carpeta personal".to_owned())?;
                roots.ensure(&home)?
            }
            Err(err) => return Err(err),
        };
        let canonical_root = roots
            .root_for(&canonical)
            .unwrap_or_else(|| canonical.clone());
        (friendly_path(&canonical), friendly_path(&canonical_root))
    };
    if !path.is_dir() {
        return Err(format!("No es una carpeta: {}", path.display()));
    }
    let _ = app.asset_protocol_scope().allow_directory(&path, true);
    let root_for_task = root;
    tauri::async_runtime::spawn_blocking(move || list_media_impl(path, root_for_task))
        .await
        .map_err(|err| err.to_string())?
}

fn list_media_impl(path: PathBuf, root: PathBuf) -> Result<ListingDto, String> {
    let entries = std::fs::read_dir(&path)
        .map_err(|err| format!("No se pudo abrir {}: {err}", path.display()))?;
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let entry_path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry_path.is_dir() {
            items.push(MediaItemDto {
                path: entry_path.display().to_string(),
                name,
                kind: "folder".to_owned(),
                is_dir: true,
                size: 0,
            });
        } else if let Some(source) = osvj_media_library::classify_path(&entry_path) {
            items.push(MediaItemDto {
                path: entry_path.display().to_string(),
                name,
                kind: source_kind(&source).to_owned(),
                is_dir: false,
                size: entry.metadata().map(|m| m.len()).unwrap_or(0),
            });
        }
    }
    items.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(ListingDto {
        dir: path.display().to_string(),
        parent: (path != root)
            .then(|| path.parent().map(|p| p.display().to_string()))
            .flatten(),
        crumbs: crumbs_for(&path, &root),
        items,
    })
}

#[tauri::command]
async fn classify_dropped_files(app: AppHandle, paths: Vec<String>) -> Vec<MediaItemDto> {
    let mut results = Vec::new();
    let roots = app.state::<MediaRoots>();
    let scope = app.asset_protocol_scope();
    for raw in paths {
        let input = PathBuf::from(&raw);
        if !input.is_file() {
            continue;
        }
        let Ok(granted) = roots.grant(&input) else {
            continue;
        };
        let _ = scope.allow_file(&granted);
        if let Some(parent) = granted.parent() {
            let _ = scope.allow_directory(parent, false);
        }
        if let Some(source) = osvj_media_library::classify_path(&granted) {
            let name = granted
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| raw.clone());
            let size = std::fs::metadata(&granted).map(|m| m.len()).unwrap_or(0);
            results.push(MediaItemDto {
                path: granted.display().to_string(),
                name,
                kind: source_kind(&source).to_owned(),
                is_dir: false,
                size,
            });
        }
    }
    results
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<String> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .pick_folder()
            .map(|path| path.display().to_string())
    })
    .await
    .ok()
    .flatten()?;
    let granted = app.state::<MediaRoots>().grant(Path::new(&picked)).ok()?;
    let _ = app.asset_protocol_scope().allow_directory(&granted, true);
    Some(granted.display().to_string())
}

#[tauri::command]
async fn pick_video(app: AppHandle) -> Option<String> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .add_filter(
                "Vídeo",
                &[
                    "mp4", "mov", "mkv", "avi", "webm", "m4v", "wmv", "mxf", "mts",
                ],
            )
            .pick_file()
            .map(|path| path.display().to_string())
    })
    .await
    .ok()
    .flatten()?;
    let granted = app.state::<MediaRoots>().grant(Path::new(&picked)).ok()?;
    let _ = app.asset_protocol_scope().allow_file(&granted);
    Some(granted.display().to_string())
}

#[tauri::command]
async fn thumbnail(app: AppHandle, path: String) -> Result<Option<ThumbResult>, String> {
    let safe = friendly_path(&app.state::<MediaRoots>().ensure(Path::new(&path))?);
    let _ = app.asset_protocol_scope().allow_file(&safe);
    let resolved = safe.display().to_string();
    tauri::async_runtime::spawn_blocking(move || thumbnail_impl(resolved))
        .await
        .map_err(|err| err.to_string())
}

fn thumbnail_impl(path: String) -> Option<ThumbResult> {
    let path_ref = Path::new(&path);
    let metadata = std::fs::metadata(path_ref).ok()?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    let key = cache_hash(&[
        THUMB_CACHE_VERSION.to_owned(),
        path.clone(),
        metadata.len().to_string(),
        modified.to_string(),
        "192x108".to_owned(),
    ]);
    let cache_dir = osvj_diagnostics::data_dir().join("thumbs");
    let cache_file = cache_dir.join(format!("{key:016x}.png"));
    if let Ok(bytes) = std::fs::read(&cache_file) {
        return Some(ThumbResult {
            data: format!("data:image/png;base64,{}", bytes_to_base64(&bytes)),
            from_cache: true,
        });
    }

    let source = osvj_media_library::classify_path(path_ref)?;
    let (width, height, data) = match &source {
        MediaSource::Video(video) => osvj_video_io::thumbnail(video, 192, 108).ok()?,
        _ => {
            let frame = osvj_media_library::thumbnail(&source, (192, 108)).ok()?;
            (frame.width, frame.height, frame.data)
        }
    };
    let image = image::RgbaImage::from_raw(width, height, data)?;
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    if std::fs::create_dir_all(&cache_dir).is_ok() {
        let _ = std::fs::write(&cache_file, &png);
    }
    Some(ThumbResult {
        data: format!("data:image/png;base64,{}", bytes_to_base64(&png)),
        from_cache: false,
    })
}

#[tauri::command]
fn save_project(state: State<'_, BackendState>, project: ProjectPayload) -> Result<(), String> {
    let mut comp = state
        .comp
        .lock()
        .map_err(|_| "Estado del proyecto bloqueado".to_owned())?;
    comp.name = project.name;
    comp.bpm = project.bpm;
    comp.crossfader = project.crossfader;
    comp.master_opacity = project.master_opacity;
    let previous_outputs = comp.outputs.clone();
    comp.outputs = project
        .outputs
        .iter()
        .enumerate()
        .map(|(index, output)| output_from_dto(output, previous_outputs.get(index)))
        .collect();
    comp.selected_output = project
        .selected_output
        .min(comp.outputs.len().saturating_sub(1));
    while comp.layers.len() < project.layers.len() {
        let next_idx = comp.layers.len() + 1;
        comp.layers.push(Layer::new(&format!("Capa {next_idx}")));
    }
    for (li, layer_payload) in project.layers.iter().enumerate() {
        if let Some(layer) = comp.layers.get_mut(li) {
            layer.name = layer_payload.name.clone();
            layer.opacity = layer_payload.opacity.clamp(0.0, 1.0);
            layer.visible = layer_payload.visible;
            if let Some(blend) = &layer_payload.blend {
                layer.blend = blend_from_str(blend);
            }
            if let Some(crossfade) = &layer_payload.crossfade {
                layer.crossfade = crossfade_from_str(crossfade);
            }
            if let Some(tf) = &layer_payload.transform {
                layer.transform = TransformConfig {
                    x: tf.x.clamp(-1.0, 1.0),
                    y: tf.y.clamp(-1.0, 1.0),
                    scale: tf.scale.clamp(0.1, 4.0),
                    rotation: tf.rotation.clamp(-360.0, 360.0),
                };
            }
            for (ci, clip) in layer_payload.clips.iter().enumerate() {
                if let Some(slot) = layer.clips.get_mut(ci) {
                    *slot = match clip {
                        Some(dto) => {
                            let source = match dto.kind.as_str() {
                                "builtin" => BuiltinVisual::all()
                                    .iter()
                                    .find(|kind| kind.label() == dto.name)
                                    .copied()
                                    .map(MediaSource::Builtin),
                                "image" => dto
                                    .path
                                    .as_ref()
                                    .map(|p| MediaSource::Image(PathBuf::from(p))),
                                "animated" => dto
                                    .path
                                    .as_ref()
                                    .map(|p| MediaSource::Animated(PathBuf::from(p))),
                                "video" => dto
                                    .path
                                    .as_ref()
                                    .map(|p| MediaSource::Video(PathBuf::from(p))),
                                "audio" => dto
                                    .path
                                    .as_ref()
                                    .map(|p| MediaSource::Audio(PathBuf::from(p))),
                                _ => None,
                            };
                            source.map(|source| {
                                let mut c = Clip::new(source);
                                c.name = dto.name.clone();
                                c.speed = dto.speed.clamp(0.1, 4.0);
                                c.loop_play = dto.loop_play;
                                c
                            })
                        }
                        None => None,
                    };
                }
            }
        }
    }
    osvj_project_format::save_autosave(&comp).map_err(|err| err.to_string())
}

#[tauri::command]
fn save_settings(settings: SettingsPayload) -> Result<(), String> {
    let path = osvj_diagnostics::settings_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let mut value = read_settings_value();
    if !value.is_object() {
        value = serde_json::json!({});
    }
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "work_size".to_owned(),
            serde_json::json!(settings.work_size),
        );
        object.insert(
            "target_fps".to_owned(),
            serde_json::json!(settings.target_fps),
        );
        object.insert("auto_dxv".to_owned(), serde_json::json!(settings.auto_dxv));
        object.insert(
            "dxv_height".to_owned(),
            serde_json::json!(settings.dxv_height),
        );
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&value).map_err(|err| err.to_string())?,
    )
    .map_err(|err| err.to_string())
}

/// Ruta en la caché DXV de OSVJ para un vídeo de origen.
///
/// Incluye un hash de la ruta, tamaño y fecha de modificación: si el original
/// cambia se invalida sola y dos vídeos con el mismo nombre no chocan.
fn converted_dxv_path(input: &Path) -> PathBuf {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    input.to_string_lossy().hash(&mut hasher);
    if let Ok(meta) = input.metadata() {
        meta.len().hash(&mut hasher);
        if let Ok(modified) = meta.modified()
            && let Ok(age) = modified.duration_since(UNIX_EPOCH)
        {
            age.as_secs().hash(&mut hasher);
        }
    }
    let hash = hasher.finish();
    let stem: String = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "video".to_owned())
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    let stem = if stem.is_empty() {
        "video".to_owned()
    } else {
        stem
    };
    osvj_diagnostics::data_dir()
        .join("dxv")
        .join(format!("{stem}-{hash:016x}.mov"))
}

fn cached_dxv_fresh(input: &Path, output: &Path) -> bool {
    let Ok(out_meta) = output.metadata() else {
        return false;
    };
    if !out_meta.is_file() || out_meta.len() <= 12 {
        return false;
    }
    match (
        input.metadata().and_then(|meta| meta.modified()),
        out_meta.modified(),
    ) {
        (Ok(input_time), Ok(output_time)) => output_time >= input_time,
        _ => true,
    }
}

fn is_dxv_video(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mov"))
        && osvj_dxv::MovVideo::open(path).is_ok_and(|video| video.is_dxv())
}

#[tauri::command]
fn dxv_probe(
    app: AppHandle,
    dxv: State<'_, DxvPlayerState>,
    path: String,
) -> Result<DxvProbeDto, String> {
    let input = friendly_path(&PathBuf::from(&path));
    // Permite abrir archivos directamente en la caché DXV de OSVJ o dentro de MediaRoots.
    let dxv_cache_dir = friendly_path(&osvj_diagnostics::data_dir().join("dxv"));
    let resolved = if input.starts_with(&dxv_cache_dir) && input.is_file() {
        input
    } else {
        let safe = friendly_path(&app.state::<MediaRoots>().ensure(&input)?);
        if is_dxv_video(&safe) {
            safe
        } else {
            let sibling = osvj_dxv::suggested_output(&safe);
            let cached = converted_dxv_path(&safe);
            if cached_dxv_fresh(&safe, &sibling) {
                sibling
            } else if cached_dxv_fresh(&safe, &cached) {
                cached
            } else {
                return Ok(DxvProbeDto {
                    is_dxv: false,
                    resolved_path: safe.display().to_string(),
                    width: 0,
                    height: 0,
                    frames: 0,
                    fps: 0.0,
                    duration_secs: 0.0,
                });
            }
        }
    };
    dxv.probe(&resolved)
}

#[tauri::command]
fn dxv_get_frame(
    dxv: State<'_, DxvPlayerState>,
    path: String,
    frame: usize,
    rgba: Option<bool>,
) -> Result<tauri::ipc::Response, String> {
    let bytes = dxv.read_gpu_frame(Path::new(&path), frame, rgba.unwrap_or(false))?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
async fn dxv_missing(app: AppHandle, paths: Vec<String>) -> Vec<String> {
    let allowed: Vec<PathBuf> = {
        let roots = app.state::<MediaRoots>();
        paths
            .iter()
            .filter_map(|path| roots.ensure(Path::new(path)).ok())
            .map(|path| friendly_path(&path))
            .collect()
    };
    tauri::async_runtime::spawn_blocking(move || {
        allowed
            .into_iter()
            .filter(|input| {
                input.is_file()
                    && !is_dxv_video(input)
                    && !cached_dxv_fresh(input, &osvj_dxv::suggested_output(input))
                    && !cached_dxv_fresh(input, &converted_dxv_path(input))
            })
            .map(|path| path.display().to_string())
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
async fn convert_video(app: AppHandle, path: String, target_height: u32) -> Result<String, String> {
    let safe = friendly_path(&app.state::<MediaRoots>().ensure(Path::new(&path))?);
    let target_height = target_height.clamp(180, 4320);
    tauri::async_runtime::spawn_blocking(move || {
        let ffmpeg =
            osvj_video_io::ffmpeg_path().ok_or_else(|| "ffmpeg no encontrado".to_owned())?;
        let input = safe;
        if !input.is_file() {
            return Err("El archivo no existe".to_owned());
        }
        let allowed_video = input
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" | "wmv" | "mxf" | "mts"
                )
            });
        if !allowed_video {
            return Err("El archivo no es un vídeo admitido".to_owned());
        }
        if is_dxv_video(&input) {
            return Ok(format!("{} - ya es DXV3", input.display()));
        }
        // Guardamos el DXV3 en la misma carpeta que el original (`<nombre>_dxv3.mov`)
        // para que quede indexado automáticamente en el buscador (sección MOV / DXV3).
        let output = osvj_dxv::suggested_output(&input);
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        if cached_dxv_fresh(&input, &output) {
            let _ = app.emit(
                "dxv-convert-progress",
                serde_json::json!({
                    "frames": 0u64,
                    "total_frames": 0u64,
                    "percent": 100.0f32,
                    "output_path": output.display().to_string(),
                    "done": true
                }),
            );
            return Ok(format!("{} - DXV3 ya existente", output.display()));
        }
        let cancel = AtomicBool::new(false);
        let target = Some((16_384, target_height));
        let emit_app = app.clone();
        let mut last_emit = Instant::now() - Duration::from_secs(1);
        let _ = emit_app.emit(
            "dxv-convert-progress",
            serde_json::json!({ "frames": 0u64, "total_frames": 0u64, "percent": 0.0f32, "fps_speed": 0.0f32, "backend": "Iniciando GPU…", "done": false }),
        );
        let result = osvj_dxv::convert_resized_with_progress(
            &ffmpeg,
            &input,
            &output,
            60.0,
            false,
            target,
            &cancel,
            |p| {
                let now = Instant::now();
                if now.duration_since(last_emit) >= Duration::from_millis(120) {
                    last_emit = now;
                    let _ = emit_app.emit(
                        "dxv-convert-progress",
                        serde_json::json!({
                            "frames": p.frames,
                            "total_frames": p.total_frames,
                            "percent": p.percent,
                            "fps_speed": p.fps_speed,
                            "backend": p.backend,
                            "done": false
                        }),
                    );
                }
            },
        );
        match result {
            Ok(summary) => {
                let _ = emit_app.emit(
                    "dxv-convert-progress",
                    serde_json::json!({
                        "frames": summary.frames,
                        "total_frames": summary.frames,
                        "percent": 100.0f32,
                        "output_path": output.display().to_string(),
                        "done": true
                    }),
                );
                Ok(format!(
                    "{} · {}×{} · {} fotogramas",
                    output.display(),
                    summary.width,
                    summary.height,
                    summary.frames
                ))
            }
            Err(err) => Err(err),
        }
    })
    .await
    .map_err(|err| err.to_string())?
}

#[derive(Clone)]
struct LightShowHandle(Arc<Mutex<LightShowController>>);

#[derive(Serialize)]
struct LightShowSnapshotDto {
    show: LightShow,
    profiles: Vec<FixtureProfile>,
    status: Vec<UniverseStatus>,
    movement_pads: Vec<PadInfo>,
    effect_pads: Vec<PadInfo>,
}

#[derive(Deserialize)]
struct LightShowControls {
    master: f32,
    blackout: bool,
    output_enabled: bool,
    bpm: f32,
    movement_size: f32,
    movement_speed: f32,
    effect_speed: f32,
}

fn build_lightshow_snapshot(controller: &LightShowController) -> LightShowSnapshotDto {
    LightShowSnapshotDto {
        show: controller.show().clone(),
        profiles: controller.profiles(),
        status: controller.universe_status(),
        movement_pads: controller.all_movement_pads(),
        effect_pads: controller.all_effect_pads(),
    }
}

#[tauri::command]
fn lightshow_snapshot(state: State<'_, LightShowHandle>) -> Result<LightShowSnapshotDto, String> {
    let controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    Ok(build_lightshow_snapshot(&controller))
}

#[tauri::command]
fn lightshow_status(state: State<'_, LightShowHandle>) -> Result<Vec<UniverseStatus>, String> {
    let controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    Ok(controller.universe_status())
}

#[tauri::command]
fn lightshow_preview(state: State<'_, LightShowHandle>) -> Result<Vec<FixtureVisualState>, String> {
    let controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    Ok(controller.live_fixture_states(Instant::now()))
}

#[tauri::command]
fn live_rtmp_list(rtmp: State<'_, RtmpBridgeManager>) -> Vec<LiveStreamInfo> {
    rtmp.list()
}

#[tauri::command]
fn live_rtmp_start_pull(
    rtmp: State<'_, RtmpBridgeManager>,
    name: String,
    url: String,
) -> Result<LiveStreamInfo, String> {
    rtmp.start_pull(name, url)
}

#[tauri::command]
fn live_rtmp_start_push(
    rtmp: State<'_, RtmpBridgeManager>,
    name: String,
    port: u16,
    stream_key: String,
) -> Result<LiveStreamInfo, String> {
    rtmp.start_push(name, port, stream_key)
}

#[tauri::command]
fn live_rtmp_stop(rtmp: State<'_, RtmpBridgeManager>, id: String) -> bool {
    rtmp.stop(&id)
}

#[tauri::command]
fn live_ndi_status(ndi: State<'_, NdiManager>) -> NdiRuntimeStatus {
    ndi.status()
}

#[tauri::command]
async fn live_ndi_discover(
    app: AppHandle,
    timeout_ms: Option<u32>,
) -> Result<Vec<NdiSourceInfo>, String> {
    let ms = timeout_ms.unwrap_or(1000);
    tauri::async_runtime::spawn_blocking(move || app.state::<NdiManager>().discover(ms))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn live_ndi_connect(ndi: State<'_, NdiManager>, source_name: String) -> Result<(), String> {
    ndi.connect(source_name)
}

#[tauri::command]
fn live_ndi_disconnect(ndi: State<'_, NdiManager>, source_name: String) -> bool {
    ndi.disconnect(&source_name)
}

#[tauri::command]
fn live_ndi_get_frame(
    ndi: State<'_, NdiManager>,
    source_name: String,
) -> Result<tauri::ipc::Response, String> {
    let bytes = ndi.latest_frame(&source_name).unwrap_or_default();
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
fn live_mobile_start(mobile: State<'_, MobileCamManager>) -> Result<MobileCamServerInfo, String> {
    mobile.start()
}

#[tauri::command]
fn live_mobile_stop(mobile: State<'_, MobileCamManager>) {
    mobile.stop();
}

#[tauri::command]
fn live_mobile_info(mobile: State<'_, MobileCamManager>) -> Option<MobileCamServerInfo> {
    mobile.info()
}

#[derive(Serialize, Clone)]
struct MonitorDto {
    index: usize,
    name: String,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    scale_factor: f64,
    is_primary: bool,
}

#[tauri::command]
fn list_monitors(app: AppHandle) -> Vec<MonitorDto> {
    let primary = app.primary_monitor().ok().flatten();
    let primary_pos = primary.as_ref().map(|m| (m.position().x, m.position().y));
    app.available_monitors()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(index, monitor)| {
            let size = monitor.size();
            let pos = monitor.position();
            let raw_name = monitor
                .name()
                .cloned()
                .unwrap_or_else(|| format!("Pantalla {}", index + 1));
            let is_primary = primary_pos == Some((pos.x, pos.y));
            MonitorDto {
                index,
                name: raw_name,
                width: size.width,
                height: size.height,
                x: pos.x,
                y: pos.y,
                scale_factor: monitor.scale_factor(),
                is_primary,
            }
        })
        .collect()
}

#[tauri::command]
fn window_action(window: tauri::Window, action: String) -> Result<(), String> {
    match action.as_str() {
        "close" => window.close().map_err(|err| err.to_string()),
        "minimize" => window.minimize().map_err(|err| err.to_string()),
        "toggle_maximize" => {
            if window.is_maximized().unwrap_or(false) {
                window.unmaximize().map_err(|err| err.to_string())
            } else {
                window.maximize().map_err(|err| err.to_string())
            }
        }
        _ => Err("Acción de ventana desconocida".to_owned()),
    }
}

#[tauri::command]
fn push_live_output_state(
    app: AppHandle,
    state: State<'_, LiveOutputState>,
    payload: serde_json::Value,
) -> Result<(), String> {
    if let Ok(mut guard) = state.latest.lock() {
        *guard = Some(payload.clone());
    }
    if app.get_webview_window("live-output").is_some() {
        let _ = app.emit_to("live-output", "live-output-state", payload);
    }
    Ok(())
}

#[tauri::command]
fn get_live_output_state(state: State<'_, LiveOutputState>) -> Option<serde_json::Value> {
    state.latest.lock().ok().and_then(|guard| guard.clone())
}

#[tauri::command]
async fn toggle_live_output(
    app: AppHandle,
    monitor: Option<usize>,
    width: Option<u32>,
    height: Option<u32>,
    fullscreen: Option<bool>,
) -> Result<bool, String> {
    if let Some(existing) = app.get_webview_window("live-output") {
        let _ = existing.close();
        return Ok(false);
    }
    let req_w = width.unwrap_or(1280).clamp(320, 7680) as f64;
    let req_h = height.unwrap_or(720).clamp(180, 4320) as f64;
    let target_monitor = monitor.and_then(|idx| {
        app.available_monitors()
            .ok()
            .and_then(|list| list.into_iter().nth(idx))
    });
    let want_fullscreen = fullscreen.unwrap_or(target_monitor.is_some());

    // Comando async para evitar el deadlock de WebView2 en Windows al crear
    // ventanas secundarias; fondo negro para evitar pantallazo blanco inicial.
    let mut builder = tauri::WebviewWindowBuilder::new(
        &app,
        "live-output",
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title(if let Some(m) = &target_monitor {
        format!(
            "OSVJ · Salida en vivo ({})",
            m.name().cloned().unwrap_or_else(|| "Externa".to_owned())
        )
    } else {
        format!("OSVJ · Salida Virtual ({}×{})", req_w as u32, req_h as u32)
    })
    .background_color(tauri::window::Color(0, 0, 0, 255))
    .inner_size(req_w, req_h)
    .decorations(!want_fullscreen)
    .resizable(true);

    if let Some(m) = &target_monitor {
        let pos = m.position();
        let size = m.size();
        let scale = m.scale_factor().max(0.5);
        builder = builder
            .position(pos.x as f64 / scale, pos.y as f64 / scale)
            .inner_size(size.width as f64 / scale, size.height as f64 / scale);
    }

    let window = builder
        .build()
        .map_err(|err| format!("No se pudo abrir la ventana de salida: {err}"))?;
    if want_fullscreen {
        let _ = window.set_fullscreen(true);
    }
    let _ = window.set_focus();
    Ok(true)
}

#[tauri::command]
fn lightshow_list_usb_dmx() -> Vec<osvj_dmx::usb_dmx::UsbDmxDeviceInfo> {
    osvj_dmx::usb_dmx::list_usb_dmx_devices()
}

#[tauri::command]
fn lightshow_chauvet_xpress_status(
    state: State<'_, LightShowHandle>,
) -> Result<osvj_dmx::chauvet_xpress::ChauvetXpressStatus, String> {
    let controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    Ok(controller.chauvet_xpress_status())
}

#[tauri::command]
fn lightshow_apply_config(
    state: State<'_, LightShowHandle>,
    show: LightShow,
) -> Result<LightShowSnapshotDto, String> {
    let mut controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    controller.replace_show(show)?;
    controller.save_if_dirty(true)?;
    Ok(build_lightshow_snapshot(&controller))
}

#[tauri::command]
fn lightshow_apply_pad(
    state: State<'_, LightShowHandle>,
    kind: String,
    pad: String,
) -> Result<LightShowSnapshotDto, String> {
    let mut controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    controller.apply_pad(&kind, &pad)?;
    Ok(build_lightshow_snapshot(&controller))
}

#[tauri::command]
fn lightshow_set_override(
    state: State<'_, LightShowHandle>,
    pad: Option<String>,
) -> Result<LightShowSnapshotDto, String> {
    let mut controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    controller.set_override(pad)?;
    Ok(build_lightshow_snapshot(&controller))
}

#[tauri::command]
fn lightshow_set_controls(
    state: State<'_, LightShowHandle>,
    controls: LightShowControls,
) -> Result<LightShowSnapshotDto, String> {
    let mut controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    controller.set_controls(
        controls.master,
        controls.blackout,
        controls.output_enabled,
        controls.bpm,
        controls.movement_size,
        controls.movement_speed,
        controls.effect_speed,
    );
    Ok(build_lightshow_snapshot(&controller))
}

#[tauri::command]
fn lightshow_import_ofl(
    state: State<'_, LightShowHandle>,
    path: String,
    data: String,
) -> Result<LightShowSnapshotDto, String> {
    let mut controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    controller.import_ofl(&path, &data)?;
    controller.save_if_dirty(true)?;
    Ok(build_lightshow_snapshot(&controller))
}

#[tauri::command]
fn lightshow_add_profile(
    state: State<'_, LightShowHandle>,
    profile: FixtureProfile,
) -> Result<LightShowSnapshotDto, String> {
    let mut controller = state
        .0
        .lock()
        .map_err(|_| "Estado de LightShow bloqueado".to_owned())?;
    controller.add_profile(profile)?;
    controller.save_if_dirty(true)?;
    Ok(build_lightshow_snapshot(&controller))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stdout(),
            "OpenSource VJ {}",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stdout(),
            "OpenSource VJ {}\n\n\
             Uso:\n  OSVJ.exe [proyecto.osvj]\n  OSVJ.exe --version\n  OSVJ.exe --help\n\n\
             Interfaz Tauri + Svelte sobre el motor Rust de OSVJ.",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }
    let comp = osvj_project_format::load_autosave().unwrap_or_else(Composition::demo);
    let lightshow_path = osvj_diagnostics::data_dir().join("lightshow.json");
    let lightshow = Arc::new(Mutex::new(LightShowController::load_or_default(
        lightshow_path,
    )));
    let tick_lightshow = Arc::clone(&lightshow);
    let _ = std::thread::Builder::new()
        .name("osvj-lightshow".to_owned())
        .spawn(move || {
            loop {
                let active = if let Ok(mut controller) = tick_lightshow.lock() {
                    controller.tick(Instant::now());
                    let _ = controller.save_if_dirty(false);
                    controller.show().output_enabled
                } else {
                    false
                };
                // Cuando la salida DMX está apagada dormimos 250 ms en lugar de
                // despertar 40 veces por segundo innecesariamente.
                std::thread::sleep(Duration::from_millis(if active { 28 } else { 250 }));
            }
        });
    tauri::Builder::default()
        .manage(BackendState {
            comp: Mutex::new(comp),
        })
        .manage(LiveOutputState::default())
        .manage(ResourcesState::default())
        .manage(MediaRoots::new())
        .manage(DxvPlayerState::default())
        .manage(RtmpBridgeManager::default())
        .manage(NdiManager::default())
        .manage(MobileCamManager::default())
        .manage(LightShowHandle(lightshow))
        .setup(|app| {
            let scope = app.asset_protocol_scope();
            if let Ok(roots) = app.state::<MediaRoots>().roots.lock() {
                for root in roots.iter() {
                    let _ = scope.allow_directory(friendly_path(root), true);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            list_media,
            classify_dropped_files,
            pick_folder,
            pick_video,
            thumbnail,
            prepare_engine_cache,
            output_preview,
            open_external,
            resource_usage,
            save_project,
            save_settings,
            dxv_probe,
            dxv_get_frame,
            dxv_missing,
            convert_video,
            list_monitors,
            window_action,
            push_live_output_state,
            get_live_output_state,
            toggle_live_output,
            lightshow_snapshot,
            lightshow_status,
            lightshow_preview,
            lightshow_list_usb_dmx,
            lightshow_chauvet_xpress_status,
            lightshow_apply_config,
            lightshow_apply_pad,
            lightshow_set_override,
            lightshow_set_controls,
            lightshow_import_ofl,
            lightshow_add_profile,
            live_rtmp_list,
            live_rtmp_start_pull,
            live_rtmp_start_push,
            live_rtmp_stop,
            live_ndi_status,
            live_ndi_discover,
            live_ndi_connect,
            live_ndi_disconnect,
            live_ndi_get_frame,
            live_mobile_start,
            live_mobile_stop,
            live_mobile_info
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar OSVJ");
}
