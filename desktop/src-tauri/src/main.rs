#![cfg_attr(windows, windows_subsystem = "windows")]

use osvj_project_model::{
    BuiltinVisual, Clip, Composition, MediaSource, OutputConfig, SliceConfig, SliceShape,
};
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::UNIX_EPOCH;
use tauri::State;

struct BackendState {
    comp: Mutex<Composition>,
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

#[tauri::command]
async fn output_preview(output: OutputDto) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || output_preview_impl(output))
        .await
        .ok()
        .flatten()
}

fn output_preview_impl(output: OutputDto) -> Option<String> {
    let (w, h) = (1280u32, 720u32);
    let mut data = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let grid = x % 64 == 0 || y % 64 == 0;
            let center = (x as i64 - w as i64 / 2).pow(2) + (y as i64 - h as i64 / 2).pow(2) < 3600;
            let r = (x * 255 / w) as u8;
            let g = (y * 255 / h) as u8;
            let b = if grid || center {
                255
            } else if (x / 64 + y / 64) % 2 == 0 {
                150
            } else {
                55
            };
            data[idx] = if grid || center { 255 } else { r };
            data[idx + 1] = if grid || center { 255 } else { g };
            data[idx + 2] = b;
            data[idx + 3] = 255;
        }
    }
    let frame = osvj_render_graph::Frame::from_rgba(w, h, data)?;
    let config = output_from_dto(&output, None);
    let canvas = osvj_output_mapping::render_output(&frame, &config);
    let image = image::RgbaImage::from_raw(canvas.width, canvas.height, canvas.data)?;
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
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

#[derive(Serialize, Clone)]
struct ClipDto {
    name: String,
    kind: String,
    path: Option<String>,
    subtitle: String,
}

#[derive(Serialize, Clone)]
struct LayerDto {
    name: String,
    opacity: f32,
    visible: bool,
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
}

#[derive(Deserialize, Clone)]
struct LayerPayload {
    name: String,
    opacity: f32,
    visible: bool,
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

fn crumbs_for(dir: &Path) -> Vec<CrumbDto> {
    let mut crumbs = Vec::new();
    for ancestor in dir.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let name = ancestor
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ancestor.display().to_string());
        crumbs.push(CrumbDto {
            name,
            path: ancestor.display().to_string(),
        });
    }
    crumbs
}

#[tauri::command]
async fn list_media(dir: Option<String>) -> Result<ListingDto, String> {
    tauri::async_runtime::spawn_blocking(move || list_media_impl(dir))
        .await
        .map_err(|err| err.to_string())?
}

fn list_media_impl(dir: Option<String>) -> Result<ListingDto, String> {
    let path = dir
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_dir);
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
        parent: path.parent().map(|p| p.display().to_string()),
        crumbs: crumbs_for(&path),
        items,
    })
}

#[tauri::command]
async fn pick_folder() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .pick_folder()
            .map(|path| path.display().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
async fn pick_video() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| {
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
    .flatten()
}

#[tauri::command]
async fn thumbnail(path: String) -> Option<ThumbResult> {
    tauri::async_runtime::spawn_blocking(move || thumbnail_impl(path))
        .await
        .ok()
        .flatten()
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
    for (li, layer_payload) in project.layers.iter().enumerate() {
        if let Some(layer) = comp.layers.get_mut(li) {
            layer.name = layer_payload.name.clone();
            layer.opacity = layer_payload.opacity.clamp(0.0, 1.0);
            layer.visible = layer_payload.visible;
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
async fn dxv_missing(paths: Vec<String>) -> Vec<String> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .into_iter()
            .filter(|path| {
                let input = Path::new(path);
                input.is_file()
                    && !is_dxv_video(input)
                    && !cached_dxv_fresh(input, &converted_dxv_path(input))
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
async fn convert_video(path: String, target_height: u32) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ffmpeg =
            osvj_video_io::ffmpeg_path().ok_or_else(|| "ffmpeg no encontrado".to_owned())?;
        let input = PathBuf::from(&path);
        if !input.is_file() {
            return Err("El archivo no existe".to_owned());
        }
        if is_dxv_video(&input) {
            return Ok(format!("{} - ya es DXV3", input.display()));
        }
        let output = converted_dxv_path(&input);
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        if cached_dxv_fresh(&input, &output) {
            return Ok(format!("{} - DXV3 en caché", output.display()));
        }
        let cancel = AtomicBool::new(false);
        let target = (target_height > 0).then_some((16_384, target_height.max(180)));
        osvj_dxv::convert_resized(
            &ffmpeg,
            &input,
            &output,
            60.0,
            false,
            target,
            &cancel,
            |_frames| {},
        )
        .map(|summary| {
            format!(
                "{} · {}×{} · {} fotogramas",
                output.display(),
                summary.width,
                summary.height,
                summary.frames
            )
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

fn main() {
    let comp = osvj_project_format::load_autosave().unwrap_or_else(Composition::demo);
    tauri::Builder::default()
        .manage(BackendState {
            comp: Mutex::new(comp),
        })
        .manage(ResourcesState::default())
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            list_media,
            pick_folder,
            pick_video,
            thumbnail,
            prepare_engine_cache,
            output_preview,
            open_external,
            resource_usage,
            save_project,
            save_settings,
            dxv_missing,
            convert_video
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar OSVJ");
}
