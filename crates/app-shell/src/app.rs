//! Ciclo de vida de la aplicación: estado, atajos, render y persistencia.
//!
//! La UI vive en [`crate::ui`]; este módulo contiene la política: qué se
//! renderiza y cuándo, cómo se disparan clips y cómo se guarda el proyecto.

use crate::engine::{self, Runtime};
use crate::fs_browser::FsBrowser;
use crate::gpu::GpuCompositor;
use crate::i18n::{Language, t};
use crate::media_cache::MediaBank;
use crate::theme;
use crate::ui;
use crate::workspace::{Block, FreeLayout, Workspace};
use eframe::egui::{self, Rect, TextureHandle, TextureOptions};
use project_model::{Clip, Composition, MediaSource};
use render_graph::Frame;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use transport::Transport;

/// Nombre comercial del producto.
pub const APP_NAME: &str = "OpenSource VJ";
/// Nombre corto del producto (marca y ejecutable).
pub const APP_SHORT: &str = "OSVJ";
/// Versión visible.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Pestaña central.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Previsualización de la composición.
    Composition,
    /// Preview del clip seleccionado y salida en vivo.
    Preview,
    /// Editor de salidas y cortes (slices).
    Output,
}

/// Panel al que apunta la previsualización del clip seleccionado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PreviewTarget {
    /// Celda y capa seleccionadas en la rejilla.
    #[default]
    Cell,
    /// Medio o generador seleccionado en el navegador.
    Browser,
}

/// Carga útil de un arrastre (`egui` DnD): un medio del navegador o un clip
/// ya colocado en la rejilla.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DndPayload {
    /// Medio arrastrado desde el navegador, la biblioteca o los generadores.
    Browser(MediaSource),
    /// Clip arrastrado desde su celda en la rejilla.
    GridClip {
        /// Capa de la celda de origen.
        layer: usize,
        /// Columna de la celda de origen.
        column: usize,
    },
}

impl DndPayload {
    /// Nombre visible del elemento arrastrado, para pintarlo junto al puntero.
    #[must_use]
    pub(crate) fn display_name(&self, comp: &Composition) -> String {
        match self {
            Self::Browser(source) => source.display_name(),
            Self::GridClip { layer, column } => comp
                .clip(*layer, *column)
                .map_or_else(|| "Clip".to_owned(), |clip| clip.name.clone()),
        }
    }
}

/// Aplica un arrastre sobre una celda de `comp` (puro: sin runtime ni disparo).
///
/// Devuelve `false` si el destino no existe, si origen y destino coinciden o
/// si el intercambio sale fuera de rango.
pub(crate) fn apply_drop(
    comp: &mut Composition,
    payload: &DndPayload,
    target: (usize, usize),
) -> bool {
    let Some(layer) = comp.layers.get(target.0) else {
        return false;
    };
    if layer.clips.get(target.1).is_none() {
        return false;
    }
    match payload {
        DndPayload::Browser(source) => {
            comp.add_media(source.clone());
            comp.set_clip(target.0, target.1, Some(Clip::new(source.clone())));
            true
        }
        DndPayload::GridClip { layer, column } => {
            if (*layer, *column) == target {
                return false;
            }
            comp.swap_clips((*layer, *column), target)
        }
    }
}

/// Modo de arrastre de un corte en el editor de salidas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragMode {
    /// Mover el corte completo.
    Move,
    /// Redimensionar desde la esquina inferior derecha.
    Resize,
}

/// Arrastre activo en el editor de salidas.
#[derive(Debug, Clone, Copy)]
pub struct DragState {
    /// Índice de salida.
    pub output: usize,
    /// Índice de corte.
    pub slice: usize,
    /// Operación en curso.
    pub mode: DragMode,
}

/// Parámetro que puede aprenderse desde un controlador MIDI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum MidiTarget {
    /// Crossfader A/B.
    Crossfader,
    /// Opacidad maestra.
    Master,
    /// Opacidad de la capa 1.
    Layer1,
    /// Opacidad de la capa 2.
    Layer2,
    /// Opacidad de la capa 3.
    Layer3,
    /// Opacidad de la capa 4.
    Layer4,
}

impl MidiTarget {
    /// Etiqueta para la interfaz.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Crossfader => t("Crossfader"),
            Self::Master => t("Maestro"),
            Self::Layer1 => t("Opacidad capa 1"),
            Self::Layer2 => t("Opacidad capa 2"),
            Self::Layer3 => t("Opacidad capa 3"),
            Self::Layer4 => t("Opacidad capa 4"),
        }
    }

    /// Todas las variantes, en orden de presentación.
    pub(crate) const fn all() -> [Self; 6] {
        [
            Self::Crossfader,
            Self::Master,
            Self::Layer1,
            Self::Layer2,
            Self::Layer3,
            Self::Layer4,
        ]
    }

    fn layer(self) -> Option<usize> {
        match self {
            Self::Layer1 => Some(0),
            Self::Layer2 => Some(1),
            Self::Layer3 => Some(2),
            Self::Layer4 => Some(3),
            _ => None,
        }
    }
}

/// Asociación persistente entre un controlador MIDI y un parámetro.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct MidiBinding {
    /// Número de controlador (CC).
    pub controller: u8,
    /// Parámetro asociado.
    pub target: MidiTarget,
}

/// Estado del omnibox (caja de búsqueda y salto rápido).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct OmniboxState {
    /// Si el popup del omnibox está abierto.
    pub open: bool,
    /// Si el próximo fotograma debe pedir el foco para la caja.
    pub focus_requested: bool,
    /// Fila resaltada dentro del popup.
    pub highlight: usize,
}

/// Qué debe hacer `Escape`, por orden de prioridad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EscapeAction {
    /// Cerrar solo el omnibox.
    CloseOmnibox,
    /// Limpiar la consulta de búsqueda.
    ClearSearch,
    /// Cerrar las ventanas de ayuda y ajustes.
    CloseWindows,
    /// Detener todas las capas (comportamiento histórico).
    StopAll,
}

/// Decide la acción de `Escape`: primero el omnibox, luego una consulta no
/// vacía, después las ventanas abiertas y por último detenerlo todo.
#[must_use]
pub(crate) fn escape_action(
    omnibox_open: bool,
    query_empty: bool,
    windows_open: bool,
) -> EscapeAction {
    if omnibox_open {
        EscapeAction::CloseOmnibox
    } else if !query_empty {
        EscapeAction::ClearSearch
    } else if windows_open {
        EscapeAction::CloseWindows
    } else {
        EscapeAction::StopAll
    }
}

/// Indica si `key` con el modificador de comando abre el omnibox
/// (`Ctrl+K` / `Ctrl+F`, o `Cmd` en macOS).
#[must_use]
pub(crate) fn is_omnibox_shortcut(command: bool, key: egui::Key) -> bool {
    command && matches!(key, egui::Key::K | egui::Key::F)
}

/// Consume el atajo del omnibox si llegó este fotograma.
///
/// Consumir (y no solo mirar `key_pressed`) es imprescindible: corre antes
/// del dibujo, y si el evento quedara en la cola, el `TextEdit` enfocado
/// lo procesaría después —`Ctrl+K` borra el párrafo tras el cursor y, con
/// una selección activa, borraría la consulta entera al repetir el atajo—.
pub(crate) fn take_omnibox_shortcut(ctx: &egui::Context) -> bool {
    let command = ctx.input(|i| i.modifiers.command);
    [egui::Key::K, egui::Key::F].iter().any(|&key| {
        is_omnibox_shortcut(command, key)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key))
    })
}

/// Estado completo de la aplicación.
pub struct OsvjApp {
    pub(crate) comp: Composition,
    pub(crate) transport: Transport,
    pub(crate) runtime: Runtime,
    pub(crate) bank: MediaBank,
    pub(crate) project_path: Option<PathBuf>,
    pub(crate) dirty: bool,

    /// Preferencias de interfaz: disposición, paneles y tamaños.
    pub(crate) ui_prefs: crate::workspace::WorkspacePrefs,
    /// Idioma activo de la interfaz.
    pub(crate) language: Language,
    /// Si es falso, los ajustes no se escriben en disco (fixtures y pruebas).
    pub(crate) persist_settings: bool,

    pub(crate) tab: Tab,
    /// Rectángulos de las celdas dibujadas en el fotograma anterior.
    ///
    /// `handle_dropped_files` corre antes del dibujo, así que conserva los
    /// rects del fotograma previo; `ui::draw` los vacía cada fotograma y la
    /// rejilla los rellena con las celdas que dibuja.
    pub(crate) cell_rects: Vec<((usize, usize), Rect)>,
    pub(crate) selected_cell: Option<(usize, usize)>,
    pub(crate) selected_layer: usize,
    pub(crate) selected_media: Option<usize>,
    pub(crate) selected_generator: Option<usize>,
    pub(crate) selected_slice: usize,

    /// Navegador de carpetas del equipo, compartido por todas las disposiciones.
    pub(crate) fs_browser: FsBrowser,
    /// Medio o generador elegido en el navegador (sin importar aún).
    pub(crate) selected_browser: Option<MediaSource>,
    /// Panel al que apunta la previsualización del clip seleccionado.
    pub(crate) preview_target: PreviewTarget,
    /// Textura viva del preview, reutilizada mientras coinciden clave y fotograma.
    pub(crate) preview_tex: Option<(String, u64, TextureHandle)>,
    /// Área útil del espacio Libre en el último fotograma dibujado.
    ///
    /// El menú Bloques vive en la barra superior, donde el área disponible no
    /// es la del espacio Libre; el mosaico usa este rectángulo.
    pub(crate) free_area: Rect,
    /// Si el próximo fotograma de Libre debe forzar el rectángulo guardado
    /// (lo ponen Mosaico y Restablecer; se consume en un solo fotograma).
    pub(crate) free_force_layout: bool,

    pub(crate) frame: Frame,
    pub(crate) frame_tex: Option<TextureHandle>,
    pub(crate) gpu: Option<GpuCompositor>,
    pub(crate) canvases: Vec<Frame>,
    pub(crate) out_tex: Vec<Option<TextureHandle>>,
    pub(crate) thumb_tex: HashMap<String, TextureHandle>,
    pub(crate) thumb_failed: HashSet<String>,
    pub(crate) open_outputs: HashSet<usize>,
    pub(crate) live_open: bool,
    pub(crate) live_monitor: Option<usize>,
    pub(crate) drag: Option<DragState>,

    pub(crate) show_help: bool,
    pub(crate) show_settings: bool,
    pub(crate) show_layer_details: bool,
    pub(crate) fullscreen: bool,
    pub(crate) media_filter: String,
    pub(crate) search: crate::search::MediaSearch,
    /// Estado del omnibox de la barra superior.
    pub(crate) omnibox: OmniboxState,
    pub(crate) resources: crate::resources::Resources,
    pub(crate) gpu_name: Option<String>,

    pub(crate) midi: control_midi::MidiHub,
    pub(crate) midi_ports: Vec<String>,
    pub(crate) midi_port: Option<String>,
    pub(crate) osc: control_osc::OscServer,
    pub(crate) osc_port: u16,
    pub(crate) osc_enabled: bool,
    pub(crate) dmx: dmx::ArtNetSender,
    pub(crate) dmx_target: String,
    pub(crate) dmx_universe: u16,
    pub(crate) dmx_enabled: bool,
    pub(crate) midi_bindings: Vec<MidiBinding>,
    pub(crate) midi_learn: Option<MidiTarget>,
    pub(crate) blackout: bool,
    pub(crate) recorder: recording::Recorder,
    pub(crate) record_dir: String,
    pub(crate) last_recording: Option<PathBuf>,
    pub(crate) converter: crate::convert::Converter,
    pub(crate) auto_dxv: bool,
    pub(crate) pending_dxv: HashSet<PathBuf>,
    /// Veredicto por vídeo: `true` si ya es DXV reproducible.
    pub(crate) dxv_checked: HashMap<PathBuf, bool>,
    /// Vídeos cuya conversión falló y no se reintentan solos.
    pub(crate) dxv_failed: HashSet<PathBuf>,
    pub(crate) next_dxv_sweep: Instant,

    pub(crate) work_size: (u32, u32),
    pub(crate) target_fps: f32,
    pub(crate) fps: f32,
    /// FPS reales de vídeo entregados a la composición.
    pub(crate) video_fps: f32,
    video_prev_delivered: u64,
    video_prev_at: Instant,
    pub(crate) video_dropped: u64,
    fps_counter: u32,
    fps_started: Instant,
    pub(crate) last_render: Instant,
    pub(crate) needs_render: bool,
    pub(crate) status: String,
    pub(crate) status_at: Instant,
    last_autosave: Instant,
}

/// Preferencias que sobreviven al cierre (no forman parte del proyecto).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Settings {
    #[serde(default = "default_work_size")]
    work_size: [u32; 2],
    #[serde(default = "default_target_fps")]
    target_fps: f32,
    #[serde(default)]
    midi_port: Option<String>,
    #[serde(default = "default_osc_port")]
    osc_port: u16,
    #[serde(default)]
    osc_enabled: bool,
    #[serde(default = "default_dmx_target")]
    dmx_target: String,
    #[serde(default)]
    dmx_universe: u16,
    #[serde(default)]
    dmx_enabled: bool,
    #[serde(default)]
    midi_bindings: Vec<MidiBinding>,
    #[serde(default)]
    record_dir: String,
    #[serde(default = "default_auto_dxv")]
    auto_dxv: bool,
    #[serde(default = "default_dxv_height")]
    dxv_height: u32,
    #[serde(default)]
    language: Option<Language>,
    #[serde(flatten)]
    ui: crate::workspace::WorkspacePrefs,
}

fn default_work_size() -> [u32; 2] {
    [960, 540]
}

fn default_target_fps() -> f32 {
    60.0
}

fn default_auto_dxv() -> bool {
    false
}
fn default_dxv_height() -> u32 {
    // 720p es el equilibrio recomendado: la mitad de CPU y disco que 1080p y
    // apenas se nota en un lienzo de 1600×900. Se puede subir en Ajustes.
    720
}

fn default_osc_port() -> u16 {
    7000
}

fn default_dmx_target() -> String {
    t("127.0.0.1").to_owned()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            work_size: [960, 540],
            target_fps: 60.0,
            midi_port: None,
            osc_port: default_osc_port(),
            osc_enabled: false,
            dmx_target: default_dmx_target(),
            dmx_universe: 0,
            dmx_enabled: false,
            midi_bindings: Vec::new(),
            record_dir: String::new(),
            auto_dxv: default_auto_dxv(),
            dxv_height: default_dxv_height(),
            language: None,
            ui: crate::workspace::WorkspacePrefs::default(),
        }
    }
}

impl Settings {
    fn load() -> Self {
        let path = diagnostics::settings_path();
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .map_or_else(Self::default, |mut settings: Self| {
                settings.work_size = [
                    settings.work_size[0].clamp(320, 3840),
                    settings.work_size[1].clamp(180, 2160),
                ];
                settings.target_fps = settings.target_fps.clamp(24.0, 120.0);
                settings.osc_port = settings.osc_port.clamp(1024, 65535);
                settings.dmx_universe = settings.dmx_universe.min(0x7FFF);
                settings
            })
    }

    fn save(&self) {
        let path = diagnostics::settings_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}

impl OsvjApp {
    /// Construye la aplicación, cargando un proyecto si se indicó una ruta.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>, startup: Option<PathBuf>) -> Self {
        theme::apply(&cc.egui_ctx);
        let settings = Settings::load();
        let lang = settings.language.unwrap_or_else(Language::detect);
        crate::i18n::set_language(lang);

        let mut from_file = None;
        if let Some(path) = startup.as_ref()
            && path.is_file()
        {
            match project_format::load(path) {
                Ok(comp) => from_file = Some((comp, Some(path.clone()))),
                Err(err) => log::warn!("no se pudo abrir {}: {err}", path.display()),
            }
        }
        let (comp, project_path, status) = match from_file {
            Some((comp, path)) => {
                let text = crate::trf!("Proyecto cargado: {}", comp.name);
                (comp, path, text)
            }
            None => match project_format::load_autosave() {
                Some(comp) => {
                    let text = t("Sesión anterior recuperada (autosave)").to_owned();
                    (comp, None, text)
                }
                None => (
                    Composition::demo(),
                    None,
                    t("Demo lista · pulsa 1–8 para disparar columnas · espacio para el reloj")
                        .to_owned(),
                ),
            },
        };

        let mut app = Self::with_composition(comp, project_path, status, settings);
        // Los proyectos antiguos pueden apuntar a MP4/H.264. Se optimizan a
        // DXV3 en segundo plano para que la reproducción no sature la CPU.
        if app.auto_dxv {
            let videos: Vec<MediaSource> = app
                .comp
                .media
                .iter()
                .map(|entry| entry.source.clone())
                .filter(|source| matches!(source, MediaSource::Video(_)))
                .collect();
            for source in videos {
                app.schedule_dxv_for(&source);
            }
        }
        if let Some(render_state) = cc.wgpu_render_state.as_ref() {
            let size = (app.frame.width, app.frame.height);
            match GpuCompositor::new(render_state, size) {
                Some(gpu) => {
                    let info = render_state.adapter.get_info();
                    log::info!("composición GPU activa: {} ({:?})", info.name, info.backend);
                    app.gpu_name = Some(info.name);
                    app.gpu = Some(gpu);
                }
                None => {
                    log::warn!("no se pudo crear la composición GPU; se usa CPU");
                }
            }
        } else {
            log::warn!("eframe no expone estado wgpu; se usa composición en CPU");
        }
        if startup.is_some() {
            app.dirty = false;
        }
        app
    }

    fn with_composition(
        comp: Composition,
        project_path: Option<PathBuf>,
        status: String,
        settings: Settings,
    ) -> Self {
        let mut comp = comp;
        comp.normalize();
        let work_size = (settings.work_size[0], settings.work_size[1]);
        let mut bank = MediaBank::new(work_size);
        let runtime = Runtime::new(comp.layers.len());

        // No se activa ningún clip ni el reloj al abrir: el usuario decide qué
        // lanzar. Así una sesión vacía no consume CPU ni muestra contenido que
        // no se ha pedido.
        for layer in &comp.layers {
            for clip in layer.clips.iter().flatten() {
                let _ = bank.ensure(&clip.source);
            }
        }

        let transport = Transport::new(comp.bpm, comp.quantize);
        let mut converter = crate::convert::Converter::default();
        converter.max_height = settings.dxv_height;

        let mut app = Self {
            comp,
            transport,
            runtime,
            bank,
            project_path,
            dirty: false,
            ui_prefs: settings.ui.clone(),
            language: crate::i18n::language(),
            persist_settings: true,
            tab: Tab::Composition,
            cell_rects: Vec::new(),
            selected_cell: Some((0, 0)),
            selected_layer: 0,
            selected_media: None,
            selected_generator: Some(0),
            selected_slice: 0,
            fs_browser: FsBrowser::new(settings.ui.browser_last_dir.clone()),
            selected_browser: None,
            // Al arrancar no hay nada seleccionado en la previa: así no se
            // abre ningún stream de vídeo solo al cargar el proyecto.
            preview_target: PreviewTarget::Browser,
            preview_tex: None,
            free_area: Rect::NOTHING,
            free_force_layout: false,
            frame: Frame::black(work_size.0, work_size.1),
            frame_tex: None,
            gpu: None,
            canvases: Vec::new(),
            out_tex: Vec::new(),
            thumb_tex: HashMap::new(),
            thumb_failed: HashSet::new(),
            open_outputs: HashSet::new(),
            live_open: false,
            live_monitor: None,
            drag: None,
            show_help: false,
            show_settings: false,
            show_layer_details: false,
            fullscreen: false,
            media_filter: String::new(),
            search: crate::search::MediaSearch::new(),
            omnibox: OmniboxState::default(),
            resources: crate::resources::Resources::new(),
            gpu_name: None,
            midi: control_midi::MidiHub::new(),
            midi_ports: Vec::new(),
            midi_port: settings.midi_port.clone(),
            osc: control_osc::OscServer::new(),
            osc_port: settings.osc_port,
            osc_enabled: settings.osc_enabled,
            dmx: dmx::ArtNetSender::new(),
            dmx_target: settings.dmx_target.clone(),
            dmx_universe: settings.dmx_universe,
            dmx_enabled: settings.dmx_enabled,
            midi_bindings: settings.midi_bindings.clone(),
            midi_learn: None,
            blackout: false,
            recorder: recording::Recorder::new(),
            record_dir: settings.record_dir.clone(),
            last_recording: None,
            converter,
            auto_dxv: settings.auto_dxv,
            pending_dxv: HashSet::new(),
            dxv_checked: HashMap::new(),
            dxv_failed: HashSet::new(),
            // Deja respirar al arranque antes de empezar a convertir: la
            // primera impresión debe ser una interfaz fluida, no el ventilador.
            next_dxv_sweep: Instant::now() + Duration::from_secs(3),
            work_size,
            target_fps: settings.target_fps,
            fps: 0.0,
            video_fps: 0.0,
            video_prev_delivered: 0,
            video_prev_at: Instant::now(),
            video_dropped: 0,
            fps_counter: 0,
            fps_started: Instant::now(),
            last_render: Instant::now(),
            needs_render: true,
            status,
            status_at: Instant::now(),
            last_autosave: Instant::now(),
        };
        app.apply_control_settings(&settings);
        app
    }

    /// Abre el omnibox y pide el foco para su caja, con la primera fila
    /// resaltada. Si ya estaba abierto, conserva el resaltado y la caja
    /// selecciona el texto al recibir el foco (atajo repetido).
    pub(crate) fn open_omnibox(&mut self) {
        if !self.omnibox.open {
            self.omnibox.highlight = 0;
        }
        self.omnibox.open = true;
        self.omnibox.focus_requested = true;
    }

    /// Cierra el omnibox y apaga la petición de foco.
    pub(crate) fn close_omnibox(&mut self) {
        self.omnibox.open = false;
        self.omnibox.focus_requested = false;
    }

    /// Año/mes/día no aplica: mensaje efímero en la barra de estado.
    pub(crate) fn mark_status(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_at = Instant::now();
    }

    /// Aplica la configuración de control guardada (MIDI, OSC y DMX).
    fn apply_control_settings(&mut self, settings: &Settings) {
        self.midi.refresh_ports();
        self.midi_ports = self.midi.ports().to_vec();
        if let Some(name) = settings.midi_port.clone() {
            match self.midi.connect_by_name(&name) {
                Ok(connected) => self.midi_port = Some(connected),
                Err(err) => {
                    log::warn!("{err}");
                    self.midi_port = None;
                }
            }
        }
        if settings.osc_enabled {
            match self.osc.start(settings.osc_port) {
                Ok(()) => self.osc_enabled = true,
                Err(err) => {
                    log::warn!("{err}");
                    self.osc_enabled = false;
                }
            }
        }
        if settings.dmx_enabled {
            match self
                .dmx
                .configure(&settings.dmx_target, settings.dmx_universe)
            {
                Ok(()) => self.dmx_enabled = true,
                Err(err) => {
                    log::warn!("{err}");
                    self.dmx_enabled = false;
                }
            }
        }
    }

    /// Conecta (o desconecta) el puerto MIDI por índice.
    pub(crate) fn select_midi_port(&mut self, index: Option<usize>) {
        match index {
            Some(index) => match self.midi.connect(index) {
                Ok(name) => {
                    self.midi_port = Some(name.clone());
                    self.mark_status(crate::trf!("MIDI conectado: {name}"));
                }
                Err(err) => self.mark_status(err),
            },
            None => {
                self.midi.disconnect();
                self.midi_port = None;
                self.mark_status(t("MIDI desconectado"));
            }
        }
        self.save_settings();
    }

    /// Relee los puertos MIDI disponibles.
    pub(crate) fn refresh_midi_ports(&mut self) {
        self.midi.refresh_ports();
        self.midi_ports = self.midi.ports().to_vec();
        if self.midi_ports.is_empty() {
            self.mark_status(t("No hay puertos MIDI disponibles"));
        }
    }

    /// Abre o cierra el servidor OSC.
    pub(crate) fn toggle_osc(&mut self) {
        if self.osc.running() {
            self.osc.stop();
            self.osc_enabled = false;
            self.mark_status(t("OSC detenido"));
        } else {
            match self.osc.start(self.osc_port) {
                Ok(()) => {
                    self.osc_enabled = true;
                    self.mark_status(crate::trf!("OSC escuchando en UDP {}", self.osc_port));
                }
                Err(err) => {
                    self.osc_enabled = false;
                    self.mark_status(err);
                }
            }
        }
        self.save_settings();
    }

    /// Cambia el puerto OSC y reinicia el servidor si estaba activo.
    pub(crate) fn set_osc_port(&mut self, port: u16) {
        self.osc_port = port.clamp(1024, 65535);
        if self.osc.running() {
            let _ = self.osc.start(self.osc_port);
        }
        self.save_settings();
    }

    /// Activa o desactiva la salida Art-Net.
    pub(crate) fn set_dmx_enabled(&mut self, enabled: bool) {
        if enabled {
            match self.dmx.configure(&self.dmx_target, self.dmx_universe) {
                Ok(()) => {
                    self.dmx_enabled = true;
                    self.mark_status(crate::trf!(
                        "DMX Art-Net a {} · universo {}",
                        self.dmx_target,
                        self.dmx_universe
                    ));
                }
                Err(err) => {
                    self.dmx_enabled = false;
                    self.mark_status(err);
                }
            }
        } else {
            self.dmx_enabled = false;
            self.dmx = dmx::ArtNetSender::new();
            self.mark_status(t("DMX desactivado"));
        }
        self.save_settings();
    }

    /// Cambia destino y universo DMX, reconectando si estaba activo.
    pub(crate) fn set_dmx_target(&mut self, target: String, universe: u16) {
        self.dmx_target = target;
        self.dmx_universe = universe.min(0x7FFF);
        if self.dmx_enabled {
            self.set_dmx_enabled(true);
        } else {
            self.save_settings();
        }
    }

    /// Procesa los mensajes de MIDI y OSC recibidos desde el último frame.
    fn poll_controllers(&mut self) {
        let midi_events = self.midi.poll();
        for event in midi_events {
            self.apply_midi_event(event);
        }

        let osc_messages = self.osc.poll();
        for message in osc_messages {
            self.apply_osc_message(&message);
        }
    }

    fn apply_midi_target(&mut self, target: MidiTarget, value: f32) {
        let value = value.clamp(0.0, 1.0);
        match target {
            MidiTarget::Crossfader => self.comp.crossfader = value,
            MidiTarget::Master => self.comp.master_opacity = value,
            _ => {
                if let Some(layer) = target.layer()
                    && let Some(layer) = self.comp.layers.get_mut(layer)
                {
                    layer.opacity = value;
                }
            }
        }
        self.needs_render = true;
    }

    /// Entra en modo aprendizaje: el siguiente CC se asocia al parámetro.
    pub(crate) fn start_midi_learn(&mut self, target: MidiTarget) {
        self.midi_learn = Some(target);
        self.mark_status(crate::trf!(
            "MIDI learn: mueve un control para asignarlo a {}",
            t(target.label())
        ));
    }

    /// Cancela el aprendizaje pendiente.
    pub(crate) fn cancel_midi_learn(&mut self) {
        self.midi_learn = None;
        self.mark_status(t("MIDI learn cancelado"));
    }

    /// Elimina la asociación de un controlador.
    pub(crate) fn remove_midi_binding(&mut self, controller: u8) {
        self.midi_bindings.retain(|b| b.controller != controller);
        self.save_settings();
        self.mark_status(crate::trf!("Asociación CC{controller} eliminada"));
    }

    /// Borra todas las asociaciones aprendidas.
    pub(crate) fn clear_midi_bindings(&mut self) {
        self.midi_bindings.clear();
        self.save_settings();
        self.mark_status(t("Asociaciones MIDI borradas"));
    }

    fn apply_midi_event(&mut self, event: control_midi::MidiEvent) {
        use control_midi::MidiEvent;
        match event {
            MidiEvent::NoteOn { note, velocity } => {
                if (36..=43).contains(&note) {
                    self.trigger_column(usize::from(note - 36));
                } else if velocity > 0 {
                    match note {
                        48 => self.trigger_column(0),
                        49 => self.trigger_column(1),
                        50 => self.trigger_column(2),
                        51 => self.trigger_column(3),
                        _ => {}
                    }
                }
            }
            MidiEvent::NoteOff { .. } => {}
            MidiEvent::Control { controller, value } => {
                let normalized = f32::from(value) / 127.0;
                if let Some(target) = self.midi_learn.take() {
                    self.midi_bindings.retain(|b| b.controller != controller);
                    self.midi_bindings.push(MidiBinding { controller, target });
                    self.save_settings();
                    self.apply_midi_target(target, normalized);
                    self.mark_status(crate::trf!(
                        "MIDI aprendido: CC{controller} → {}",
                        t(target.label())
                    ));
                    return;
                }
                if let Some(binding) = self
                    .midi_bindings
                    .iter()
                    .find(|b| b.controller == controller)
                    .map(|b| b.target)
                {
                    self.apply_midi_target(binding, normalized);
                    return;
                }
                match controller {
                    1 => {
                        self.comp.crossfader = normalized;
                        self.needs_render = true;
                    }
                    7 => {
                        self.comp.master_opacity = normalized;
                        self.needs_render = true;
                    }
                    10..=13 => {
                        let layer = usize::from(controller - 10);
                        if let Some(layer) = self.comp.layers.get_mut(layer) {
                            layer.opacity = normalized;
                            self.needs_render = true;
                        }
                    }
                    64 if value > 63 => self.transport.toggle(),
                    65 if value > 63 => self.stop_all(),
                    _ => {}
                }
            }
            MidiEvent::PitchBend { value } => {
                self.comp.crossfader = f32::from(value) / 16383.0;
                self.needs_render = true;
            }
        }
    }

    fn apply_osc_message(&mut self, message: &control_osc::OscMessage) {
        let parts: Vec<&str> = message.address.trim_matches('/').split('/').collect();
        if parts.first() != Some(&t("osvj")) {
            return;
        }
        let value = message.first().map_or(0.0, control_osc::OscArg::as_f32);
        match parts.get(1).copied() {
            Some("column") => {
                if let Some(column) = parts.get(2).and_then(|p| p.parse::<usize>().ok())
                    && (1..=8).contains(&column)
                {
                    self.trigger_column(column - 1);
                }
            }
            Some("crossfader") => {
                self.comp.crossfader = value.clamp(0.0, 1.0);
                self.needs_render = true;
            }
            Some("master") => {
                self.comp.master_opacity = value.clamp(0.0, 1.0);
                self.needs_render = true;
            }
            Some("bpm") => {
                self.comp.bpm = f64::from(value).clamp(40.0, 300.0);
                self.sync_transport();
            }
            Some("play") => self.transport.play(),
            Some("pause") => self.transport.pause(),
            Some("stop") => {
                self.transport.pause();
                self.stop_all();
            }
            Some("panic") => self.stop_all(),
            Some("layer") => {
                let layer = parts.get(2).and_then(|p| p.parse::<usize>().ok());
                if let (Some(layer), Some("opacity")) = (layer, parts.get(3).copied())
                    && let Some(layer) = self.comp.layers.get_mut(layer.saturating_sub(1))
                {
                    layer.opacity = value.clamp(0.0, 1.0);
                    self.needs_render = true;
                }
            }
            Some("record") => {
                let should_record = value >= 0.5;
                if should_record != self.recorder.is_recording() {
                    self.toggle_recording();
                }
            }
            _ => {}
        }
    }

    /// Construye el estado que se publica por Art-Net.
    fn dmx_state(&self) -> dmx::DmxState {
        let mut columns = [0u8; 4];
        for (index, active) in self.runtime.active.iter().take(4).enumerate() {
            columns[index] = active.map_or(0, |column| (column + 1) as u8);
        }
        let mut layers = [0.0_f32; 4];
        for (index, layer) in self.comp.layers.iter().take(4).enumerate() {
            layers[index] = layer.opacity;
        }
        dmx::DmxState {
            master: self.comp.master_opacity,
            crossfader: self.comp.crossfader,
            layers,
            columns,
            bpm: self.comp.bpm as f32,
            level: self.bank.audio_level(),
            bands: self.bank.audio_bands(),
        }
    }

    fn update_dmx(&mut self) {
        if !self.dmx_enabled {
            return;
        }
        let state = self.dmx_state();
        self.dmx.update(&state);
    }

    /// Carpeta donde se guardan las grabaciones.
    #[must_use]
    pub(crate) fn recording_dir(&self) -> PathBuf {
        if self.record_dir.trim().is_empty() {
            diagnostics::data_dir().join(t("grabaciones"))
        } else {
            PathBuf::from(self.record_dir.trim())
        }
    }

    /// Fija la carpeta de grabaciones.
    pub(crate) fn set_recording_dir(&mut self, dir: String) {
        self.record_dir = dir;
        self.save_settings();
    }

    /// Empieza o termina una grabación de la primera salida (o la composición).
    pub(crate) fn toggle_recording(&mut self) {
        if self.recorder.is_recording() {
            match self.recorder.stop() {
                Some(path) => {
                    self.last_recording = Some(path.clone());
                    self.mark_status(crate::trf!("Grabación guardada: {}", path.display()));
                }
                None => {
                    let error = self
                        .recorder
                        .error()
                        .unwrap_or(t("grabación: no se pudo cerrar el archivo"))
                        .to_owned();
                    self.mark_status(error);
                }
            }
            self.needs_render = true;
            return;
        }

        let (width, height) = self
            .comp
            .outputs
            .first()
            .map_or(self.work_size, |output| (output.width, output.height));
        let path = self.recording_dir().join(recording_file_name());
        match self.recorder.start(&path, width, height, self.target_fps) {
            Ok(()) => self.mark_status(crate::trf!(
                "Grabando {width}×{height} a {} fps · {}",
                self.target_fps.round(),
                path.display()
            )),
            Err(err) => self.mark_status(err),
        }
        self.needs_render = true;
    }

    /// Ruta del proyecto activa, si la hay.
    #[must_use]
    pub(crate) fn project_label(&self) -> String {
        self.project_path
            .as_ref()
            .map(|p| project_format::project_name(p))
            .unwrap_or_else(|| self.comp.name.clone())
    }

    /// ¿Hay algún clip animado en pantalla?
    pub(crate) fn is_animating(&self) -> bool {
        for (index, active) in self.runtime.active.iter().enumerate() {
            let Some(column) = active else { continue };
            let Some(layer) = self.comp.layers.get(index) else {
                continue;
            };
            if !layer.visible {
                continue;
            }
            if let Some(solo) = self.runtime.solo
                && solo != index
            {
                continue;
            }
            if let Some(clip) = layer.clips.get(*column).and_then(Option::as_ref)
                && matches!(
                    clip.source,
                    MediaSource::Builtin(_)
                        | MediaSource::Video(_)
                        | MediaSource::Animated(_)
                        | MediaSource::Sequence { .. }
                )
            {
                return true;
            }
        }
        false
    }

    /// ¿Hay algún clip activo, animado o no?
    #[must_use]
    pub(crate) fn any_active(&self) -> bool {
        self.runtime.active.iter().any(Option::is_some)
    }

    /// Número de medios decodificados.
    #[must_use]
    pub(crate) fn media_count(&self) -> usize {
        self.comp.media.len()
    }

    fn sync_transport(&mut self) {
        if (self.transport.bpm() - self.comp.bpm).abs() > 1e-6 {
            self.transport.set_bpm(self.comp.bpm);
        }
        if self.transport.quantize() != self.comp.quantize {
            self.transport.set_quantize(self.comp.quantize);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let (command, shift, space, help, settings, record) = ctx.input(|i| {
            (
                i.modifiers.command,
                i.modifiers.shift,
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::H) || i.key_pressed(egui::Key::F1),
                i.key_pressed(egui::Key::F2),
                i.key_pressed(egui::Key::R),
            )
        });

        if command {
            if ctx.input(|i| i.key_pressed(egui::Key::S)) {
                self.save(shift);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::O)) {
                self.open_dialog();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::N)) {
                self.new_demo();
            }
        }

        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.toggle_fullscreen(ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F3)) {
            self.tab = if self.tab == Tab::Composition {
                Tab::Output
            } else {
                Tab::Composition
            };
            self.needs_render = true;
        }
        if help {
            self.show_help = true;
        }
        if settings {
            self.show_settings = true;
        }

        // El atajo del omnibox funciona también escribiendo en otro campo:
        // va antes del corte por `typing` de abajo y consume la tecla para
        // que ningún campo la reciba después (ver `take_omnibox_shortcut`).
        if take_omnibox_shortcut(ctx) {
            self.open_omnibox();
        }

        if typing {
            return;
        }

        // Cambiar de espacio no debe ocurrir mientras se escribe en un campo.
        if command {
            let workspace_keys = [
                egui::Key::Num1,
                egui::Key::Num2,
                egui::Key::Num3,
                egui::Key::Num4,
            ];
            for (index, key) in workspace_keys.iter().enumerate() {
                if ctx.input(|i| i.key_pressed(*key)) {
                    self.set_workspace(Workspace::ALL[index]);
                }
            }
        }

        if record {
            self.toggle_recording();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::B)) {
            self.toggle_blackout();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::A)) {
            self.comp.autopilot.enabled = !self.comp.autopilot.enabled;
            let state = if self.comp.autopilot.enabled {
                t("Piloto automático activado")
            } else {
                t("Piloto automático desactivado")
            };
            self.mark_status(state);
        }
        if space {
            self.transport.toggle();
            let state = if self.transport.is_playing() {
                t("Reloj en marcha")
            } else {
                t("Reloj en pausa")
            };
            self.mark_status(state);
        }

        let keys = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
        ];
        let pressed = ctx.input(|i| keys.iter().position(|k| i.key_pressed(*k)));
        if !command && let Some(column) = pressed {
            self.trigger_column(column);
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            let windows_open = self.show_help || self.show_settings;
            match escape_action(
                self.omnibox.open,
                self.search.query.trim().is_empty(),
                windows_open,
            ) {
                EscapeAction::CloseOmnibox => self.close_omnibox(),
                EscapeAction::ClearSearch => {
                    self.search.query.clear();
                    self.search.cancel_search();
                }
                EscapeAction::CloseWindows => {
                    self.show_help = false;
                    self.show_settings = false;
                }
                EscapeAction::StopAll => {
                    self.show_help = false;
                    self.show_settings = false;
                    self.stop_all();
                }
            }
        }
    }

    /// Celda cuyo rectángulo registrado contiene `pos` (la última gana).
    #[must_use]
    pub(crate) fn cell_at(&self, pos: egui::Pos2) -> Option<(usize, usize)> {
        self.cell_rects
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(pos))
            .map(|(cell, _)| *cell)
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        // Corre antes del dibujo: `cell_rects` tiene los rects del fotograma
        // anterior. No vaciarlos aquí.
        let hover = ctx.input(|i| i.pointer.hover_pos());
        let cell = hover.and_then(|pos| self.cell_at(pos));
        let sources = self.classify_paths(dropped);
        if sources.is_empty() {
            return;
        }
        if let Some((layer, column)) = cell {
            let first = sources[0].clone();
            let remaining: Vec<MediaSource> = sources.into_iter().skip(1).collect();
            self.assign_source_to_cell(first.clone(), layer, column);
            // El estado del colocado lo fija `assign_source_to_cell`; la
            // importación del resto lo pisaría, así que se restaura.
            let placed_status = self.status.clone();
            if !remaining.is_empty() {
                self.import_sources(remaining);
                self.mark_status(placed_status);
            }
            self.select_browser_source(Some(first));
        } else {
            self.import_sources(sources);
        }
    }

    /// Clasifica rutas de ficheros o carpetas en orígenes importables.
    ///
    /// Informa en la barra de estado de cada fichero no reconocido; las
    /// carpetas se escanean y los medios que contengan se incluyen.
    fn classify_paths(&mut self, paths: Vec<PathBuf>) -> Vec<MediaSource> {
        let mut sources = Vec::new();
        for path in paths {
            if path.is_dir() {
                for file in media_library::scan_folder(&path) {
                    if let Some(source) = media_library::classify_path(&file) {
                        sources.push(source);
                    }
                }
            } else if let Some(source) = media_library::classify_path(&path) {
                sources.push(source);
            } else {
                self.mark_status(crate::trf!(
                    "Formato no reconocido: {}",
                    path.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string())
                ));
            }
        }
        sources
    }

    /// Alterna pantalla completa del lienzo principal.
    pub(crate) fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        let text = if self.fullscreen {
            t("Pantalla completa · F11 o Esc para salir")
        } else {
            t("Ventana normal")
        };
        self.mark_status(text);
    }

    /// Alterna el apagón de la salida (sin detener los clips).
    pub(crate) fn toggle_blackout(&mut self) {
        self.blackout = !self.blackout;
        self.needs_render = true;
        self.mark_status(if self.blackout {
            t("Salida en negro (B para volver)")
        } else {
            t("Salida restaurada")
        });
    }

    /// Dispara una celda.
    pub(crate) fn trigger_cell(&mut self, layer: usize, column: usize) {
        let now = Instant::now();
        let error = engine::trigger_cell(
            &self.comp,
            &self.transport,
            &mut self.runtime,
            &mut self.bank,
            layer,
            column,
            now,
        );
        if let Some(err) = error {
            self.mark_status(crate::trf!("No se pudo reproducir: {err}"));
        } else if self.runtime.pending.iter().any(|p| p.layer == layer) {
            self.mark_status(t("Disparo en cola: entra en el siguiente tiempo fuerte"));
        }
        self.needs_render = true;
    }

    /// Dispara una columna completa.
    pub(crate) fn trigger_column(&mut self, column: usize) {
        let now = Instant::now();
        let error = engine::trigger_column(
            &self.comp,
            &self.transport,
            &mut self.runtime,
            &mut self.bank,
            column,
            now,
        );
        if let Some(err) = error {
            self.mark_status(crate::trf!("No se pudo reproducir: {err}"));
        } else {
            self.mark_status(crate::trf!("Columna {} disparada", column + 1));
        }
        self.needs_render = true;
    }

    /// Detiene una capa.
    pub(crate) fn stop_layer(&mut self, layer: usize) {
        engine::clear_layer(&mut self.runtime, &mut self.bank, layer);
        self.mark_status(crate::trf!("Capa {} detenida", layer + 1));
        self.needs_render = true;
    }

    /// Detiene todas las capas.
    pub(crate) fn stop_all(&mut self) {
        engine::clear_all(&mut self.runtime, &mut self.bank);
        self.mark_status(t("Todas las capas detenidas"));
        self.needs_render = true;
    }

    /// Instala un medio en la celda seleccionada.
    pub(crate) fn assign_source(&mut self, source: MediaSource) {
        let name = source.display_name();
        let index = self.comp.add_media(source.clone());
        self.selected_media = Some(index);
        let _ = self.bank.ensure(&source);
        self.schedule_dxv_for(&source);

        if let Some((layer, column)) = self.selected_cell {
            self.comp.set_clip(layer, column, Some(Clip::new(source)));
            self.mark_status(crate::trf!(
                "«{name}» en capa {} · columna {}",
                layer + 1,
                column + 1
            ));
            self.needs_render = true;
        } else {
            self.mark_status(t(
                "Medio añadido. Selecciona una celda de la rejilla para usarlo.",
            ));
        }
    }

    /// Asigna el medio seleccionado del navegador.
    pub(crate) fn assign_selected_media(&mut self) {
        if let Some(index) = self.selected_media
            && let Some(entry) = self.comp.media.get(index)
        {
            let source = entry.source.clone();
            self.assign_source(source);
            return;
        }
        if let Some(index) = self.selected_generator
            && let Some(kind) = project_model::BuiltinVisual::all().get(index)
        {
            self.assign_source(MediaSource::Builtin(*kind));
            return;
        }
        self.mark_status(t("Elige antes un medio o un generador en el navegador"));
    }

    /// Fija la selección del navegador y apunta la previsualización al panel.
    ///
    /// Un generador se refleja en `selected_generator`; cualquier otro origen se
    /// busca en la biblioteca y se refleja en `selected_media`. Pasar `None`
    /// (por ejemplo al elegir una carpeta) limpia la selección. Nunca toca la
    /// celda activa.
    pub(crate) fn select_browser_source(&mut self, source: Option<MediaSource>) {
        self.preview_target = PreviewTarget::Browser;
        self.selected_browser.clone_from(&source);
        match source {
            Some(MediaSource::Builtin(kind)) => {
                self.selected_generator = project_model::BuiltinVisual::all()
                    .iter()
                    .position(|item| item == &kind);
                self.selected_media = None;
            }
            Some(source) => {
                self.selected_media = self.comp.media.iter().position(|m| m.source == source);
                self.selected_generator = None;
            }
            None => {
                self.selected_media = None;
                self.selected_generator = None;
            }
        }
    }

    /// Origen que debe mostrar el monitor de preview según la última selección.
    ///
    /// Sin selección en el panel apuntado devuelve `None`: no resucita el
    /// último clip que ocupó el preview.
    #[must_use]
    pub(crate) fn preview_source(&self) -> Option<MediaSource> {
        match self.preview_target {
            PreviewTarget::Browser => self.selected_browser.clone(),
            PreviewTarget::Cell => self
                .selected_cell
                .and_then(|(layer, column)| self.comp.clip(layer, column))
                .map(|clip| clip.source.clone()),
        }
    }

    /// Capa cuyo clip activo usa `source`, si la hay.
    #[must_use]
    pub(crate) fn preview_active_layer(&self, source: &MediaSource) -> Option<usize> {
        for (layer, active) in self.runtime.active.iter().enumerate() {
            let Some(column) = active else { continue };
            if let Some(clip) = self.comp.clip(layer, *column)
                && clip.source == *source
            {
                return Some(layer);
            }
        }
        None
    }

    /// Sincroniza el stream independiente de preview con los monitores.
    ///
    /// Si no son visibles o no hay origen, lo detiene. Si el origen ya suena en
    /// una capa activa, también lo detiene y se reutiliza el fotograma de esa
    /// capa; en caso contrario se abre el stream propio del preview.
    pub(crate) fn sync_preview(&mut self, visible: bool) {
        let source = if visible { self.preview_source() } else { None };
        let result = match source.as_ref() {
            Some(source) if self.preview_active_layer(source).is_none() => {
                self.bank.set_preview(Some(source))
            }
            _ => self.bank.set_preview(None),
        };
        if let Err(err) = result {
            log::warn!("preview: {err}");
        }
    }

    /// Etiqueta del motor del preview (`DXV·GPU` o `ffmpeg·CPU`).
    ///
    /// `None` cuando no hay vídeo en marcha (imágenes y demás origen fijo).
    #[must_use]
    pub(crate) fn preview_label(&self) -> Option<&'static str> {
        let source = self.preview_source()?;
        let backend = match self.preview_active_layer(&source) {
            Some(layer) => self.bank.video_backend(layer),
            None => self.bank.preview_backend(),
        }?;
        Some(if backend == t("DXV") {
            t("DXV·GPU")
        } else {
            t("ffmpeg·CPU")
        })
    }

    /// Importa un medio del equipo a la biblioteca y lo deja seleccionado.
    pub(crate) fn import_browser_source(&mut self, source: MediaSource) {
        let name = source.display_name();
        let before = self.comp.media.len();
        self.comp.add_media(source.clone());
        let added = self.comp.media.len() != before;
        let loaded = self.bank.ensure(&source);
        self.schedule_dxv_for(&source);
        if added {
            self.dirty = true;
        }
        self.select_browser_source(Some(source));
        match loaded {
            Err(err) => {
                log::warn!("no se pudo cargar «{name}»: {err}");
                self.mark_status(crate::trf!("No se pudo cargar «{name}»: {err}"));
            }
            Ok(()) if added => self.mark_status(crate::trf!("«{name}» añadido a la biblioteca")),
            Ok(()) => self.mark_status(crate::trf!("«{name}» ya estaba en la biblioteca")),
        }
    }

    /// Usa la selección del navegador (o la de la biblioteca) en la celda.
    pub(crate) fn use_browser_selection(&mut self) {
        if let Some(source) = self.selected_browser.clone() {
            self.assign_source(source);
        } else {
            self.assign_selected_media();
        }
    }

    /// Quita el clip de una celda.
    pub(crate) fn clear_cell(&mut self, layer: usize, column: usize) {
        self.comp.set_clip(layer, column, None);
        if self.runtime.active.get(layer).copied().flatten() == Some(column) {
            self.stop_layer(layer);
        }
        self.mark_status(crate::trf!(
            "Celda vacía: capa {} · columna {}",
            layer + 1,
            column + 1
        ));
        self.needs_render = true;
    }

    /// Coloca un medio en una celda al soltarlo al arrastrar, sin dispararlo.
    ///
    /// Si la celda destino es la activa de su capa, la capa se detiene: el
    /// clip en marcha ya no es el que quedó instalado.
    pub(crate) fn assign_source_to_cell(
        &mut self,
        source: MediaSource,
        layer: usize,
        column: usize,
    ) {
        let valid = self
            .comp
            .layers
            .get(layer)
            .is_some_and(|l| l.clips.get(column).is_some());
        if !valid {
            self.mark_status(t("Celda no válida para soltar el medio"));
            return;
        }
        let name = source.display_name();
        if apply_drop(
            &mut self.comp,
            &DndPayload::Browser(source.clone()),
            (layer, column),
        ) {
            if let Err(err) = self.bank.ensure(&source) {
                log::warn!("no se pudo cargar «{name}» al soltar: {err}");
            }
            self.schedule_dxv_for(&source);
            self.select_browser_source(Some(source));
            self.dirty = true;
            self.needs_render = true;
            if self.runtime.active.get(layer).copied().flatten() == Some(column) {
                engine::clear_layer(&mut self.runtime, &mut self.bank, layer);
            }
            self.mark_status(crate::trf!(
                "«{name}» en capa {} · columna {}",
                layer + 1,
                column + 1
            ));
        }
    }

    /// Resuelve un arrastre soltado sobre una celda, sin disparar nada.
    ///
    /// Un intercambio detiene cada capa afectada cuyo clip activo haya cambiado
    /// de celda (origen o destino).
    pub(crate) fn apply_drop_to_cell(&mut self, payload: DndPayload, target: (usize, usize)) {
        match payload {
            DndPayload::Browser(source) => {
                self.assign_source_to_cell(source, target.0, target.1);
            }
            DndPayload::GridClip { layer, column } => {
                let origin = (layer, column);
                if apply_drop(
                    &mut self.comp,
                    &DndPayload::GridClip { layer, column },
                    target,
                ) {
                    let mut affected: Vec<usize> = Vec::new();
                    for (cell_layer, cell_column) in [origin, target] {
                        if self.runtime.active.get(cell_layer).copied().flatten()
                            == Some(cell_column)
                            && !affected.contains(&cell_layer)
                        {
                            affected.push(cell_layer);
                        }
                    }
                    for affected_layer in affected {
                        engine::clear_layer(&mut self.runtime, &mut self.bank, affected_layer);
                    }
                    self.dirty = true;
                    self.needs_render = true;
                    self.mark_status(crate::trf!(
                        "Clip intercambiado: capa {} · columna {} con capa {} · columna {}",
                        layer + 1,
                        column + 1,
                        target.0 + 1,
                        target.1 + 1
                    ));
                }
            }
        }
    }

    /// Importa ficheros o carpetas sueltas a la biblioteca.
    ///
    /// Nunca asigna a la celda seleccionada: para colocar un medio hay que
    /// soltarlo sobre una celda o usar «Asignar medio seleccionado».
    pub(crate) fn import_paths(&mut self, paths: Vec<PathBuf>) {
        let sources = self.classify_paths(paths);
        self.import_sources(sources);
    }

    /// Importa orígenes ya clasificados a la biblioteca y selecciona el primero.
    fn import_sources(&mut self, sources: Vec<MediaSource>) {
        if sources.is_empty() {
            return;
        }
        let count = sources.len();
        let first = sources[0].clone();
        for source in &sources {
            self.comp.add_media(source.clone());
            let _ = self.bank.ensure(source);
            self.schedule_dxv_for(source);
        }
        self.select_browser_source(Some(first));
        self.dirty = true;
        self.mark_status(crate::trf!(
            "{count} medios importados · elige una celda o arrastra a la rejilla"
        ));
    }

    /// Abre el diálogo de importación de ficheros.
    pub(crate) fn import_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter(
                t("Medios (imagen, GIF, vídeo, audio)"),
                &[
                    t("png"),
                    t("jpg"),
                    t("jpeg"),
                    t("webp"),
                    t("bmp"),
                    t("gif"),
                    t("mp4"),
                    t("mov"),
                    t("mkv"),
                    t("webm"),
                    t("avi"),
                    t("m4v"),
                    t("mpg"),
                    t("mpeg"),
                    t("wmv"),
                    t("mp3"),
                    t("wav"),
                    t("flac"),
                    t("ogg"),
                    t("m4a"),
                    t("aac"),
                    t("opus"),
                ],
            )
            .pick_files()
        {
            self.import_paths(files);
        }
    }

    /// Abre el diálogo de importación de carpeta.
    pub(crate) fn import_folder_dialog(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.import_paths(vec![dir]);
        }
    }

    /// Encola la conversión a DXV3 de un vídeo importado.
    ///
    /// Si ya existe una versión convertida en la caché se usa directamente.
    pub(crate) fn schedule_dxv_for(&mut self, source: &MediaSource) {
        let MediaSource::Video(path) = source else {
            return;
        };
        if !self.auto_dxv || self.pending_dxv.contains(path) || self.dxv_failed.contains(path) {
            return;
        }
        if self
            .dxv_checked
            .get(path)
            .is_some_and(|already_dxv| *already_dxv)
        {
            return;
        }
        if dxv::MovVideo::open(path).is_ok_and(|video| video.is_dxv()) {
            self.dxv_checked.insert(path.clone(), true);
            return;
        }
        self.dxv_checked.insert(path.clone(), false);
        let output = converted_path(path);
        if is_usable_dxv(&output) {
            log::info!(
                "DXV3: caché reutilizada para {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
            self.replace_video_source(path, &output);
            self.dxv_checked.insert(output, true);
            return;
        }
        self.pending_dxv.insert(path.clone());
        match self.converter.enqueue_auto(path.clone(), output.clone()) {
            Ok(()) => {
                log::info!(
                    "DXV3: en cola «{}» → {}",
                    path.file_name().unwrap_or_default().to_string_lossy(),
                    output.display()
                );
                self.mark_status(crate::trf!(
                    "Optimizando «{}» a DXV3 en segundo plano…",
                    source.display_name()
                ));
            }
            Err(err) => {
                self.pending_dxv.remove(path);
                self.dxv_failed.insert(path.clone());
                log::warn!(
                    "DXV3: no se pudo encolar {}: {err}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                );
                self.mark_status(crate::trf!("No se pudo convertir a DXV3: {err}"));
            }
        }
    }

    /// Encola la conversión manual a DXV3 de un vídeo del proyecto.
    ///
    /// No depende del barrido automático: el resultado se añade a la
    /// biblioteca para que el usuario lo use cuando quiera.
    pub(crate) fn enqueue_dxv_manual(&mut self, path: &Path) {
        if self.pending_dxv.contains(path) {
            return;
        }
        if self.dxv_checked.get(path).copied().unwrap_or(false)
            || dxv::MovVideo::open(path).is_ok_and(|video| video.is_dxv())
        {
            self.dxv_checked.insert(path.to_path_buf(), true);
            self.mark_status(t("Ese vídeo ya está en DXV3"));
            return;
        }
        self.dxv_failed.remove(path);
        self.dxv_checked.insert(path.to_path_buf(), false);
        let output = converted_path(path);
        if is_usable_dxv(&output) {
            self.replace_video_source(path, &output);
            self.dxv_checked.insert(output, true);
            self.mark_status(t("DXV3 en caché reutilizado"));
            return;
        }
        self.pending_dxv.insert(path.to_path_buf());
        match self
            .converter
            .enqueue_manual(path.to_path_buf(), output.clone())
        {
            Ok(()) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                log::info!("DXV3: en cola manual «{name}» → {}", output.display());
                self.mark_status(crate::trf!("Convirtiendo «{name}» a DXV3…"));
            }
            Err(err) => {
                self.pending_dxv.remove(path);
                self.dxv_failed.insert(path.to_path_buf());
                log::warn!(
                    "DXV3: no se pudo encolar {}: {err}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                );
                self.mark_status(crate::trf!("No se pudo convertir a DXV3: {err}"));
            }
        }
    }

    /// Punto de entrada del barrido automático: convierte de uno en uno los
    /// vídeos de la biblioteca que aún no son DXV.
    ///
    /// Solo trabaja con el transporte parado y sin grabar, para no competir
    /// por la CPU durante una sesión.
    fn sweep_dxv(&mut self, now: Instant) {
        if !self.auto_dxv
            || self.transport.is_playing()
            || self.recorder.is_recording()
            || self.converter.running
            || self.converter.queued() > 0
            || now < self.next_dxv_sweep
        {
            return;
        }
        self.next_dxv_sweep = now + Duration::from_secs(2);

        let sources: Vec<MediaSource> = self
            .comp
            .media
            .iter()
            .map(|entry| entry.source.clone())
            .filter(|source| matches!(source, MediaSource::Video(_)))
            .collect();
        for source in sources {
            let MediaSource::Video(path) = &source else {
                continue;
            };
            if self.pending_dxv.contains(path) || self.dxv_failed.contains(path) {
                continue;
            }
            match self.dxv_checked.get(path) {
                Some(true) => continue,
                Some(false) => {}
                None => {
                    if dxv::MovVideo::open(path).is_ok_and(|video| video.is_dxv()) {
                        self.dxv_checked.insert(path.clone(), true);
                        continue;
                    }
                    self.dxv_checked.insert(path.clone(), false);
                }
            }
            self.schedule_dxv_for(&source);
            return;
        }
    }

    /// Recalcula FPS reales de vídeo y descartes cada medio segundo.
    fn update_video_stats(&mut self, now: Instant) {
        self.video_dropped = self.bank.frames_dropped();
        let delivered = self.bank.frames_delivered();
        let elapsed = now.duration_since(self.video_prev_at).as_secs_f32();
        if elapsed >= 0.5 {
            let delta = delivered.saturating_sub(self.video_prev_delivered);
            self.video_fps = delta as f32 / elapsed;
            self.video_prev_delivered = delivered;
            self.video_prev_at = now;
        }
    }

    /// Convierte ahora el medio seleccionado, aunque el barrido esté en pausa.
    pub(crate) fn optimize_selected(&mut self) {
        let Some(entry) = self
            .selected_media
            .and_then(|index| self.comp.media.get(index))
        else {
            self.mark_status(t("Selecciona un vídeo de la biblioteca para optimizarlo"));
            return;
        };
        let source = entry.source.clone();
        let MediaSource::Video(path) = &source else {
            self.mark_status(t("El medio seleccionado no es un vídeo"));
            return;
        };
        self.dxv_failed.remove(path);
        self.dxv_checked.remove(path);
        self.schedule_dxv_for(&source);
        if self.dxv_failed.contains(path) {
            return;
        }
        self.converter.set_idle(true);
    }

    /// Sustituye un vídeo por su versión DXV3 en todo el proyecto.
    fn replace_video_source(&mut self, from: &Path, to: &Path) {
        let replacement = MediaSource::Video(to.to_path_buf());
        for entry in &mut self.comp.media {
            if let MediaSource::Video(path) = &mut entry.source
                && path.as_path() == from
            {
                entry.source = replacement.clone();
            }
        }

        let mut reload = Vec::new();
        for (layer_index, layer) in self.comp.layers.iter_mut().enumerate() {
            for (column, clip) in layer.clips.iter_mut().enumerate() {
                let Some(clip) = clip else { continue };
                if let MediaSource::Video(path) = &clip.source
                    && path.as_path() == from
                {
                    clip.source = replacement.clone();
                    if self.runtime.active.get(layer_index).copied().flatten() == Some(column) {
                        reload.push((layer_index, column));
                    }
                }
            }
        }

        let _ = self.bank.ensure(&replacement);
        let now = Instant::now();
        for (layer_index, column) in reload {
            let Some(clip) = self
                .comp
                .layers
                .get(layer_index)
                .and_then(|layer| layer.clips.get(column))
                .and_then(Option::as_ref)
            else {
                continue;
            };
            let looping = clip.loop_play;
            let speed = clip.speed;
            let _ = self
                .bank
                .start_video(layer_index, &replacement, looping, speed);
            if let Some(started) = self.runtime.started.get_mut(layer_index) {
                *started = Some(now);
            }
        }
        self.dirty = true;
        self.needs_render = true;
    }

    /// Nuevo proyecto de demostración.
    pub(crate) fn new_demo(&mut self) {
        self.replace_project(Composition::demo(), None, t("Nueva demo cargada"));
    }

    /// Nuevo proyecto vacío (cuatro capas sin clips).
    pub(crate) fn new_empty(&mut self) {
        self.replace_project(
            Composition::empty(t("Sin título")),
            None,
            t("Proyecto vacío · importa medios con el navegador"),
        );
    }

    fn replace_project(&mut self, comp: Composition, path: Option<PathBuf>, status: &str) {
        self.recorder.stop();
        self.bank.stop_all_videos();
        self.bank.clear();
        self.thumb_tex.clear();
        self.thumb_failed.clear();
        self.out_tex.clear();
        self.canvases.clear();
        self.runtime = Runtime::new(comp.layers.len());
        self.blackout = false;
        self.comp = comp;
        self.comp.normalize();
        self.project_path = path;
        self.dirty = false;
        self.selected_cell = Some((0, 0));
        self.selected_layer = 0;
        self.selected_media = None;
        self.selected_slice = 0;
        self.comp.selected_output = 0;
        self.drag = None;

        let now = Instant::now();
        for layer_index in 0..self.comp.layers.len() {
            let first = self.comp.layers[layer_index]
                .clips
                .iter()
                .position(Option::is_some);
            if let Some(column) = first {
                let _ = engine::activate(
                    &self.comp,
                    &mut self.runtime,
                    &mut self.bank,
                    layer_index,
                    column,
                    now,
                );
            }
        }
        self.mark_status(status);
        self.needs_render = true;
    }

    /// Carga un proyecto desde disco.
    pub(crate) fn load_project(&mut self, path: PathBuf) {
        match project_format::load(&path) {
            Ok(comp) => {
                let name = comp.name.clone();
                self.replace_project(comp, Some(path), &crate::trf!("Proyecto cargado: {name}"));
                self.dirty = false;
            }
            Err(err) => self.mark_status(crate::trf!("No se pudo abrir el proyecto: {err}")),
        }
    }

    /// Diálogo de apertura de proyecto.
    pub(crate) fn open_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(t("Proyecto OSVJ"), &[t("osvj")])
            .add_filter(t("Proyecto antiguo (Umbral)"), &[t("umbral")])
            .add_filter(
                t("Todos los proyectos"),
                &[t("osvj"), t("umbral"), t("json")],
            )
            .pick_file()
        {
            self.load_project(path);
        }
    }

    /// Guarda el proyecto. Si `as_new`, pide ruta siempre.
    pub(crate) fn save(&mut self, as_new: bool) {
        let path = if as_new || self.project_path.is_none() {
            let suggested = crate::trf!("{}.osvj", sanitize_file_name(&self.project_label()));
            let picked = rfd::FileDialog::new()
                .add_filter(t("Proyecto OSVJ"), &[t("osvj")])
                .set_file_name(suggested)
                .save_file();
            let Some(mut path) = picked else { return };
            if path.extension().is_none() {
                path.set_extension(project_format::EXTENSION);
            }
            Some(path)
        } else {
            self.project_path.clone()
        };

        let Some(path) = path else { return };
        match project_format::save(&self.comp, &path) {
            Ok(()) => {
                self.comp.name = project_format::project_name(&path);
                self.project_path = Some(path.clone());
                self.dirty = false;
                self.mark_status(crate::trf!("Guardado: {}", path.display()));
            }
            Err(err) => self.mark_status(crate::trf!("No se pudo guardar: {err}")),
        }
    }

    /// Cambia la resolución de trabajo y reconstruye la caché de medios.
    pub(crate) fn set_work_size(&mut self, size: (u32, u32)) {
        if self.work_size == size {
            return;
        }
        self.work_size = size;
        self.save_settings();
        self.bank.stop_all_videos();
        self.bank = MediaBank::new(size);
        self.thumb_tex.clear();
        self.thumb_failed.clear();
        self.frame = Frame::black(size.0, size.1);
        self.frame_tex = None;
        self.out_tex.clear();
        self.canvases.clear();
        for layer in &self.comp.layers {
            for clip in layer.clips.iter().flatten() {
                let _ = self.bank.ensure(&clip.source);
            }
        }
        // Reinicia los vídeos activos al nuevo tamaño.
        let now = Instant::now();
        for index in 0..self.runtime.active.len() {
            if let Some(column) = self.runtime.active[index] {
                let _ = engine::activate(
                    &self.comp,
                    &mut self.runtime,
                    &mut self.bank,
                    index,
                    column,
                    now,
                );
            }
        }
        self.needs_render = true;
        self.mark_status(crate::trf!("Resolución de trabajo: {}×{}", size.0, size.1));
    }

    /// Cambia los fotogramas objetivo y guarda la preferencia.
    pub(crate) fn set_target_fps(&mut self, fps: f32) {
        self.target_fps = fps.clamp(24.0, 120.0);
        self.save_settings();
    }

    /// Instancia mínima para pruebas; nunca escribe ajustes en disco.
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        let mut app = Self::with_composition(
            Composition::empty(t("pruebas")),
            None,
            String::new(),
            Settings::default(),
        );
        app.persist_settings = false;
        app
    }

    pub(crate) fn save_settings(&self) {
        if !self.persist_settings {
            return;
        }
        Settings {
            work_size: [self.work_size.0, self.work_size.1],
            target_fps: self.target_fps,
            midi_port: self.midi_port.clone(),
            osc_port: self.osc_port,
            osc_enabled: self.osc_enabled,
            dmx_target: self.dmx_target.clone(),
            dmx_universe: self.dmx_universe,
            dmx_enabled: self.dmx_enabled,
            midi_bindings: self.midi_bindings.clone(),
            record_dir: self.record_dir.clone(),
            auto_dxv: self.auto_dxv,
            dxv_height: self.converter.max_height,
            language: Some(self.language),
            ui: self.ui_prefs.clone(),
        }
        .save();
    }

    /// Cambia el idioma de la interfaz y lo persiste.
    pub(crate) fn set_language(&mut self, lang: Language) {
        if self.language == lang {
            return;
        }
        self.language = lang;
        crate::i18n::set_language(lang);
        self.needs_render = true;
        self.save_settings();
    }

    /// Cambia de disposición y recuerda la elección.
    pub(crate) fn set_workspace(&mut self, workspace: Workspace) {
        if self.ui_prefs.workspace == workspace {
            return;
        }
        self.close_omnibox();
        self.ui_prefs.workspace = workspace;
        if workspace == Workspace::Free {
            // Fuerza un recorte del mosaico con el área útil del próximo frame.
            self.free_area = Rect::NOTHING;
        }
        self.needs_render = true;
        self.mark_status(crate::trf!("Espacio: {}", t(workspace.label())));
        self.save_settings();
    }

    /// Pliega o despliega la barra superior.
    pub(crate) fn set_top_bar_collapsed(&mut self, collapsed: bool) {
        if self.ui_prefs.top_bar_collapsed == collapsed {
            return;
        }
        self.ui_prefs.top_bar_collapsed = collapsed;
        self.save_settings();
    }

    /// Abre o cierra un panel del espacio activo.
    pub(crate) fn set_panel_open(&mut self, block: Block, open: bool) {
        if self.ui_prefs.workspace == Workspace::Free {
            self.ui_prefs.free.set_open(block, open);
        } else {
            self.ui_prefs.active_state_mut().set_open(block, open);
        }
        self.save_settings();
    }

    /// Muestra u oculta los monitores del espacio activo.
    pub(crate) fn set_monitors(&mut self, visible: bool) {
        self.set_panel_open(Block::Monitors, visible);
    }

    /// Recoloca todos los bloques de Libre en mosaico, conservando cuáles están
    /// abiertos.
    pub(crate) fn tile_free(&mut self, screen: Rect) {
        let mut layout = FreeLayout::tiled(screen);
        for block in Block::ALL {
            layout.set_open(block, self.ui_prefs.free.is_open(block));
        }
        self.ui_prefs.free = layout;
        self.free_area = screen;
        // egui recuerda posición y tamaño por Id: sin forzarlo en el próximo
        // fotograma, `default_pos`/`default_size` no recolocarían nada.
        self.free_force_layout = true;
        self.save_settings();
    }

    /// Vuelve al mosaico nominal de Libre y abre todos los bloques.
    pub(crate) fn reset_free(&mut self, screen: Rect) {
        self.ui_prefs.free = FreeLayout::tiled(screen);
        self.free_area = screen;
        self.free_force_layout = true;
        self.save_settings();
    }

    /// Recorta buffers de salida que ya no corresponden a ninguna salida.
    fn trim_outputs(&mut self) {
        let count = self.comp.outputs.len();
        if self.canvases.len() > count {
            self.canvases.truncate(count);
        }
        if self.out_tex.len() > count {
            self.out_tex.truncate(count);
        }
    }

    fn sync_audio(&mut self) {
        let playing = self.transport.is_playing();
        let mut params = Vec::new();
        for (index, active) in self.runtime.active.iter().enumerate() {
            let Some(column) = active else { continue };
            let Some(layer) = self.comp.layers.get(index) else {
                continue;
            };
            let Some(clip) = layer.clips.get(*column).and_then(Option::as_ref) else {
                continue;
            };
            if matches!(clip.source, MediaSource::Audio(_)) {
                let volume = (layer.opacity
                    * self.comp.master_opacity
                    * engine::crossfader_factor(layer.crossfade, self.comp.crossfader))
                .clamp(0.0, 1.0);
                params.push((index, volume, clip.speed));
            }
        }
        self.bank.sync_audio(playing, &params);
    }

    fn render_if_due(&mut self, ctx: &egui::Context, now: Instant) {
        let force = self.needs_render || self.recorder.is_recording();
        let interval = Duration::from_secs_f32(1.0 / self.target_fps.max(1.0));
        if !force {
            if !self.is_animating() {
                return;
            }
            if now.duration_since(self.last_render) < interval {
                return;
            }
        }
        if !self.any_active() && !force {
            return;
        }

        self.last_render = now;
        self.needs_render = false;

        let beat = self.transport.beat_at(now);

        // La GPU compone siempre que esté disponible. La ruta de CPU solo se
        // ejecuta cuando hace falta el píxel en memoria: grabación, mapeo de
        // salidas, o si no hay GPU utilizable.
        let need_cpu = self.tab == Tab::Output
            || !self.open_outputs.is_empty()
            || self.recorder.is_recording()
            || self.gpu.is_none();
        self.bank.set_keep_rgba(need_cpu);
        if need_cpu {
            self.bank.ensure_video_rgba();
        }
        let layers =
            engine::prepare_layers(&self.comp, &self.runtime, &self.bank, now, beat, need_cpu);

        if let Some(gpu) = self.gpu.as_mut() {
            gpu.compose(&layers, self.blackout, self.work_size);
        }

        if need_cpu {
            engine::compose_prepared(&layers, &mut self.frame);
            if self.blackout {
                self.frame.fill([0, 0, 0, 255]);
            }

            if self.tab == Tab::Output
                || !self.open_outputs.is_empty()
                || self.recorder.is_recording()
            {
                engine::render_outputs(&self.comp, &self.frame, &mut self.canvases);
            }
            self.trim_outputs();

            if self.recorder.is_recording() {
                let frame = self.canvases.first().unwrap_or(&self.frame);
                if let Err(err) = self.recorder.push(frame) {
                    log::warn!("{err}");
                    self.mark_status(err);
                    self.recorder.stop();
                }
            }

            upload_frame(ctx, &mut self.frame_tex, t("composicion"), &self.frame);
            for index in 0..self.canvases.len() {
                let name = crate::trf!("salida-{index}");
                let canvas = &self.canvases[index];
                while self.out_tex.len() <= index {
                    self.out_tex.push(None);
                }
                upload_frame(ctx, &mut self.out_tex[index], &name, canvas);
            }
        }

        self.fps_counter += 1;
        let elapsed = now.duration_since(self.fps_started).as_secs_f32();
        if elapsed >= 0.5 {
            self.fps = self.fps_counter as f32 / elapsed;
            self.fps_counter = 0;
            self.fps_started = now;
        }
    }

    /// Identificador de la textura de composición: GPU si está activa.
    #[must_use]
    pub(crate) fn frame_id(&self) -> Option<egui::TextureId> {
        match &self.gpu {
            Some(gpu) => Some(gpu.texture_id()),
            None => self.frame_tex.as_ref().map(TextureHandle::id),
        }
    }

    /// Textura viva del preview: fotograma de la capa activa si el origen ya
    /// suena en ella, o del stream independiente en caso contrario.
    ///
    /// Reutiliza `preview_tex` mientras la clave `preview:<cache_key>` no
    /// cambia. `None` si aún no hay fotograma (la UI dibuja la miniatura).
    pub(crate) fn preview_id(&mut self, ctx: &egui::Context) -> Option<egui::TextureId> {
        let source = self.preview_source()?;
        let seq = match self.preview_active_layer(&source) {
            Some(layer) => {
                let _ = layer;
                self.bank.frames_delivered()
            }
            None => self.bank.preview_frame_seq(),
        };
        let frame = match self.preview_active_layer(&source) {
            Some(layer) => self.bank.video_frame(layer),
            None => self.bank.preview_frame(),
        }?;
        if frame.width == 0 || frame.height == 0 {
            return None;
        }
        let key = crate::trf!("preview:{}", source.cache_key());
        if let Some((cached_key, cached_seq, texture)) = &mut self.preview_tex
            && *cached_key == key
        {
            // Solo se convierte y sube la textura cuando llega un fotograma
            // nuevo; evita copiar el RGBA en cada repintado de la UI.
            if *cached_seq != seq {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width as usize, frame.height as usize],
                    &frame.data,
                );
                texture.set(image, TextureOptions::LINEAR);
                *cached_seq = seq;
            }
            return Some(texture.id());
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [frame.width as usize, frame.height as usize],
            &frame.data,
        );
        let texture = ctx.load_texture(&key, image, TextureOptions::LINEAR);
        let id = texture.id();
        self.preview_tex = Some((key, seq, texture));
        Some(id)
    }

    /// Textura de miniatura para un origen (se crea una vez).
    pub(crate) fn thumb_id(
        &mut self,
        ctx: &egui::Context,
        source: &MediaSource,
    ) -> Option<egui::TextureId> {
        let key = source.cache_key();
        if let Some(tex) = self.thumb_tex.get(&key) {
            return Some(tex.id());
        }
        if let MediaSource::Video(path) = source {
            // El fotograma de vídeo lo extrae y cachea el navegador en segundo
            // plano; sin este atajo las celdas nunca lo verían.
            return self.fs_browser.thumb(ctx, path, true);
        }
        if self.thumb_failed.contains(&key) {
            return None;
        }
        let frame = self.bank.thumb(source)?;
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [frame.width as usize, frame.height as usize],
            &frame.data,
        );
        let tex = ctx.load_texture(crate::trf!("mini-{key}"), image, TextureOptions::LINEAR);
        let id = tex.id();
        self.thumb_tex.insert(key.clone(), tex);
        if matches!(source, MediaSource::Video(_)) {
            // El primer frame puede no haber llegado aún: se reintenta luego.
            self.thumb_failed.remove(&key);
        }
        Some(id)
    }

    fn maybe_autosave(&mut self, now: Instant) {
        if !self.dirty || now.duration_since(self.last_autosave) < Duration::from_secs(20) {
            return;
        }
        self.last_autosave = now;
        if let Err(err) = project_format::save_autosave(&self.comp) {
            log::warn!("autosave fallido: {err}");
        } else {
            log::debug!("autosave guardado");
        }
    }
}

fn upload_frame(ctx: &egui::Context, slot: &mut Option<TextureHandle>, name: &str, frame: &Frame) {
    if frame.width == 0 || frame.height == 0 {
        return;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [frame.width as usize, frame.height as usize],
        &frame.data,
    );
    match slot {
        Some(texture) => texture.set(image, TextureOptions::LINEAR),
        None => *slot = Some(ctx.load_texture(name, image, TextureOptions::LINEAR)),
    }
}

fn recording_file_name() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    let (year, month, day) = civil_date(secs.div_euclid(86_400));
    let seconds_of_day = secs.rem_euclid(86_400);
    let hour = seconds_of_day / 3600;
    let minute = seconds_of_day % 3600 / 60;
    let second = seconds_of_day % 60;
    crate::trf!("osvj-{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}.mp4")
}

/// Fecha civil (año, mes, día) a partir de días desde 1970-01-01.
fn civil_date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

fn sanitize_file_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    out = out.trim().to_owned();
    if out.is_empty() {
        out = t("osvj").to_owned();
    }
    out
}

/// Indica si un archivo es un `.mov` DXV3 que se puede reproducir.
fn is_usable_dxv(path: &Path) -> bool {
    path.is_file()
        && path.metadata().map(|m| m.len() > 0).unwrap_or(false)
        && dxv::MovVideo::open(path).is_ok_and(|video| video.is_dxv())
}

/// Ruta del `.mov` DXV3 cacheado para un vídeo de origen.
///
/// El nombre incluye un hash de la ruta y de la fecha de modificación para que
/// dos vídeos con el mismo nombre no choquen y para invalidar la caché si el
/// original cambia.
fn converted_path(input: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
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
    let stem = input
        .file_stem()
        .map(|s| sanitize_file_name(&s.to_string_lossy()))
        .unwrap_or_else(|| "video".to_owned());
    data_dir()
        .join(t("dxv"))
        .join(crate::trf!("{stem}-{hash:016x}.mov"))
}

impl eframe::App for OsvjApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        let now = Instant::now();
        self.bank.tick_videos();
        self.update_video_stats(now);
        self.converter
            .set_idle(!self.transport.is_playing() && !self.recorder.is_recording());
        self.sweep_dxv(now);
        self.sync_audio();
        self.sync_transport();
        self.poll_controllers();
        self.handle_shortcuts(ctx);
        self.handle_dropped_files(ctx);

        if let Some(outcome) = self.converter.poll() {
            self.pending_dxv.remove(&outcome.input);
            match outcome.result {
                Ok(text) => {
                    if outcome.auto {
                        // Importación automática: el vídeo original se sustituye
                        // por el .mov DXV3 para que se reproduzca en la GPU.
                        self.dxv_checked.insert(outcome.output.clone(), true);
                        log::info!("DXV3: {text}");
                        self.replace_video_source(&outcome.input, &outcome.output);
                        self.mark_status(crate::trf!(
                            "«{}» optimizado a DXV3 · {text}",
                            outcome
                                .input
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        ));
                    } else if let Some(source) = media_library::classify_path(&outcome.output) {
                        // Conversión manual: deja el .mov en la biblioteca para
                        // que el usuario solo tenga que arrastrarlo a una celda.
                        let index = self.comp.add_media(source.clone());
                        let _ = self.bank.ensure(&source);
                        self.selected_media = Some(index);
                        self.dirty = true;
                        self.mark_status(crate::trf!("{text} · añadido a la biblioteca"));
                    } else {
                        self.mark_status(text);
                    }
                    self.needs_render = true;
                }
                Err(err) => {
                    if outcome.auto {
                        self.dxv_failed.insert(outcome.input.clone());
                        log::warn!(
                            "DXV3: fallo convirtiendo {}: {err}",
                            outcome
                                .input
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        );
                        self.mark_status(crate::trf!("No se pudo optimizar a DXV3: {err}"));
                    } else {
                        log::warn!("DXV3: conversión manual fallida: {err}");
                        self.mark_status(crate::trf!("Conversión DXV3: {err}"));
                    }
                }
            }
        }

        if self.transport.is_playing() {
            let errors = engine::fire_due(
                &self.comp,
                &self.transport,
                &mut self.runtime,
                &mut self.bank,
                now,
            );
            if let Some(err) = errors.first() {
                self.mark_status(crate::trf!("Error al disparar: {err}"));
            }
        } else if self.runtime.has_pending() {
            // El transporte está en pausa: los disparos en cola entran ya en
            // lugar de desaparecer silenciosamente.
            let errors =
                engine::fire_pending_now(&self.comp, &mut self.runtime, &mut self.bank, now);
            if let Some(err) = errors.first() {
                self.mark_status(crate::trf!("Error al disparar: {err}"));
            }
            self.needs_render = true;
        }

        if let Some((column, error)) = engine::tick_autopilot(
            &self.comp,
            &self.transport,
            &mut self.runtime,
            &mut self.bank,
            now,
        ) {
            if let Some(err) = error {
                self.mark_status(crate::trf!("Piloto automático: {err}"));
            } else {
                self.mark_status(crate::trf!("Piloto automático · columna {}", column + 1));
            }
            self.needs_render = true;
        }

        let before = self.comp.clone();
        self.render_if_due(ctx, now);
        ui::draw(self, ui);
        if self.comp != before {
            self.dirty = true;
            self.needs_render = true;
        }
        self.update_dmx();

        self.maybe_autosave(now);

        let live_control = self.osc.running()
            || self.midi_port.is_some()
            || self.dmx_enabled
            || self.recorder.is_recording();
        if self.is_animating() || self.runtime.has_pending() {
            // La composición animada marca el ritmo: no pedir más fotogramas
            // de los que el usuario ha fijado como objetivo.
            let fps = self.target_fps.max(1.0);
            let frame_time = Duration::from_secs_f32((1.0 / fps).clamp(0.004, 0.1));
            ctx.request_repaint_after(frame_time);
        } else if self.converter.running {
            // Progreso de conversión: basta con unas pocas actualizaciones por segundo.
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.bank.preview_animating() {
            // La previa independiente se decodifica a 30 fps.
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.transport.is_playing() || live_control {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.needs_render {
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self) {
        self.recorder.stop();
        let _ = project_format::save_autosave(&self.comp);
        self.fs_browser.cancel();
        let _ = self.bank.set_preview(None);
        self.save_settings();
        self.bank.stop_all_videos();
    }
}

/// Ruta de datos visibles para el usuario.
#[must_use]
pub fn data_dir() -> PathBuf {
    diagnostics::data_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_prefers_the_omnibox() {
        assert_eq!(escape_action(true, false, true), EscapeAction::CloseOmnibox);
        assert_eq!(escape_action(false, false, true), EscapeAction::ClearSearch);
        assert_eq!(escape_action(false, true, true), EscapeAction::CloseWindows);
        assert_eq!(escape_action(false, true, false), EscapeAction::StopAll);
    }

    #[test]
    fn omnibox_shortcut_needs_command() {
        assert!(is_omnibox_shortcut(true, egui::Key::K));
        assert!(is_omnibox_shortcut(true, egui::Key::F));
        assert!(!is_omnibox_shortcut(false, egui::Key::K));
    }

    #[test]
    fn dxv_default_height_is_720() {
        assert_eq!(default_dxv_height(), 720);
    }

    #[test]
    fn settings_without_dxv_fields_default_to_720() {
        let settings: Settings = serde_json::from_str(t("{}")).expect("ajustes por defecto");
        assert_eq!(settings.dxv_height, 720);
        assert!(!settings.auto_dxv);
    }

    #[test]
    fn settings_json_is_flat_and_defaults_to_classic() {
        let json = r#"{"workspace":"mixer","top_bar_collapsed":true,"free_blocks":[]}"#;
        let settings: Settings = serde_json::from_str(json).expect("ajustes planos");
        assert_eq!(settings.ui.workspace, Workspace::Mixer);
        assert!(settings.ui.top_bar_collapsed);
        let value = serde_json::to_value(Settings::default()).expect("serializar");
        assert_eq!(value[t("workspace")], "classic");
    }

    #[test]
    fn for_test_never_writes_settings() {
        let app = OsvjApp::for_test();
        assert!(!app.persist_settings);
    }

    #[test]
    fn set_workspace_keeps_separate_visibility() {
        let mut app = OsvjApp::for_test();
        app.set_workspace(Workspace::Mixer);
        app.ui_prefs.active_state_mut().grid = false;
        app.set_workspace(Workspace::Classic);
        assert!(app.ui_prefs.active_state().grid);
        app.set_workspace(Workspace::Mixer);
        assert!(!app.ui_prefs.active_state().grid);
    }

    #[test]
    fn set_monitors_targets_the_active_workspace() {
        let mut app = OsvjApp::for_test();
        app.set_monitors(false);
        assert!(!app.ui_prefs.active_state().monitors);
        app.set_workspace(Workspace::Tabs);
        assert!(app.ui_prefs.active_state().monitors);
        app.set_workspace(Workspace::Classic);
        assert!(!app.ui_prefs.active_state().monitors);
    }

    #[test]
    fn reset_free_tiles_and_opens_everything() {
        let mut app = OsvjApp::for_test();
        let screen = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
        app.ui_prefs.free.set_open(Block::Grid, false);
        app.reset_free(screen);
        for block in Block::ALL {
            assert!(app.ui_prefs.free.is_open(block));
            let rect = app.ui_prefs.free.rect(block).expect("bloque en el mosaico");
            assert!(
                screen.contains_rect(rect),
                "{block:?} dentro de la pantalla"
            );
        }
    }

    #[test]
    fn tile_free_keeps_closed_blocks_closed() {
        let mut app = OsvjApp::for_test();
        let screen = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
        app.ui_prefs.free.set_open(Block::Layers, false);
        app.tile_free(screen);
        assert!(!app.ui_prefs.free.is_open(Block::Layers));
        assert!(app.ui_prefs.free.is_open(Block::Grid));
    }

    #[test]
    fn top_bar_collapse_updates_prefs() {
        let mut app = OsvjApp::for_test();
        assert!(!app.ui_prefs.top_bar_collapsed);
        app.set_top_bar_collapsed(true);
        assert!(app.ui_prefs.top_bar_collapsed);
        app.set_top_bar_collapsed(false);
        assert!(!app.ui_prefs.top_bar_collapsed);
    }

    #[test]
    fn panel_visibility_survives_workspace_changes() {
        let mut app = OsvjApp::for_test();
        app.set_panel_open(Block::Layers, false);
        app.set_workspace(Workspace::Free);
        assert!(app.ui_prefs.free.is_open(Block::Layers));
        app.set_panel_open(Block::Layers, false);
        assert!(!app.ui_prefs.free.is_open(Block::Layers));
        app.set_workspace(Workspace::Classic);
        assert!(!app.ui_prefs.active_state().layers);
    }

    #[test]
    fn selecting_browser_source_sets_preview_target() {
        let mut app = OsvjApp::for_test();
        app.preview_target = PreviewTarget::Cell;
        app.selected_cell = Some((0, 0));
        app.select_browser_source(Some(MediaSource::Image(t("C:/x.png").into())));
        assert_eq!(app.preview_target, PreviewTarget::Browser);
        assert!(app.selected_browser.is_some());
        assert_eq!(
            app.selected_cell,
            Some((0, 0)),
            "el navegador no toca la celda seleccionada"
        );
        app.select_browser_source(None);
        assert!(app.selected_browser.is_none());
        assert_eq!(app.preview_target, PreviewTarget::Browser);
        assert_eq!(app.selected_cell, Some((0, 0)));
    }

    #[test]
    fn selecting_builtin_sets_generator_and_clears_media() {
        let mut app = OsvjApp::for_test();
        app.comp.add_media(MediaSource::Image(t("C:/x.png").into()));
        app.selected_media = Some(0);
        let kind = project_model::BuiltinVisual::all()[1];
        app.select_browser_source(Some(MediaSource::Builtin(kind)));
        assert_eq!(app.selected_generator, Some(1));
        assert!(app.selected_media.is_none());
    }

    #[test]
    fn importing_unreadable_media_reports_the_failure() {
        let mut app = OsvjApp::for_test();
        let source = MediaSource::Image(t("C:/no-existe-osvj.png").into());
        app.import_browser_source(source.clone());
        assert_eq!(app.selected_browser, Some(source));
        assert!(
            app.status.contains(t("No se pudo cargar")),
            "el error de carga debe verse, no perderse: {}",
            app.status
        );
    }

    #[test]
    fn preview_source_follows_last_selection() {
        let mut app = OsvjApp::for_test();
        assert!(app.preview_source().is_none());
        app.select_browser_source(Some(MediaSource::Image(t("C:/x.png").into())));
        assert!(app.preview_source().is_some());
        app.select_browser_source(None);
        assert!(app.preview_source().is_none());
        app.preview_target = PreviewTarget::Cell;
        app.selected_cell = Some((0, 0));
        assert!(app.preview_source().is_none());
    }

    #[test]
    fn sync_preview_stops_when_hidden() {
        let mut app = OsvjApp::for_test();
        app.select_browser_source(Some(MediaSource::Image(t("C:/x.png").into())));
        app.sync_preview(true);
        assert!(app.bank.preview_source_key().is_some());
        app.sync_preview(false);
        assert!(app.bank.preview_source_key().is_none());
    }

    #[test]
    fn drop_browser_source_places_without_triggering() {
        let mut app = OsvjApp::for_test();
        let active_before = app.runtime.active.clone();
        app.apply_drop_to_cell(
            DndPayload::Browser(MediaSource::Image(t("C:/nueva.png").into())),
            (0, 2),
        );
        assert!(app.comp.clip(0, 2).is_some());
        assert_eq!(
            app.comp.clip(0, 2).map(|clip| clip.source.clone()),
            Some(MediaSource::Image(t("C:/nueva.png").into()))
        );
        assert_eq!(app.runtime.active, active_before);
        assert!(app.runtime.pending.is_empty());
    }

    #[test]
    fn drop_outside_grid_does_nothing() {
        let mut comp = Composition::demo();
        let payload = DndPayload::Browser(MediaSource::Image(t("C:/nueva.png").into()));
        assert!(!apply_drop(&mut comp, &payload, (99, 99)));
    }

    #[test]
    fn drop_on_same_cell_does_nothing() {
        let mut comp = Composition::demo();
        let payload = DndPayload::GridClip {
            layer: 0,
            column: 0,
        };
        assert!(!apply_drop(&mut comp, &payload, (0, 0)));
    }

    #[test]
    fn drop_on_active_cell_clears_its_layer() {
        let mut app = OsvjApp::for_test();
        app.runtime.active[0] = Some(2);
        app.apply_drop_to_cell(
            DndPayload::Browser(MediaSource::Image(t("C:/nueva.png").into())),
            (0, 2),
        );
        assert_eq!(
            app.runtime.active[0], None,
            "la capa activa se detiene al soltar"
        );
        assert!(app.comp.clip(0, 2).is_some());
    }

    #[test]
    fn swap_dropping_active_cell_clears_affected_layers() {
        let mut app = OsvjApp::for_test();
        app.comp.set_clip(
            0,
            0,
            Some(Clip::new(MediaSource::Builtin(
                project_model::BuiltinVisual::Plasma,
            ))),
        );
        app.comp.set_clip(
            1,
            1,
            Some(Clip::new(MediaSource::Builtin(
                project_model::BuiltinVisual::Rings,
            ))),
        );
        app.runtime.active[0] = Some(0);
        app.runtime.active[1] = Some(1);
        app.apply_drop_to_cell(
            DndPayload::GridClip {
                layer: 0,
                column: 0,
            },
            (1, 1),
        );
        assert_eq!(
            app.comp.clip(1, 1).map(|c| c.source.clone()),
            Some(MediaSource::Builtin(project_model::BuiltinVisual::Plasma))
        );
        assert_eq!(app.runtime.active[0], None);
        assert_eq!(app.runtime.active[1], None);
    }

    #[test]
    fn import_paths_does_not_overwrite_selected_cell() {
        let mut app = OsvjApp::for_test();
        let before = app.comp.clip(0, 0).map(|c| c.name.clone());
        app.import_paths(vec![PathBuf::from(t("C:/no-existe-osvj.png"))]);
        assert_eq!(app.comp.clip(0, 0).map(|c| c.name.clone()), before);
        assert!(
            app.comp
                .media
                .iter()
                .any(|m| m.source == MediaSource::Image(t("C:/no-existe-osvj.png").into()))
        );
        assert!(app.selected_browser.is_some());
    }

    #[test]
    fn empty_composition_has_no_cells() {
        let mut app = OsvjApp::for_test();
        app.comp.layers.clear();
        app.selected_cell = None;
        assert!(app.cell_at(egui::pos2(10.0, 10.0)).is_none());
    }

    #[test]
    fn cell_at_finds_registered_cell() {
        let mut app = OsvjApp::for_test();
        app.cell_rects = vec![(
            (0, 1),
            Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 100.0)),
        )];
        assert_eq!(app.cell_at(egui::pos2(50.0, 50.0)), Some((0, 1)));
        assert!(app.cell_at(egui::pos2(150.0, 50.0)).is_none());
    }

    #[test]
    fn importing_existing_media_does_not_mark_dirty() {
        let mut app = OsvjApp::for_test();
        let source = MediaSource::Image(t("C:/no-existe-osvj.png").into());
        app.import_browser_source(source.clone());
        assert_eq!(app.selected_browser, Some(source.clone()));
        assert!(app.comp.media.iter().any(|m| m.source == source));
        assert!(app.dirty, "la primera importación sí ensucia el proyecto");
        app.dirty = false;
        app.import_browser_source(source);
        assert!(!app.dirty, "reimportar no cambia el proyecto");
    }
}
