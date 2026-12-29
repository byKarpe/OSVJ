//! Búsqueda de medios en todo el equipo, en segundo plano.
//!
//! La búsqueda recorre primero el perfil del usuario y después las unidades
//! fijas, saltando carpetas de sistema. Los resultados se envían por canal a
//! medida que aparecen, así que la interfaz sigue respondiendo. El trabajo se
//! cancela al cambiar la consulta o cerrar la aplicación.

use crate::i18n::t;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Máximo de resultados que se conservan.
pub const MAX_RESULTS: usize = 160;

/// Clasifica la coincidencia de `query` con un nombre y su ruta:
/// `0` prefijo del nombre, `1` contiene en el nombre, `2` contiene en la
/// ruta y `3` consulta vacía. Sin coincidencia devuelve `None`.
#[must_use]
pub fn rank_match(query: &str, name: &str, path: &str) -> Option<u32> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Some(3);
    }
    let lowered_name = name.to_lowercase();
    if lowered_name.starts_with(&needle) {
        Some(0)
    } else if lowered_name.contains(&needle) {
        Some(1)
    } else if path.to_lowercase().contains(&needle) {
        Some(2)
    } else {
        None
    }
}
/// Tiempo sin escribir antes de lanzar la búsqueda.
const DEBOUNCE: Duration = Duration::from_millis(450);
/// Entradas del sistema que se visitan como máximo en una búsqueda.
const MAX_VISITED: usize = 150_000;
/// Profundidad máxima de carpetas.
const MAX_DEPTH: u32 = 18;

/// Estado de una búsqueda de medios en segundo plano.
pub struct MediaSearch {
    /// Texto que escribe el usuario (se edita directamente desde la UI).
    pub query: String,
    last_query: String,
    changed_at: Instant,
    started_for: Option<String>,
    receiver: Option<Receiver<PathBuf>>,
    cancel: Arc<AtomicBool>,
    results: Vec<PathBuf>,
}

impl MediaSearch {
    /// Crea una búsqueda vacía.
    #[must_use]
    pub fn new() -> Self {
        Self {
            query: String::new(),
            last_query: String::new(),
            changed_at: Instant::now(),
            started_for: None,
            receiver: None,
            cancel: Arc::new(AtomicBool::new(false)),
            results: Vec::new(),
        }
    }

    /// Avanza la búsqueda: recoge resultados y lanza la consulta tras la pausa.
    pub fn tick(&mut self) {
        if self.query != self.last_query {
            self.last_query.clone_from(&self.query);
            self.changed_at = Instant::now();
            self.cancel_search();
            self.started_for = None;
            self.results.clear();
        }

        self.poll();

        let trimmed = self.query.trim().to_owned();
        if trimmed.is_empty() {
            self.cancel_search();
            self.results.clear();
            self.started_for = None;
        } else if self.receiver.is_none()
            && self.started_for.as_deref() != Some(trimmed.as_str())
            && self.changed_at.elapsed() >= DEBOUNCE
        {
            self.start(&trimmed);
        }
    }

    /// Resultados encontrados hasta ahora (rutas de ficheros de medios).
    #[must_use]
    pub fn results(&self) -> &[PathBuf] {
        &self.results
    }

    /// Indica si hay una búsqueda en curso o esperando para empezar.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.receiver.is_some()
            || (!self.query.trim().is_empty()
                && self.started_for.as_deref() != Some(self.query.trim()))
    }

    /// Cancela cualquier búsqueda en curso.
    pub fn cancel_search(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.receiver = None;
    }

    fn poll(&mut self) {
        let Some(receiver) = &self.receiver else {
            return;
        };
        let mut disconnected = false;
        loop {
            match receiver.try_recv() {
                Ok(path) => {
                    if self.results.len() < MAX_RESULTS {
                        self.results.push(path);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            self.receiver = None;
            self.results.sort_by(|a, b| {
                a.file_name()
                    .map(std::ffi::OsStr::to_ascii_lowercase)
                    .cmp(&b.file_name().map(std::ffi::OsStr::to_ascii_lowercase))
            });
            self.results.dedup();
        }
    }

    fn start(&mut self, query: &str) {
        self.cancel_search();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        self.cancel = cancel;
        self.started_for = Some(query.to_owned());

        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);

        let needle = query.to_lowercase();
        std::thread::spawn(move || search_equipment(&needle, &worker_cancel, &sender));
    }
}

impl Default for MediaSearch {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for MediaSearch {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn search_equipment(query: &str, cancel: &AtomicBool, sender: &mpsc::Sender<PathBuf>) {
    let mut found = HashSet::new();
    let mut visited = 0_usize;

    'roots: for root in search_roots() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let mut stack = vec![(root, 0_u32)];
        while let Some((dir, depth)) = stack.pop() {
            if cancel.load(Ordering::Relaxed) {
                break 'roots;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                visited += 1;
                if visited >= MAX_VISITED || found.len() >= MAX_RESULTS {
                    break 'roots;
                }
                if visited % 512 == 0 && cancel.load(Ordering::Relaxed) {
                    break 'roots;
                }

                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                if file_type.is_symlink() {
                    continue;
                }
                let path = entry.path();
                if file_type.is_dir() {
                    let name = entry.file_name();
                    if depth < MAX_DEPTH && !skip_directory(&name) {
                        stack.push((path, depth + 1));
                    }
                } else if file_type.is_file()
                    && matches_name(&path, query)
                    && found.insert(path.clone())
                    && sender.send(path).is_err()
                {
                    break 'roots;
                }
            }
        }
    }
}

/// Comprueba si un fichero coincide con la consulta y es un medio reconocido.
#[must_use]
pub fn matches_name(path: &Path, query: &str) -> bool {
    if query.trim().is_empty() {
        return false;
    }
    let Some(name) = path.file_name().and_then(std::ffi::OsStr::to_str) else {
        return false;
    };
    name.to_lowercase().contains(&query.to_lowercase())
        && media_library::classify_path(path).is_some()
}

fn skip_directory(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    if name.starts_with('.') || name.starts_with('$') {
        return true;
    }
    matches!(
        name.to_ascii_lowercase().as_str(),
        "windows"
            | "windows.old"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "appdata"
            | "system volume information"
            | "recovery"
            | "perflogs"
            | "msocache"
            | "config.msi"
            | "boot"
            | "efi"
            | "intel"
            | "amd"
            | "nvidia"
            | "drivers"
            | "temp"
            | "tmp"
            | "cache"
            | "caches"
            | "node_modules"
            | "target"
            | ".git"
    )
}

fn search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(profile) = std::env::var_os(t("USERPROFILE")) {
        let profile = PathBuf::from(profile);
        if profile.is_dir() {
            roots.push(profile);
        }
    }
    for letter in b'A'..=b'Z' {
        let root = PathBuf::from(crate::trf!("{}:\\", letter as char));
        if root.is_dir() {
            roots.push(root);
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_media_names_case_insensitive() {
        assert!(matches_name(Path::new(t("C:/videos/Boda.MP4")), t("boda")));
        assert!(matches_name(Path::new(t("C:/videos/boda.mp4")), t("BODA")));
        assert!(!matches_name(Path::new(t("C:/videos/boda.txt")), t("boda")));
        assert!(!matches_name(Path::new(t("C:/videos/boda.mp4")), t("  ")));
    }

    #[test]
    fn rank_prefers_name_prefix_then_name_then_path() {
        let prefix = rank_match(t("fue"), t("fuego.mp4"), t("C:\\x\\fuego.mp4")).unwrap();
        let contains = rank_match(t("fue"), t("mi-fuego.mp4"), t("C:\\x\\mi-fuego.mp4")).unwrap();
        let path = rank_match(t("fue"), t("otro.mp4"), t("C:\\fue\\otro.mp4")).unwrap();
        assert!(prefix < contains && contains < path);
        assert_eq!(
            rank_match(t("zzz"), t("otro.mp4"), t("C:\\x\\otro.mp4")),
            None
        );
    }

    #[test]
    fn skips_system_directories() {
        assert!(skip_directory(std::ffi::OsStr::new(t("Windows"))));
        assert!(skip_directory(std::ffi::OsStr::new(t("$Recycle.Bin"))));
        assert!(!skip_directory(std::ffi::OsStr::new(t("Vídeos"))));
        assert!(!skip_directory(std::ffi::OsStr::new(t("OneDrive"))));
    }
}
