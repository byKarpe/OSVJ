//! Logs, diagnóstico y rutas de datos del producto.
//!
//! # Responsabilidad
//!
//! Ser la dependencia transversal mínima del workspace: un logger a fichero,
//! rutas de configuración y un gancho de pánico que deja rastro.
//!
//! # Reglas
//!
//! - No depende de ningún otro crate del workspace.
//! - Nada de logging dentro del bucle de audio o de render: se registra por
//!   eventos, no por frame.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static LOG_FILE: OnceLock<Mutex<File>> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();

struct FileLogger;

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let Some(file) = LOG_FILE.get() else {
            return;
        };
        let Ok(mut file) = file.lock() else {
            return;
        };
        let elapsed = START
            .get()
            .map_or(0.0, |start| start.elapsed().as_secs_f64());
        let _ = writeln!(
            file,
            "[{:8.3}s] {:<5} {}: {}",
            elapsed,
            record.level(),
            record.target(),
            record.args()
        );
        let _ = file.flush();
    }

    fn flush(&self) {
        if let Some(file) = LOG_FILE.get()
            && let Ok(mut file) = file.lock()
        {
            let _ = file.flush();
        }
    }
}

/// Carpeta de datos de la aplicación (`%LOCALAPPDATA%\OSVJ`).
#[must_use]
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("OSVJ")
}

/// Ruta del fichero de log.
#[must_use]
pub fn log_path() -> PathBuf {
    data_dir().join("osvj.log")
}

/// Ruta del autosave.
#[must_use]
pub fn autosave_path() -> PathBuf {
    data_dir().join("autosave.osvj")
}

/// Ruta del fichero de ajustes.
#[must_use]
pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

/// Inicializa el logger a fichero. Es idempotente y tolerante a errores.
pub fn init() {
    let _ = START.set(Instant::now());
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);

    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
        .ok();

    if let Some(file) = file {
        let _ = LOG_FILE.set(Mutex::new(file));
        let logger = Box::leak(Box::new(FileLogger));
        let _ = log::set_logger(logger);
        log::set_max_level(log::LevelFilter::Info);
    }

    log::info!(
        "OpenSource VJ {} — inicio {}",
        env!("CARGO_PKG_VERSION"),
        unix_timestamp()
    );

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("PANICO: {info}");
        default_hook(info);
    }));
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
