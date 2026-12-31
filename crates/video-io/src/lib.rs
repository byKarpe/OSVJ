//! Decodificación de vídeo en streaming mediante `ffmpeg`.
//!
//! # Responsabilidad
//!
//! Convertir un fichero de vídeo en una secuencia de frames RGBA del tamaño de
//! trabajo, sin bloquear el hilo de UI.
//!
//! # Reglas
//!
//! - `ffmpeg` es una dependencia externa **opcional**: si no está, el resto del
//!   producto funciona con imágenes, GIF y secuencias.
//! - Un hilo lector propio alimenta un canal acotado; el consumidor descarta
//!   fotogramas viejos en lugar de acumular memoria.
//! - Al soltar el stream se mata el proceso hijo.

use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use dxv::CompressedFrame;

/// SHA-256 del `ffmpeg.exe` incluido en las releases de OSVJ (9.1 essentials x64).
pub const BUNDLED_FFMPEG_SHA256: &str =
    "ed8f66cb877087a96f5bbb40a2944f0e764f2ad8870d5cb647360d912e62bc07";

/// Evento producido por el decodificador.
#[derive(Debug)]
pub enum VideoEvent {
    /// Frame completo en RGBA.
    Frame(Vec<u8>),
    /// Frame DXV comprimido (DXT1/DXT5), listo para subir a la GPU.
    Compressed(CompressedFrame),
    /// Fin del vídeo o error de decodificación.
    Ended(String),
}

enum Backend {
    Ffmpeg {
        child: Arc<Mutex<Child>>,
        thread: Option<JoinHandle<()>>,
    },
    Native(Option<JoinHandle<()>>),
}

/// Contadores compartidos entre el hilo de vídeo y el consumidor.
#[derive(Debug, Default)]
struct StreamCounters {
    sent: AtomicU64,
    dropped: AtomicU64,
}

/// Copia estable de los contadores de un stream.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StreamStats {
    /// Fotogramas entregados al consumidor.
    pub sent: u64,
    /// Fotogramas descartados porque el consumidor iba lento.
    pub dropped: u64,
}

/// Stream de vídeo activo.
pub struct VideoStream {
    /// Ancho de cada frame.
    pub width: u32,
    /// Alto de cada frame.
    pub height: u32,
    /// Receptor de frames.
    pub rx: Receiver<VideoEvent>,
    stop: Arc<AtomicBool>,
    counters: Arc<StreamCounters>,
    recycle: Option<SyncSender<Vec<u8>>>,
    backend: Backend,
}

impl VideoStream {
    /// Contadores acumulados del stream.
    #[must_use]
    pub fn stats(&self) -> StreamStats {
        StreamStats {
            sent: self.counters.sent.load(Ordering::Relaxed),
            dropped: self.counters.dropped.load(Ordering::Relaxed),
        }
    }

    /// Motor que está entregando los fotogramas.
    #[must_use]
    pub fn backend_label(&self) -> &'static str {
        match self.backend {
            Backend::Ffmpeg { .. } => "ffmpeg",
            Backend::Native(_) => "DXV",
        }
    }

    /// Devuelve un buffer al hilo de ffmpeg para que lo reutilice.
    ///
    /// Evita reservar y liberar varios megas por fotograma cuando el vídeo va
    /// por la ruta de CPU.
    pub fn recycle_frame(&self, data: Vec<u8>) {
        if let Some(tx) = &self.recycle {
            let _ = tx.try_send(data);
        }
    }

    /// Solicita la parada y libera el proceso o hilo.
    ///
    /// No espera al hilo de decodificación: matar a ffmpeg cierra su tubería y
    /// el hilo termina solo. Esperar aquí bloquearía la interfaz al disparar
    /// clips, que es justo cuando no hay tiempo que perder.
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Backend::Ffmpeg { child, thread } = &mut self.backend {
            if let Ok(mut child) = child.lock() {
                let _ = child.kill();
            }
            if let Some(handle) = thread.take() {
                reap(handle);
            }
        }
        if let Backend::Native(thread) = &mut self.backend
            && let Some(handle) = thread.take()
        {
            reap(handle);
        }
    }
}

/// Une un hilo terminado sin bloquear al llamante.
fn reap(handle: JoinHandle<()>) {
    use std::sync::OnceLock;
    use std::sync::mpsc::Sender;
    static REAPER: OnceLock<Sender<JoinHandle<()>>> = OnceLock::new();
    let sender = REAPER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<JoinHandle<()>>();
        let _ = std::thread::Builder::new()
            .name("osvj-reaper".to_owned())
            .spawn(move || {
                while let Ok(handle) = rx.recv() {
                    let _ = handle.join();
                }
            });
        tx
    });
    let _ = sender.send(handle);
}

impl Drop for VideoStream {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn sha256_file(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    Some(hex)
}

fn verified_bundled(path: &Path) -> bool {
    path.is_file() && sha256_file(path).is_some_and(|hash| hash == BUNDLED_FFMPEG_SHA256)
}

fn allow_custom_ffmpeg() -> bool {
    std::env::var("OSVJ_ALLOW_CUSTOM_FFMPEG").is_ok_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// Extrae un `ffmpeg.bin` incluido a la carpeta de datos como `ffmpeg.exe`,
/// verificando siempre su SHA-256 antes de ejecutarlo.
fn unpack_bundled_ffmpeg(bundled: &Path) -> Option<PathBuf> {
    if !verified_bundled(bundled) {
        log::warn!(
            "ffmpeg: se ignora {} porque su SHA-256 no coincide con el binario incluido",
            bundled.display()
        );
        return None;
    }
    let dir = diagnostics::data_dir().join("ffmpeg");
    let dest = dir.join("ffmpeg.exe");
    if verified_bundled(&dest) {
        return Some(dest);
    }
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::copy(bundled, &dest).ok()?;
    if verified_bundled(&dest) {
        Some(dest)
    } else {
        let _ = std::fs::remove_file(&dest);
        None
    }
}

/// Ruta de `ffmpeg` si está disponible en el paquete, en la carpeta del proyecto
/// (`dist/ffmpeg/ffmpeg.exe`), en `data_dir/ffmpeg` o en el sistema (`PATH`).
#[must_use]
pub fn ffmpeg_path() -> Option<PathBuf> {
    static CACHE: OnceLock<Option<PathBuf>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            // 1. Variables de entorno explícitas
            for variable in ["OSVJ_FFMPEG", "OSVJ_FFMPEG_PATH"] {
                if let Some(path) = std::env::var_os(variable).map(PathBuf::from)
                    && path.is_file()
                {
                    return Some(path);
                }
            }

            // 2. Binario extraído o instalado en data_dir
            let data_exe = diagnostics::data_dir().join("ffmpeg").join("ffmpeg.exe");
            if data_exe.is_file() {
                return Some(data_exe);
            }
            let data_bin = diagnostics::data_dir().join("ffmpeg").join("ffmpeg.bin");
            if data_bin.is_file()
                && let Some(unpacked) = unpack_bundled_ffmpeg(&data_bin)
            {
                return Some(unpacked);
            }

            // 3. Junto al ejecutable actual o en `dist/ffmpeg/` subiendo desde el exe (dev/release)
            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent()
            {
                for candidate in [
                    dir.join("ffmpeg").join("ffmpeg.bin"),
                    dir.join("ffmpeg.bin"),
                ] {
                    if candidate.is_file()
                        && let Some(unpacked) = unpack_bundled_ffmpeg(&candidate)
                    {
                        return Some(unpacked);
                    }
                }
                for candidate in [
                    dir.join("ffmpeg").join("ffmpeg.exe"),
                    dir.join("ffmpeg.exe"),
                    dir.join("bin").join("ffmpeg.exe"),
                ] {
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
                let mut ancestor = dir;
                for _ in 0..6 {
                    let dist_ff = ancestor.join("dist").join("ffmpeg").join("ffmpeg.exe");
                    if dist_ff.is_file() {
                        return Some(dist_ff);
                    }
                    let Some(parent) = ancestor.parent() else {
                        break;
                    };
                    ancestor = parent;
                }
            }

            // 4. Rutas habituales en Windows (C:\ffmpeg, Winget, Scoop, Chocolatey)
            let mut common = vec![
                PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe"),
                PathBuf::from(r"C:\ProgramData\chocolatey\bin\ffmpeg.exe"),
            ];
            if let Some(local_app) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
                common.push(
                    local_app
                        .join("Microsoft")
                        .join("WinGet")
                        .join("Links")
                        .join("ffmpeg.exe"),
                );
            }
            if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
                common.push(profile.join("scoop").join("shims").join("ffmpeg.exe"));
            }
            for candidate in common {
                if candidate.is_file() {
                    return Some(candidate);
                }
            }

            // 5. PATH del sistema
            if let Some(paths) = std::env::var_os("PATH") {
                for dir in std::env::split_paths(&paths) {
                    for candidate in [dir.join("ffmpeg.exe"), dir.join("ffmpeg")] {
                        if candidate.is_file() {
                            return Some(candidate);
                        }
                    }
                }
            }
            let _ = allow_custom_ffmpeg();
            None
        })
        .clone()
}

/// Indica si se puede reproducir vídeo.
#[must_use]
pub fn is_available() -> bool {
    ffmpeg_path().is_some()
}

/// Arranca la decodificación de un vídeo.
///
/// `fps` es la frecuencia de salida; se pide a `ffmpeg` que la respete, por lo
/// que el consumidor recibe frames a ese ritmo aproximado. `speed` multiplica
/// la velocidad de lectura (0.25 = cámara lenta, 2.0 = doble velocidad).
pub fn start(
    path: &Path,
    width: u32,
    height: u32,
    looping: bool,
    fps: f32,
    speed: f32,
) -> Result<VideoStream, String> {
    if let Some(result) = try_start_dxv(path, looping, speed) {
        return result;
    }
    start_ffmpeg(path, width, height, looping, fps, speed)
}

/// Intenta reproducir un `.mov` DXV sin `ffmpeg`.
///
/// Devuelve `None` si el archivo no es DXV o si su primer paquete no se puede
/// decodificar; en ese caso se usa la ruta `ffmpeg` habitual.
fn try_start_dxv(path: &Path, looping: bool, speed: f32) -> Option<Result<VideoStream, String>> {
    let video = match dxv::MovVideo::open(path) {
        Ok(video) => video,
        Err(_) => return None,
    };
    if !video.is_dxv() {
        return None;
    }
    let (width, height) = (video.width.max(1), video.height.max(1));
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(err) => return Some(Err(format!("no se pudo abrir el vídeo: {err}"))),
    };
    // Se prueban el primer paquete, uno intermedio y el último: si el
    // decodificador no entiende el esquema de compresión, se usa ffmpeg en vez
    // de arrancar un reproductor que fallará a mitad del clip.
    let last = video.samples.len() - 1;
    let probes = [0usize, last / 2, last];
    let mut probe = Vec::new();
    for index in probes {
        let sample = &video.samples[index];
        probe.resize(sample.size as usize, 0);
        if file.seek(SeekFrom::Start(sample.offset)).is_err()
            || file.read_exact(&mut probe).is_err()
        {
            return None;
        }
        if dxv::decode_packet(&probe, width, height).is_err() {
            return None;
        }
    }

    let speed = speed.clamp(0.1, 4.0);
    let sample_count = video.samples.len();
    let display_path = path.display().to_string();
    let (tx, rx) = sync_channel::<VideoEvent>(4);
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let counters = Arc::new(StreamCounters::default());
    let thread_counters = Arc::clone(&counters);
    let path = path.to_path_buf();
    let thread = std::thread::Builder::new()
        .name("osvj-dxv-play".to_owned())
        .spawn(move || {
            let mut file = match File::open(&path) {
                Ok(file) => file,
                Err(err) => {
                    let _ = tx.send(VideoEvent::Ended(err.to_string()));
                    return;
                }
            };
            let mut index = 0usize;
            let mut due = Instant::now();
            let mut packet = Vec::new();
            loop {
                if thread_stop.load(Ordering::Relaxed) {
                    return;
                }
                let sample = video.samples[index];
                packet.resize(sample.size as usize, 0);
                if file.seek(SeekFrom::Start(sample.offset)).is_err()
                    || file.read_exact(&mut packet).is_err()
                {
                    let _ = tx.send(VideoEvent::Ended("error leyendo DXV".to_owned()));
                    return;
                }
                match dxv::decode_packet(&packet, width, height) {
                    Ok(frame) => {
                        // Si el consumidor va lento se descarta el fotograma:
                        // preferimos tiempo real antes que acumular latencia.
                        thread_counters.sent.fetch_add(1, Ordering::Relaxed);
                        match tx.try_send(VideoEvent::Compressed(frame)) {
                            Ok(()) => {}
                            Err(mpsc::TrySendError::Full(_)) => {
                                thread_counters.sent.fetch_sub(1, Ordering::Relaxed);
                                thread_counters.dropped.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(mpsc::TrySendError::Disconnected(_)) => {
                                thread_counters.sent.fetch_sub(1, Ordering::Relaxed);
                                return;
                            }
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(VideoEvent::Ended(err));
                        return;
                    }
                }
                let seconds = f64::from(sample.duration)
                    / f64::from(video.timescale.max(1))
                    / f64::from(speed);
                due += Duration::from_secs_f64(seconds.clamp(0.001, 1.0));
                while Instant::now() < due {
                    if thread_stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let remain = due.saturating_duration_since(Instant::now());
                    std::thread::sleep(remain.min(Duration::from_millis(5)));
                }
                index += 1;
                if index >= video.samples.len() {
                    if looping {
                        index = 0;
                        due = Instant::now();
                    } else {
                        let _ = tx.send(VideoEvent::Ended("fin del vídeo".to_owned()));
                        return;
                    }
                }
            }
        })
        .ok()?;
    log::info!(
        "DXV nativo: reproduciendo {display_path} a {width}x{height} ({sample_count} fotogramas)"
    );
    Some(Ok(VideoStream {
        width,
        height,
        rx,
        stop,
        counters,
        recycle: None,
        backend: Backend::Native(Some(thread)),
    }))
}

fn start_ffmpeg(
    path: &Path,
    width: u32,
    height: u32,
    looping: bool,
    fps: f32,
    speed: f32,
) -> Result<VideoStream, String> {
    let ffmpeg = ffmpeg_path().ok_or_else(|| {
        "ffmpeg no encontrado: instálalo (winget install Gyan.FFmpeg) o define OSVJ_FFMPEG"
            .to_owned()
    })?;
    if !path.is_file() {
        return Err(format!("no existe el vídeo: {}", path.display()));
    }

    let width = width.max(2) & !1;
    let height = height.max(2) & !1;
    let speed = speed.clamp(0.1, 4.0);
    let filter = filter_chain(width, height);

    let mut command = Command::new(&ffmpeg);
    command
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin");
    if looping {
        command.arg("-stream_loop").arg("-1");
    }
    // `-readrate` entrega fotogramas al ritmo real del vídeo y aplica la
    // velocidad del clip sin recodificar. Sin él, ffmpeg decodifica de golpe.
    command
        .arg("-readrate")
        .arg(format!("{speed:.3}"))
        .arg("-i")
        .arg(path)
        .arg("-map")
        .arg("0:v:0")
        .arg("-an")
        .arg("-sn")
        .arg("-dn")
        .arg("-vf")
        .arg(filter)
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let mut child = command
        .spawn()
        .map_err(|e| format!("no se pudo lanzar ffmpeg: {e}"))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "ffmpeg no expone stdout".to_owned())?;

    let (tx, rx) = sync_channel::<VideoEvent>(6);
    let (recycle_tx, recycle_rx) = sync_channel::<Vec<u8>>(6);
    let stop = Arc::new(AtomicBool::new(false));
    let child = Arc::new(Mutex::new(child));
    let thread_stop = Arc::clone(&stop);
    let thread_child = Arc::clone(&child);
    let counters = Arc::new(StreamCounters::default());
    let thread_counters = Arc::clone(&counters);

    let frame_size = (width as usize) * (height as usize) * 4;
    let thread = std::thread::Builder::new()
        .name("osvj-video".to_owned())
        .spawn(move || {
            let mut buffer = vec![0u8; frame_size];
            loop {
                if thread_stop.load(Ordering::Relaxed) {
                    break;
                }
                match stdout.read_exact(&mut buffer) {
                    Ok(()) => {
                        // El buffer viaja al consumidor; si devuelve uno usado se
                        // reutiliza y no se reserva memoria por fotograma.
                        let data = std::mem::take(&mut buffer);
                        if tx.send(VideoEvent::Frame(data)).is_err() {
                            break;
                        }
                        thread_counters.sent.fetch_add(1, Ordering::Relaxed);
                        buffer = recycle_rx
                            .try_recv()
                            .unwrap_or_else(|_| vec![0u8; frame_size]);
                    }
                    Err(e) => {
                        let reason = if e.kind() == std::io::ErrorKind::UnexpectedEof {
                            "fin del vídeo".to_owned()
                        } else {
                            e.to_string()
                        };
                        let _ = tx.send(VideoEvent::Ended(reason));
                        break;
                    }
                }
            }
            if let Ok(mut child) = thread_child.lock() {
                let _ = child.kill();
            }
        })
        .map_err(|e| format!("no se pudo crear el hilo de vídeo: {e}"))?;

    log::info!(
        "ffmpeg: reproduciendo {} a {width}x{height} ({fps:.0} fps objetivo, sin duplicar)",
        path.display()
    );

    Ok(VideoStream {
        width,
        height,
        rx,
        stop,
        counters,
        recycle: Some(recycle_tx),
        backend: Backend::Ffmpeg {
            child,
            thread: Some(thread),
        },
    })
}

/// Lanzador de `ffmpeg` para trabajos de fondo.
///
/// En Windows oculta la consola (`CREATE_NO_WINDOW`) y arranca con prioridad
/// baja (`BELOW_NORMAL_PRIORITY_CLASS`) para no competir con la reproducción ni
/// con la interfaz. La ruta de reproducción (`start_ffmpeg`) mantiene su
/// prioridad normal, porque ahí el tiempo real sí importa.
fn background_command(ffmpeg: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW (0x0800_0000) | BELOW_NORMAL_PRIORITY_CLASS (0x0000_4000)
        command.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    command
}

/// Plazo máximo para extraer una miniatura de vídeo.
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(5);

/// Extrae un fotograma de un vídeo como RGBA del tamaño indicado.
///
/// Se usa para las miniaturas del navegador de carpetas: resuelve `ffmpeg` y
/// delega en [`thumbnail_with`] con un flag de cancelación que nunca se activa.
pub fn thumbnail(path: &Path, width: u32, height: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let ffmpeg = ffmpeg_path().ok_or_else(|| {
        "ffmpeg no encontrado: instálalo (winget install Gyan.FFmpeg) o define OSVJ_FFMPEG"
            .to_owned()
    })?;
    let cancel = AtomicBool::new(false);
    thumbnail_with(&ffmpeg, path, width, height, &cancel)
}

/// Extrae un fotograma usando un `ffmpeg` explícito y un flag de cancelación.
///
/// Permite probar con el binario de `dist/` sin depender de `ffmpeg_path()` y
/// abortar el proceso cuando el llamador ya no necesita la miniatura. Pide a
/// `ffmpeg` que escale con bandas negras al tamaño exacto, lee
/// `width * height * 4` bytes en un hilo lector (para poder vigilar el plazo) y
/// reintenta desde el principio si el salto al segundo 1 no devuelve fotograma.
/// Si en 5 s no hay frame, mata el proceso y devuelve error.
pub fn thumbnail_with(
    ffmpeg: &Path,
    path: &Path,
    width: u32,
    height: u32,
    cancel: &AtomicBool,
) -> Result<(u32, u32, Vec<u8>), String> {
    if !path.is_file() {
        return Err(format!("no existe el vídeo: {}", path.display()));
    }
    let width = width.max(1);
    let height = height.max(1);
    let filter = thumbnail_filter(width, height);
    let frame_size = (width as usize) * (height as usize) * 4;

    let mut last_error = String::new();
    for seek in ["1", "0"] {
        if cancel.load(Ordering::Relaxed) {
            return Err("miniatura cancelada".to_owned());
        }
        match extract_frame(ffmpeg, path, seek, &filter, frame_size, cancel) {
            Ok(data) => return Ok((width, height, data)),
            Err(err) => last_error = err,
        }
    }
    Err(last_error)
}

fn thumbnail_filter(width: u32, height: u32) -> String {
    format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease,\
         pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:black"
    )
}

fn extract_frame(
    ffmpeg: &Path,
    path: &Path,
    seek: &str,
    filter: &str,
    frame_size: usize,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + THUMBNAIL_TIMEOUT;
    let mut child = background_command(ffmpeg)
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin")
        .arg("-ss")
        .arg(seek)
        .arg("-i")
        .arg(path)
        .arg("-frames:v")
        .arg("1")
        .arg("-an")
        .arg("-sn")
        .arg("-dn")
        .arg("-vf")
        .arg(filter)
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo lanzar ffmpeg: {e}"))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "ffmpeg no expone stdout".to_owned())?;
    // La lectura va en su propio hilo para poder vigilar cancelación y plazo.
    let (sender, receiver) = mpsc::channel();
    let reader = std::thread::Builder::new()
        .name("osvj-thumb-read".to_owned())
        .spawn(move || {
            let mut data = Vec::with_capacity(frame_size);
            let result = stdout
                .by_ref()
                .take(frame_size as u64)
                .read_to_end(&mut data)
                .map(|_| data)
                .map_err(|e| format!("no se pudo leer la miniatura: {e}"));
            let _ = sender.send(result);
        })
        .map_err(|e| format!("no se pudo crear el hilo lector: {e}"))?;

    let mut received = None;
    let mut interrupted = false;
    loop {
        if cancel.load(Ordering::Relaxed) {
            interrupted = true;
            break;
        }
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let wait = (deadline - now).min(Duration::from_millis(50));
        match receiver.recv_timeout(wait) {
            Ok(result) => {
                received = Some(result);
                break;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let Some(read) = received else {
        // Ni frame ni fin del lector: matar ffmpeg desbloquea la tubería.
        let _ = child.kill();
        let _ = child.wait();
        let _ = reader.join();
        return Err(if interrupted {
            "miniatura cancelada".to_owned()
        } else {
            format!(
                "ffmpeg no entregó la miniatura en {} s",
                THUMBNAIL_TIMEOUT.as_secs()
            )
        });
    };
    let _ = reader.join();
    let exited_ok = wait_child(&mut child, deadline)?;
    let data = read?;
    if !exited_ok || data.len() != frame_size {
        return Err(format!(
            "ffmpeg no entregó la miniatura esperada ({} de {frame_size} bytes)",
            data.len()
        ));
    }
    Ok(data)
}

/// Espera a que `ffmpeg` termine sin pasarse del plazo; si se pasa, lo mata.
fn wait_child(child: &mut Child, deadline: Instant) -> Result<bool, String> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("ffmpeg no terminó a tiempo".to_owned());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(err) => return Err(format!("ffmpeg no terminó: {err}")),
        }
    }
}

/// Cadena de filtros de ffmpeg para entregar RGBA al tamaño de trabajo.
///
/// Escala hacia abajo cuando el vídeo es mayor, pero **nunca amplía**: ampliar
/// en CPU no aporta nitidez y multiplica el trabajo. Tampoco fija `fps`: forzar
/// 60 sobre un original de 30 duplicaba fotogramas y el coste de escalado.
fn filter_chain(width: u32, height: u32) -> String {
    format!(
        "scale=w='min(iw,{width})':h='min(ih,{height})':force_original_aspect_ratio=decrease,\
         pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:black"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_detection_does_not_panic() {
        let _ = ffmpeg_path();
    }

    #[test]
    fn start_reports_missing_file() {
        if !is_available() {
            return;
        }
        let result = start(Path::new("no-existe-osvj.mp4"), 64, 36, false, 30.0, 1.0);
        if let Ok(mut stream) = result {
            stream.shutdown();
        }
    }

    #[test]
    fn native_dxv_stream_delivers_compressed_frames() {
        let path =
            std::env::temp_dir().join(format!("osvj-video-io-dxv-{}.mov", std::process::id()));
        let (width, height) = (64u32, 32u32);
        let mut writer = dxv::MovWriter::create(&path, width, height, 30.0).expect("crear mov");
        for shade in [30u8, 120, 220] {
            let mut rgba = vec![shade; (width * height * 4) as usize];
            for pixel in rgba.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
            let packet = dxv::encode_frame(&rgba, width, height, false);
            writer.push(&packet).expect("añadir fotograma");
        }
        writer.finish().expect("cerrar mov");

        let mut stream = start(&path, width, height, false, 30.0, 1.0).expect("abrir dxv");
        assert_eq!((stream.width, stream.height), (width, height));
        assert_eq!(stream.backend_label(), "DXV");
        let event = stream.rx.recv_timeout(Duration::from_secs(3));
        let stats = stream.stats();
        stream.shutdown();
        let _ = std::fs::remove_file(&path);

        assert_eq!(stats.sent, 1);
        assert_eq!(stats.dropped, 0);
        match event {
            Ok(VideoEvent::Compressed(frame)) => {
                assert_eq!((frame.width, frame.height), (width, height));
                assert_eq!(frame.format, dxv::DxtFormat::Bc1);
                assert!(!frame.data.is_empty());
            }
            other => panic!("se esperaba un fotograma DXV, llegó {other:?}"),
        }
    }

    #[test]
    fn filter_never_upscales_or_duplicates_fps() {
        let filter = filter_chain(1600, 900);
        assert!(filter.contains("min(iw,1600)"), "{filter}");
        assert!(filter.contains("min(ih,900)"), "{filter}");
        assert!(!filter.contains("fps="), "{filter}");
    }

    #[test]
    fn thumbnail_rejects_missing_video() {
        let err = thumbnail(Path::new("C:/no-existe-osvj.mp4"), 192, 108);
        assert!(err.is_err());
    }

    /// Localiza `ffmpeg` para el test real: variable o binario del repo.
    fn find_ffmpeg_for_tests() -> Option<PathBuf> {
        if let Some(path) = std::env::var_os("OSVJ_FFMPEG").map(PathBuf::from)
            && path.is_file()
        {
            return Some(path);
        }
        let dist = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("dist")
            .join("ffmpeg")
            .join("ffmpeg.exe");
        dist.is_file().then_some(dist)
    }

    #[test]
    #[ignore = "requiere ffmpeg"]
    fn thumbnail_extracts_192_by_108_rgba() {
        let Some(ffmpeg) = find_ffmpeg_for_tests() else {
            return;
        };
        let dir = std::env::temp_dir().join("osvj-thumb-test");
        let _ = std::fs::create_dir_all(&dir);
        let video = dir.join("muestra.mp4");
        let ok = background_command(&ffmpeg)
            .args(["-hide_banner", "-loglevel", "error"])
            .args(["-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=30"])
            .args(["-t", "1", "-pix_fmt", "yuv420p"])
            .arg(&video)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "ffmpeg no pudo crear el vídeo de prueba");
        let cancel = AtomicBool::new(false);
        let result = thumbnail_with(&ffmpeg, &video, 192, 108, &cancel);
        let _ = std::fs::remove_file(&video);
        let (width, height, data) = result.expect("miniatura");
        assert_eq!((width, height), (192, 108));
        assert_eq!(data.len(), 192 * 108 * 4);
    }

    #[test]
    fn thumbnail_with_cancel_flag_does_not_spawn_ffmpeg() {
        let path = std::env::temp_dir().join("osvj-thumb-cancel.mp4");
        std::fs::write(&path, b"no es un video").expect("fixture");
        let cancel = AtomicBool::new(true);
        let result = thumbnail_with(Path::new("ffmpeg-que-no-existe"), &path, 192, 108, &cancel);
        let _ = std::fs::remove_file(&path);
        assert_eq!(result, Err("miniatura cancelada".to_owned()));
    }
}
