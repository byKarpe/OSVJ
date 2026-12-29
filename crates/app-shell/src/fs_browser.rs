//! Navegador de carpetas del equipo.
//!
//! Lista las raíces del sistema (perfil y unidades) y el contenido de una
//! carpeta a la vez. El escaneo corre en un hilo propio con una pausa corta
//! (debounce) para no lanzar trabajo en cada pulsación de la interfaz, y las
//! miniaturas se generan en un único hilo que nunca toca `egui`: el hilo de UI
//! drena los resultados en [`FsBrowser::tick`] y sube las texturas allí.
//!
//! # Reglas
//!
//! - Ninguna operación de disco pesada ocurre en el hilo de UI.
//! - Cambiar de carpeta cancela el escaneo anterior e invalida las miniaturas
//!   en vuelo mediante una época incremental.
//! - La caché de miniaturas conserva como máximo [`MAX_THUMB_TEXTURES`] texturas
//!   con orden LRU; los fallos no se reintentan.

use crate::i18n::t;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, UNIX_EPOCH};

use eframe::egui;
use project_model::MediaSource;

/// Tiempo sin navegar antes de lanzar el escaneo.
const DEBOUNCE: Duration = Duration::from_millis(120);
/// Entradas máximas que devuelve un escaneo.
const MAX_ENTRIES: usize = 500;
/// Texturas de miniatura que conserva la caché LRU.
pub const MAX_THUMB_TEXTURES: usize = 400;
/// Tamaño de las miniaturas del navegador.
const THUMB_SIZE: (u32, u32) = (192, 108);
/// Espera máxima al cerrar para que el trabajador de miniaturas termine.
const THUMB_SHUTDOWN_LIMIT: Duration = Duration::from_secs(2);
/// Repintado mientras hay trabajo en segundo plano (debounce incluido).
const BUSY_REPAINT: Duration = Duration::from_millis(50);

// ---------------------------------------------------------------------------
// Raíces del sistema
// ---------------------------------------------------------------------------

/// Tipo de raíz del navegador, para dibujar iconos y etiquetas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootKind {
    /// Carpeta del usuario.
    Home,
    /// Escritorio.
    Desktop,
    /// Documentos.
    Documents,
    /// Descargas.
    Downloads,
    /// Imágenes.
    Pictures,
    /// Vídeos.
    Videos,
    /// Música.
    Music,
    /// Unidad de disco.
    Drive,
}

/// Punto de entrada del navegador (perfil o unidad).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    /// Etiqueta visible.
    pub label: String,
    /// Ruta de la carpeta o unidad.
    pub path: PathBuf,
    /// Tipo de raíz.
    pub kind: RootKind,
}

/// Raíces del sistema: carpeta del usuario y unidades existentes.
#[must_use]
pub fn system_roots() -> Vec<Root> {
    let mut roots = Vec::new();
    if let Some(profile) = std::env::var_os(t("USERPROFILE")).map(PathBuf::from) {
        for (kind, label, folder) in [
            (RootKind::Home, t("Inicio"), t("")),
            (RootKind::Desktop, t("Escritorio"), t("Desktop")),
            (RootKind::Documents, t("Documentos"), t("Documents")),
            (RootKind::Downloads, t("Descargas"), t("Downloads")),
            (RootKind::Pictures, t("Imágenes"), t("Pictures")),
            (RootKind::Videos, t("Vídeos"), t("Videos")),
            (RootKind::Music, t("Música"), t("Music")),
        ] {
            let path = if folder.is_empty() {
                profile.clone()
            } else {
                profile.join(folder)
            };
            if path.is_dir() {
                roots.push(Root {
                    label: label.to_owned(),
                    path,
                    kind,
                });
            }
        }
    }
    for letter in b'A'..=b'Z' {
        let path = PathBuf::from(crate::trf!("{}:\\", letter as char));
        if path.is_dir() {
            roots.push(Root {
                label: crate::trf!("{}:", letter as char),
                path,
                kind: RootKind::Drive,
            });
        }
    }
    roots
}

// ---------------------------------------------------------------------------
// Entradas
// ---------------------------------------------------------------------------

/// Elemento de una carpeta: subcarpeta o medio reconocido.
#[derive(Debug, Clone, PartialEq)]
pub struct FsEntry {
    /// Ruta completa.
    pub path: PathBuf,
    /// Nombre visible (solo el fichero o carpeta).
    pub name: String,
    /// Indica si es una carpeta.
    pub is_dir: bool,
    /// Origen de medio reconocido; `None` en carpetas.
    pub source: Option<MediaSource>,
    /// Tamaño en bytes (0 en carpetas).
    pub size: u64,
}

/// Ordena carpetas primero y después por nombre sin distinguir mayúsculas.
#[allow(clippy::ptr_arg)] // La interfaz del plan fija `&mut Vec<FsEntry>`.
pub fn sort_entries(entries: &mut Vec<FsEntry>) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

// ---------------------------------------------------------------------------
// Navegador
// ---------------------------------------------------------------------------

/// Estado del navegador de carpetas.
pub struct FsBrowser {
    current: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    entries: Vec<FsEntry>,
    roots: Vec<Root>,
    roots_rx: Receiver<RootsMsg>,
    roots_loading: bool,
    startup: bool,
    pending: Option<(PathBuf, Instant)>,
    scan: Option<Receiver<ScanMsg>>,
    scan_cancel: Arc<AtomicBool>,
    epoch: u64,
    loading: bool,
    error: Option<String>,
    truncated: bool,
    selected: Option<PathBuf>,
    /// Filtro por nombre que escribe el usuario (se edita desde la interfaz).
    pub filter: String,
    thumbs: ThumbCache,
}

impl FsBrowser {
    /// Crea el navegador en `initial` (o en Inicio si no existe).
    ///
    /// No toca el disco en el hilo de UI: las raíces del sistema se enumeran en
    /// un hilo aparte y llegan por canal, y el primer escaneo arranca en el
    /// siguiente [`Self::tick`] tras la pausa de debounce. Si `initial` no es
    /// una carpeta, el hilo de raíces resuelve el retroceso a Inicio sin
    /// bloquear el arranque.
    #[must_use]
    pub fn new(initial: Option<PathBuf>) -> Self {
        let start = initial
            .or_else(|| std::env::var_os(t("USERPROFILE")).map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from(t("C:\\")));
        let (roots_rx, roots_loading) = spawn_roots(start.clone());
        Self {
            current: start.clone(),
            back: Vec::new(),
            forward: Vec::new(),
            entries: Vec::new(),
            roots: Vec::new(),
            roots_rx,
            roots_loading,
            startup: true,
            pending: Some((start, Instant::now())),
            scan: None,
            scan_cancel: Arc::new(AtomicBool::new(false)),
            epoch: 0,
            loading: true,
            error: None,
            truncated: false,
            selected: None,
            filter: String::new(),
            thumbs: ThumbCache::new(),
        }
    }

    /// Navega a `path` si es una carpeta; guarda la actual en el historial.
    pub fn navigate(&mut self, path: PathBuf) {
        if !path.is_dir() {
            self.error = Some(crate::trf!("no es una carpeta: {}", path.display()));
            return;
        }
        self.startup = false;
        if !self.current.as_os_str().is_empty() && self.current != path {
            self.back.push(self.current.clone());
            self.forward.clear();
        }
        self.enter(path);
    }

    /// Sube a la carpeta padre.
    pub fn go_up(&mut self) {
        let Some(parent) = self.current.parent().map(Path::to_path_buf) else {
            return;
        };
        if parent != self.current && parent.is_dir() {
            self.navigate(parent);
        }
    }

    /// Vuelve a la carpeta anterior del historial.
    pub fn go_back(&mut self) {
        let Some(previous) = self.back.pop() else {
            return;
        };
        self.startup = false;
        if !self.current.as_os_str().is_empty() && self.current != previous {
            self.forward.push(self.current.clone());
        }
        self.enter(previous);
    }

    /// Avanza a la carpeta siguiente del historial.
    pub fn go_forward(&mut self) {
        let Some(next) = self.forward.pop() else {
            return;
        };
        self.startup = false;
        if self.current != next {
            self.back.push(self.current.clone());
        }
        self.enter(next);
    }

    /// Abre una carpeta ya validada, sin tocar el historial.
    fn enter(&mut self, path: PathBuf) {
        self.cancel();
        self.current = path.clone();
        self.entries.clear();
        self.selected = None;
        self.error = None;
        self.truncated = false;
        self.loading = true;
        self.pending = Some((path, Instant::now()));
    }

    /// Avanza el navegador: drena raíces, escaneos y miniaturas y lanza el
    /// escaneo pendiente cuando vence el debounce. Se llama desde el hilo de UI.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.poll_roots();
        self.poll_scan();
        self.thumbs.poll(ctx);
        let due = self
            .pending
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() >= DEBOUNCE);
        if due && let Some((path, _)) = self.pending.take() {
            self.start_scan(path);
        }
        if self.is_loading() || self.roots_loading || self.thumbs.in_flight() {
            // Sin input, el debounce y los resultados de fondo no avanzarían.
            ctx.request_repaint_after(BUSY_REPAINT);
        }
    }

    /// Cancela el escaneo en curso, el pendiente y la cola de miniaturas.
    ///
    /// Es seguro en cualquier estado (sin hilo lanzado, con trabajo pendiente o
    /// ya terminado) y lo llaman los cambios de carpeta y [`Drop`].
    pub fn cancel(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.scan_cancel.store(true, Ordering::Relaxed);
        self.scan_cancel = Arc::new(AtomicBool::new(false));
        self.scan = None;
        self.pending = None;
        self.loading = false;
        self.thumbs.cancel();
    }

    /// Entradas del escaneo actual, ya ordenadas.
    #[must_use]
    pub fn entries(&self) -> &[FsEntry] {
        &self.entries
    }

    /// Entradas filtradas por [`Self::filter`], en copia ordenada.
    #[must_use]
    pub fn visible_entries(&self) -> Vec<FsEntry> {
        let needle = self.filter.trim().to_lowercase();
        let mut out: Vec<FsEntry> = self
            .entries
            .iter()
            .filter(|entry| needle.is_empty() || entry.name.to_lowercase().contains(&needle))
            .cloned()
            .collect();
        sort_entries(&mut out);
        out
    }

    /// Entradas que coinciden con `query`, en copia ordenada por ranking
    /// ([`crate::search::rank_match`]); a igual ranking, carpetas primero.
    #[must_use]
    pub fn matching(&self, query: &str) -> Vec<FsEntry> {
        let mut ranked: Vec<(u32, FsEntry)> = self
            .entries
            .iter()
            .filter_map(|entry| {
                let rank =
                    crate::search::rank_match(query, &entry.name, &entry.path.to_string_lossy())?;
                Some((rank, entry.clone()))
            })
            .collect();
        ranked.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| (!a.1.is_dir).cmp(&(!b.1.is_dir)))
                .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
        });
        ranked.into_iter().map(|(_, entry)| entry).collect()
    }

    /// Raíces del sistema disponibles.
    #[must_use]
    pub fn roots(&self) -> &[Root] {
        &self.roots
    }

    /// Carpeta actual.
    #[must_use]
    pub fn current(&self) -> &Path {
        &self.current
    }

    /// Indica si hay un escaneo en curso o esperando el debounce.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.loading || self.pending.is_some()
    }

    /// Último error de escaneo o de navegación.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Indica si el escaneo cortó la lista por superar [`MAX_ENTRIES`].
    #[must_use]
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// Migas de pan de `path`: nombre visible y ruta acumulada.
    #[must_use]
    pub fn crumb_for(&self, path: &Path) -> Vec<(String, PathBuf)> {
        let mut crumbs: Vec<(String, PathBuf)> = Vec::new();
        let mut accumulated = PathBuf::new();
        for component in path.components() {
            match component {
                Component::Prefix(prefix) => {
                    accumulated.push(PathBuf::from(prefix.as_os_str()));
                    crumbs.push((
                        prefix.as_os_str().to_string_lossy().into_owned(),
                        accumulated.clone(),
                    ));
                }
                Component::RootDir => {
                    accumulated.push(PathBuf::from(std::path::MAIN_SEPARATOR_STR));
                    if let Some(first) = crumbs.first_mut() {
                        first.1.clone_from(&accumulated);
                    } else {
                        crumbs.push((
                            std::path::MAIN_SEPARATOR_STR.to_owned(),
                            accumulated.clone(),
                        ));
                    }
                }
                Component::Normal(name) => {
                    accumulated.push(name);
                    crumbs.push((name.to_string_lossy().into_owned(), accumulated.clone()));
                }
                Component::CurDir | Component::ParentDir => {}
            }
        }
        crumbs
    }

    /// Fija la entrada seleccionada (o limpia la selección).
    pub fn select(&mut self, path: Option<PathBuf>) {
        self.selected = path;
    }

    /// Entrada seleccionada, si sigue existiendo en la carpeta actual.
    #[must_use]
    pub fn selected(&self) -> Option<&Path> {
        self.selected.as_deref()
    }

    /// Textura de miniatura de `path`, o `None` mientras no esté lista.
    ///
    /// `is_video` lo decide el llamador a partir de [`FsEntry::source`]
    /// (`MediaSource::Video`), nunca de la extensión. Cada clave se encola una
    /// sola vez; los fallos no se reintentan hasta cambiar de carpeta.
    pub fn thumb(
        &mut self,
        _ctx: &egui::Context,
        path: &Path,
        is_video: bool,
    ) -> Option<egui::TextureId> {
        // Primero el acierto de caché: no se toca el disco si ya hay textura.
        if let Some(id) = self.thumbs.texture(path) {
            return Some(id);
        }
        if self.thumbs.failed.contains(path) || self.thumbs.requested.contains(path) {
            return None;
        }
        // Solo la primera petición de una ruta paga el `metadata()` de la clave.
        let key = ThumbKey::for_path(path);
        if self.thumbs.enqueue(&key, is_video) {
            self.thumbs.requested.insert(key.path);
        }
        None
    }

    fn start_scan(&mut self, path: PathBuf) {
        self.scan = None;
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = Arc::clone(&cancel);
        let epoch = self.epoch;
        let (sender, receiver) = mpsc::channel();
        self.scan = Some(receiver);
        self.loading = true;
        let spawned = std::thread::Builder::new()
            .name(t("osvj-fs-scan").to_owned())
            .spawn(move || {
                let scan = scan_dir(&path, &cancel);
                let _ = sender.send(ScanMsg {
                    epoch,
                    entries: scan.entries,
                    truncated: scan.truncated,
                    error: scan.error,
                });
            });
        if let Err(err) = spawned {
            self.error = Some(crate::trf!("no se pudo crear el hilo de escaneo: {err}"));
            self.loading = false;
            self.scan = None;
        }
    }

    fn poll_roots(&mut self) {
        let mut latest = None;
        let mut disconnected = false;
        loop {
            match self.roots_rx.try_recv() {
                Ok(msg) => latest = Some(msg),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            self.roots_loading = false;
        }
        let Some(msg) = latest else {
            return;
        };
        self.roots = msg.roots;
        self.roots_loading = false;
        if self.startup {
            self.startup = false;
            // El hilo de raíces comprobó que la carpeta de arranque no existe.
            if let Some(fallback) = msg.fallback {
                self.back.clear();
                self.forward.clear();
                self.enter(fallback);
            }
        }
    }

    fn poll_scan(&mut self) {
        let Some(receiver) = self.scan.take() else {
            return;
        };
        let mut keep = true;
        loop {
            match receiver.try_recv() {
                Ok(msg) => {
                    if msg.epoch == self.epoch {
                        self.entries = msg.entries;
                        self.truncated = msg.truncated;
                        self.error = msg.error;
                        self.loading = false;
                        keep = false;
                        break;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.loading = false;
                    keep = false;
                    break;
                }
            }
        }
        if keep {
            self.scan = Some(receiver);
        }
    }

    /// Navegador vacío para pruebas: no lanza hilos ni escanea.
    #[cfg(test)]
    pub fn for_test(entries: Vec<FsEntry>) -> Self {
        let (sender, roots_rx) = mpsc::channel();
        drop(sender);
        Self {
            current: PathBuf::new(),
            back: Vec::new(),
            forward: Vec::new(),
            entries,
            roots: Vec::new(),
            roots_rx,
            roots_loading: false,
            startup: false,
            pending: None,
            scan: None,
            scan_cancel: Arc::new(AtomicBool::new(false)),
            epoch: 0,
            loading: false,
            error: None,
            truncated: false,
            selected: None,
            filter: String::new(),
            thumbs: ThumbCache::for_test(),
        }
    }
}

impl Drop for FsBrowser {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Entrada de prueba con nombre y tipo; el medio se clasifica por extensión.
#[cfg(test)]
pub fn entry(name: &str, is_dir: bool) -> FsEntry {
    let path = PathBuf::from(name);
    FsEntry {
        name: name.to_owned(),
        is_dir,
        source: if is_dir {
            None
        } else {
            media_library::classify_path(&path)
        },
        path,
        size: 0,
    }
}

// ---------------------------------------------------------------------------
// Raíces en segundo plano
// ---------------------------------------------------------------------------

struct RootsMsg {
    roots: Vec<Root>,
    /// Carpeta a la que caer si la ruta de arranque no existía.
    fallback: Option<PathBuf>,
}

/// Enumera las raíces en un hilo: `is_dir()` sobre unidades desconectadas o
/// ópticas vacías puede tardar segundos y no debe correr en el hilo de UI.
fn spawn_roots(start: PathBuf) -> (Receiver<RootsMsg>, bool) {
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name(t("osvj-fs-roots").to_owned())
        .spawn(move || {
            let roots = system_roots();
            let fallback = if start.is_dir() {
                None
            } else {
                roots.first().map(|root| root.path.clone())
            };
            let _ = sender.send(RootsMsg { roots, fallback });
        });
    match spawned {
        Ok(_) => (receiver, true),
        Err(err) => {
            log::warn!("no se pudo crear el hilo de raíces: {err}");
            (receiver, false)
        }
    }
}

// ---------------------------------------------------------------------------
// Escaneo en segundo plano
// ---------------------------------------------------------------------------

struct ScanResult {
    entries: Vec<FsEntry>,
    truncated: bool,
    error: Option<String>,
}

struct ScanMsg {
    epoch: u64,
    entries: Vec<FsEntry>,
    truncated: bool,
    error: Option<String>,
}

fn scan_dir(dir: &Path, cancel: &AtomicBool) -> ScanResult {
    let read = match std::fs::read_dir(dir) {
        Ok(read) => read,
        Err(err) => {
            return ScanResult {
                entries: Vec::new(),
                truncated: false,
                error: Some(crate::trf!("no se pudo abrir {}: {err}", dir.display())),
            };
        }
    };
    let mut entries = Vec::new();
    let mut truncated = false;
    for item in read {
        if cancel.load(Ordering::Relaxed) {
            return ScanResult {
                entries: Vec::new(),
                truncated: false,
                error: None,
            };
        }
        let Ok(item) = item else {
            continue;
        };
        let Ok(file_type) = item.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let name = item.file_name();
        let metadata = item.metadata().ok();
        if let Some(metadata) = &metadata
            && is_hidden(&name, metadata)
        {
            continue;
        }
        let path = item.path();
        if file_type.is_dir() {
            entries.push(FsEntry {
                name: name.to_string_lossy().into_owned(),
                path,
                is_dir: true,
                source: None,
                size: 0,
            });
        } else if file_type.is_file() {
            let Some(source) = media_library::classify_path(&path) else {
                continue;
            };
            let size = metadata.as_ref().map_or(0, std::fs::Metadata::len);
            entries.push(FsEntry {
                name: name.to_string_lossy().into_owned(),
                path,
                is_dir: false,
                source: Some(source),
                size,
            });
        } else {
            continue;
        }
        if entries.len() > MAX_ENTRIES {
            truncated = true;
            break;
        }
    }
    sort_entries(&mut entries);
    entries.truncate(MAX_ENTRIES);
    ScanResult {
        entries,
        truncated,
        error: None,
    }
}

fn is_hidden(name: &std::ffi::OsStr, metadata: &std::fs::Metadata) -> bool {
    if name.to_string_lossy().starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_HIDDEN (0x2) | FILE_ATTRIBUTE_SYSTEM (0x4)
        const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
        if metadata.file_attributes() & HIDDEN_OR_SYSTEM != 0 {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = metadata;
    false
}

// ---------------------------------------------------------------------------
// Caché de miniaturas
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ThumbKey {
    path: PathBuf,
    size: (u32, u32),
    mtime: u64,
}

impl ThumbKey {
    fn for_path(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            size: THUMB_SIZE,
            mtime: modified_secs(path),
        }
    }
}

fn modified_secs(path: &Path) -> u64 {
    std::fs::metadata(path)
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_secs())
}

struct ThumbJob {
    key: ThumbKey,
    epoch: u64,
    is_video: bool,
}

struct ThumbMsg {
    key: ThumbKey,
    epoch: u64,
    result: Result<(u32, u32, Vec<u8>), String>,
}

struct ThumbCache {
    /// Textura ya subida, indexada por ruta para no repetir `metadata()`.
    textures: HashMap<PathBuf, egui::TextureHandle>,
    lru: VecDeque<PathBuf>,
    requested: HashSet<PathBuf>,
    failed: HashSet<PathBuf>,
    worker: Option<ThumbWorker>,
    results: Receiver<ThumbMsg>,
    epoch: u64,
}

impl ThumbCache {
    fn new() -> Self {
        let (worker, results) = ThumbWorker::spawn();
        Self {
            textures: HashMap::new(),
            lru: VecDeque::new(),
            requested: HashSet::new(),
            failed: HashSet::new(),
            worker,
            results,
            epoch: 0,
        }
    }

    #[cfg(test)]
    fn for_test() -> Self {
        let (sender, results) = mpsc::channel();
        drop(sender);
        Self {
            textures: HashMap::new(),
            lru: VecDeque::new(),
            requested: HashSet::new(),
            failed: HashSet::new(),
            worker: None,
            results,
            epoch: 0,
        }
    }

    fn texture(&mut self, path: &Path) -> Option<egui::TextureId> {
        let id = self.textures.get(path).map(egui::TextureHandle::id)?;
        self.lru.retain(|existing| existing.as_path() != path);
        self.lru.push_back(path.to_path_buf());
        Some(id)
    }

    /// Encola un trabajo; devuelve `false` si no hay hilo trabajador.
    fn enqueue(&mut self, key: &ThumbKey, is_video: bool) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        worker.push(ThumbJob {
            key: key.clone(),
            epoch: self.epoch,
            is_video,
        });
        true
    }

    /// Indica si hay miniaturas pedidas o en curso.
    fn in_flight(&self) -> bool {
        !self.requested.is_empty()
    }

    /// Drena los resultados listos y sube sus texturas (hilo de UI).
    fn poll(&mut self, ctx: &egui::Context) {
        loop {
            match self.results.try_recv() {
                Ok(msg) => {
                    if msg.epoch != self.epoch {
                        continue;
                    }
                    self.requested.remove(&msg.key.path);
                    match msg.result {
                        Ok((width, height, data)) => {
                            let texture = upload(ctx, &msg.key, width, height, &data);
                            self.insert(&msg.key, texture);
                        }
                        Err(err) => {
                            log::debug!("miniatura fallida para {}: {err}", msg.key.path.display());
                            self.failed.insert(msg.key.path.clone());
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    // Sin trabajador, las peticiones pendientes no terminarán.
                    self.requested.clear();
                    break;
                }
            }
        }
    }

    fn insert(&mut self, key: &ThumbKey, texture: egui::TextureHandle) {
        let path = key.path.clone();
        self.lru.retain(|existing| existing != &path);
        self.lru.push_back(path.clone());
        self.textures.insert(path, texture);
        while self.lru.len() > MAX_THUMB_TEXTURES {
            if let Some(oldest) = self.lru.pop_front() {
                self.textures.remove(&oldest);
            }
        }
    }

    /// Invalida todo, vacía la cola y cancela el trabajo en vuelo.
    fn cancel(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.textures.clear();
        self.lru.clear();
        self.requested.clear();
        self.failed.clear();
        if let Some(worker) = &self.worker {
            worker.clear();
            worker.interrupt();
        }
        while self.results.try_recv().is_ok() {}
    }
}

fn upload(
    ctx: &egui::Context,
    key: &ThumbKey,
    width: u32,
    height: u32,
    data: &[u8],
) -> egui::TextureHandle {
    let image = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], data);
    let name = crate::trf!("osvj-thumb-{}-{}", key.path.display(), key.mtime);
    ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
}

struct ThumbShared {
    jobs: Mutex<VecDeque<ThumbJob>>,
    current: Mutex<Option<Arc<AtomicBool>>>,
    wake: Condvar,
    shutdown: AtomicBool,
}

struct ThumbWorker {
    shared: Arc<ThumbShared>,
    handle: Option<JoinHandle<()>>,
}

impl ThumbWorker {
    /// Arranca el hilo que procesa un trabajo de miniatura a la vez.
    fn spawn() -> (Option<Self>, Receiver<ThumbMsg>) {
        let (sender, results) = mpsc::channel();
        let shared = Arc::new(ThumbShared {
            jobs: Mutex::new(VecDeque::new()),
            current: Mutex::new(None),
            wake: Condvar::new(),
            shutdown: AtomicBool::new(false),
        });
        let thread_shared = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name(t("osvj-thumbs").to_owned())
            .spawn(move || worker_loop(&thread_shared, &sender));
        match spawned {
            Ok(handle) => (
                Some(Self {
                    shared,
                    handle: Some(handle),
                }),
                results,
            ),
            Err(err) => {
                log::warn!("no se pudo crear el hilo de miniaturas: {err}");
                (None, results)
            }
        }
    }

    fn push(&self, job: ThumbJob) {
        if let Ok(mut jobs) = self.shared.jobs.lock() {
            jobs.push_back(job);
            self.shared.wake.notify_one();
        }
    }

    fn clear(&self) {
        if let Ok(mut jobs) = self.shared.jobs.lock() {
            jobs.clear();
        }
    }

    /// Activa el flag del trabajo en curso (ffmpeg lo ve en ≤50 ms).
    fn interrupt(&self) {
        if let Ok(slot) = self.shared.current.lock()
            && let Some(flag) = slot.as_ref()
        {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn stop(&self) {
        self.clear();
        self.interrupt();
        self.shared.shutdown.store(true, Ordering::Relaxed);
        self.shared.wake.notify_all();
    }
}

impl Drop for ThumbWorker {
    fn drop(&mut self) {
        self.stop();
        let Some(handle) = self.handle.take() else {
            return;
        };
        // Espera acotada: no congelamos el cierre si un decode no cancelable
        // se alarga. Si no termina a tiempo, se suelta el hilo (detach).
        let deadline = Instant::now() + THUMB_SHUTDOWN_LIMIT;
        while !handle.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if handle.is_finished() {
            let _ = handle.join();
        }
    }
}

fn worker_loop(shared: &ThumbShared, sender: &mpsc::Sender<ThumbMsg>) {
    loop {
        let (job, cancel) = {
            let mut jobs = shared.jobs.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if shared.shutdown.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(job) = jobs.pop_front() {
                    // El flag se registra antes de soltar la cola: si `cancel`
                    // vacía la cola después, su `interrupt` ya lo encuentra.
                    let cancel = Arc::new(AtomicBool::new(false));
                    if let Ok(mut slot) = shared.current.lock() {
                        *slot = Some(Arc::clone(&cancel));
                    }
                    break (job, cancel);
                }
                jobs = shared
                    .wake
                    .wait(jobs)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let result = render_thumbnail(&job, &cancel);
        if let Ok(mut slot) = shared.current.lock() {
            *slot = None;
        }
        let msg = ThumbMsg {
            key: job.key,
            epoch: job.epoch,
            result,
        };
        if sender.send(msg).is_err() {
            return;
        }
    }
}

fn render_thumbnail(job: &ThumbJob, cancel: &AtomicBool) -> Result<(u32, u32, Vec<u8>), String> {
    if job.is_video {
        let ffmpeg = video_io::ffmpeg_path()
            .ok_or_else(|| crate::trf!("ffmpeg no encontrado para la miniatura de vídeo"))?;
        return video_io::thumbnail_with(
            &ffmpeg,
            &job.key.path,
            THUMB_SIZE.0,
            THUMB_SIZE.1,
            cancel,
        );
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(t("miniatura cancelada").to_owned());
    }
    let source = media_library::classify_path(&job.key.path)
        .ok_or_else(|| crate::trf!("no es un medio reconocido: {}", job.key.path.display()))?;
    let frame = media_library::thumbnail(&source, THUMB_SIZE).map_err(|err| err.to_string())?;
    Ok((frame.width, frame.height, frame.data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_folders_first_then_name() {
        let mut entries = vec![
            entry(t("b.mp4"), false),
            entry(t("A"), true),
            entry(t("a.mp4"), false),
            entry(t("B"), true),
        ];
        sort_entries(&mut entries);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, [t("A"), t("B"), t("a.mp4"), t("b.mp4")]);
    }

    #[test]
    fn filters_case_insensitive() {
        let mut browser = FsBrowser::for_test(vec![
            entry(t("Boda.MP4"), false),
            entry(t("otro.mp4"), false),
        ]);
        browser.filter = t("boda").to_owned();
        assert_eq!(browser.visible_entries().len(), 1);
    }

    #[test]
    fn matching_filters_and_puts_folders_first() {
        let browser = FsBrowser::for_test(vec![
            entry(t("fuego.mp4"), false),
            entry(t("Fuego"), true),
            entry(t("agua.mp4"), false),
        ]);
        let hits = browser.matching(t("fue"));
        assert_eq!(hits.len(), 2);
        assert!(hits[0].is_dir);
    }

    #[test]
    fn crumbs_start_at_root() {
        let browser = FsBrowser::for_test(Vec::new());
        let crumb = browser.crumb_for(Path::new(t("C:\\VJ\\Loops")));
        assert_eq!(crumb.first().map(|c| c.0.as_str()), Some("C:"));
        assert_eq!(crumb.last().map(|c| c.0.as_str()), Some("Loops"));
    }

    #[test]
    fn cancel_without_thread_or_work_is_safe() {
        let mut browser = FsBrowser::for_test(Vec::new());
        browser.cancel();
        browser.cancel();
        assert!(!browser.is_loading());
    }

    #[test]
    fn for_test_never_starts_background_work() {
        let browser = FsBrowser::for_test(vec![entry(t("A"), true)]);
        assert!(!browser.is_loading());
        assert!(browser.entries().len() == 1);
        drop(browser);
    }
}
