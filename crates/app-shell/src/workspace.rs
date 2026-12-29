//! Espacios de trabajo: qué paneles se ven y dónde.
//!
//! El modulo describe la disposición lógica de la interfaz (navegador,
//! monitores, rejilla, capas y recursos) y guarda las preferencias del usuario
//! junto al resto de ajustes. No dibuja nada: la UI en [`crate::ui`] consulta
//! este modelo cada fotograma.

use crate::i18n::t;
use eframe::egui::{Rect, pos2, vec2};
use std::path::PathBuf;

/// Disposición general de la ventana.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum Workspace {
    /// Disposición histórica: navegador a la izquierda, capas abajo.
    #[default]
    Classic,
    /// Seis columnas de disparo con monitores grandes a la derecha.
    Mixer,
    /// Pestañas centrales con la rejilla en primer plano.
    Tabs,
    /// Bloques flotantes colocables por el usuario.
    Free,
}

impl Workspace {
    /// Todas las disposiciones, en orden de presentación.
    pub const ALL: [Self; 4] = [Self::Classic, Self::Mixer, Self::Tabs, Self::Free];

    /// Etiqueta para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => t("Clásico"),
            Self::Mixer => t("Mezclador"),
            Self::Tabs => t("Pestañas"),
            Self::Free => t("Libre"),
        }
    }
}

/// Panel de la interfaz que puede estar abierto o cerrado.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    /// Navegador de medios y equipo.
    #[default]
    Browser,
    /// Monitores de previsualización y salida.
    Monitors,
    /// Rejilla de clips.
    Grid,
    /// Barra de capas.
    Layers,
    /// Barra de recursos del equipo.
    Resources,
}

impl Block {
    /// Todos los bloques, en orden de presentación.
    pub const ALL: [Self; 5] = [
        Self::Browser,
        Self::Monitors,
        Self::Grid,
        Self::Layers,
        Self::Resources,
    ];

    /// Etiqueta para la interfaz.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Browser => t("Navegador"),
            Self::Monitors => t("Monitores"),
            Self::Grid => t("Rejilla"),
            Self::Layers => t("Capas"),
            Self::Resources => t("Recursos"),
        }
    }
}

/// Pestaña del navegador lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrowserTab {
    /// Dispositivos y fuentes del equipo.
    #[serde(rename = "equipo")]
    #[default]
    Equipment,
    /// Biblioteca de medios del proyecto.
    #[serde(rename = "biblioteca")]
    Media,
    /// Visuales generados por el programa.
    #[serde(rename = "generadores")]
    Generators,
}

/// Pestaña del dock inferior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DockTab {
    /// Rejilla de clips.
    #[default]
    Grid,
    /// Barra de capas.
    Layers,
    /// Barra de recursos.
    Resources,
}

/// Alcance de la búsqueda del omnibox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SearchScope {
    /// Solo la carpeta actual del navegador.
    #[default]
    Folder,
    /// Todo el equipo (búsqueda en segundo plano).
    Equipment,
}

/// Máximo de carpetas recientes que se conservan.
pub const MAX_RECENT: usize = 8;

fn default_true() -> bool {
    true
}

fn default_browser_w() -> f32 {
    286.0
}

fn default_grid_h() -> f32 {
    300.0
}

fn default_layers_h() -> f32 {
    168.0
}

fn default_layers_w() -> f32 {
    320.0
}

fn default_dock_h() -> f32 {
    300.0
}

fn default_block_w() -> f32 {
    300.0
}

fn default_block_h() -> f32 {
    200.0
}

/// Visibilidad y tamaños de los paneles de una disposición concreta.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceState {
    /// Navegador lateral visible.
    #[serde(default = "default_true")]
    pub browser: bool,
    /// Monitores visibles.
    #[serde(default = "default_true")]
    pub monitors: bool,
    /// Rejilla de clips visible.
    #[serde(default = "default_true")]
    pub grid: bool,
    /// Barra de capas visible.
    #[serde(default = "default_true")]
    pub layers: bool,
    /// Barra de estado y recursos visible.
    #[serde(default = "default_true")]
    pub footer: bool,
    /// Ancho del navegador en píxeles lógicos.
    #[serde(default = "default_browser_w")]
    pub browser_w: f32,
    /// Alto de la rejilla en píxeles lógicos.
    #[serde(default = "default_grid_h")]
    pub grid_h: f32,
    /// Alto de la barra de capas.
    #[serde(default = "default_layers_h")]
    pub layers_h: f32,
    /// Ancho de la barra de capas.
    #[serde(default = "default_layers_w")]
    pub layers_w: f32,
    /// Alto del dock inferior.
    #[serde(default = "default_dock_h")]
    pub dock_h: f32,
    /// Pestaña activa del navegador.
    #[serde(default)]
    pub browser_tab: BrowserTab,
    /// Pestaña activa del dock inferior.
    #[serde(default, rename = "bottom_tab")]
    pub dock_tab: DockTab,
}

impl WorkspaceState {
    /// Indica si un bloque está visible en esta disposición.
    #[must_use]
    pub fn is_open(&self, block: Block) -> bool {
        match block {
            Block::Browser => self.browser,
            Block::Monitors => self.monitors,
            Block::Grid => self.grid,
            Block::Layers => self.layers,
            Block::Resources => self.footer,
        }
    }

    /// Muestra u oculta un bloque en esta disposición.
    pub fn set_open(&mut self, block: Block, open: bool) {
        match block {
            Block::Browser => self.browser = open,
            Block::Monitors => self.monitors = open,
            Block::Grid => self.grid = open,
            Block::Layers => self.layers = open,
            Block::Resources => self.footer = open,
        }
    }
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            browser: true,
            monitors: true,
            grid: true,
            layers: true,
            footer: true,
            browser_w: default_browser_w(),
            grid_h: default_grid_h(),
            layers_h: default_layers_h(),
            layers_w: default_layers_w(),
            dock_h: default_dock_h(),
            browser_tab: BrowserTab::Equipment,
            dock_tab: DockTab::Grid,
        }
    }
}

/// Posición y tamaño de un bloque en la disposición libre.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FreeBlock {
    /// Qué panel representa.
    pub block: Block,
    /// Si el panel se muestra.
    #[serde(default = "default_true")]
    pub open: bool,
    /// Coordenada horizontal de la esquina superior izquierda.
    #[serde(default)]
    pub x: f32,
    /// Coordenada vertical de la esquina superior izquierda.
    #[serde(default)]
    pub y: f32,
    /// Ancho del panel.
    #[serde(default = "default_block_w")]
    pub w: f32,
    /// Alto del panel.
    #[serde(default = "default_block_h")]
    pub h: f32,
}

/// Mosaico de bloques flotantes de la disposición libre.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct FreeLayout {
    /// Bloques guardados; el orden no importa.
    pub blocks: Vec<FreeBlock>,
}

impl Default for FreeLayout {
    fn default() -> Self {
        Self::tiled(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0)))
    }
}

impl FreeLayout {
    /// Mosaico nominal que reparte todos los bloques en tres columnas.
    ///
    /// El navegador ocupa la izquierda; la columna central lleva los monitores
    /// arriba y la rejilla abajo; la derecha lleva capas arriba y recursos
    /// abajo. Con 8 px de separación ningún bloque se solapa a 1280×720.
    #[must_use]
    pub fn tiled(screen: Rect) -> Self {
        const GAP: f32 = 8.0;
        let width = screen.width().max(0.0);
        let height = screen.height().max(0.0);

        let left_w = 300.0_f32.min(width);
        let rest_w = (width - left_w - GAP).max(0.0);
        let center_w = rest_w * 0.62;
        let right_w = (rest_w - center_w - GAP).max(0.0);
        let center_h = (height - GAP).max(0.0);

        let left_x = screen.left();
        let center_x = left_x + left_w + GAP;
        let right_x = center_x + center_w + GAP;

        let top_h = center_h * 0.55;
        let bottom_h = (center_h - top_h).max(0.0);
        let layers_h = (height - GAP).max(0.0) * 0.6;
        let resources_h = ((height - GAP).max(0.0) - layers_h).max(0.0);

        let supports = [
            Rect::from_min_size(pos2(left_x, screen.top()), vec2(left_w, height)),
            Rect::from_min_size(pos2(center_x, screen.top()), vec2(center_w, top_h)),
            Rect::from_min_size(
                pos2(center_x, screen.top() + top_h + GAP),
                vec2(center_w, bottom_h),
            ),
            Rect::from_min_size(pos2(right_x, screen.top()), vec2(right_w, layers_h)),
            Rect::from_min_size(
                pos2(right_x, screen.top() + layers_h + GAP),
                vec2(right_w, resources_h),
            ),
        ];

        Self {
            blocks: Block::ALL
                .iter()
                .zip(supports)
                .map(|(block, rect)| FreeBlock {
                    block: *block,
                    open: true,
                    x: rect.min.x,
                    y: rect.min.y,
                    w: rect.width(),
                    h: rect.height(),
                })
                .collect(),
        }
    }

    /// Rectángulo actual de un bloque, si existe.
    #[must_use]
    pub fn rect(&self, block: Block) -> Option<Rect> {
        self.blocks
            .iter()
            .find(|entry| entry.block == block)
            .map(|entry| Rect::from_min_size(pos2(entry.x, entry.y), vec2(entry.w, entry.h)))
    }

    /// Mueve o redimensiona un bloque; lo crea si aún no existe.
    pub fn set_rect(&mut self, block: Block, rect: Rect) {
        let values = (rect.min.x, rect.min.y, rect.width(), rect.height());
        if let Some(entry) = self.blocks.iter_mut().find(|entry| entry.block == block) {
            entry.x = values.0;
            entry.y = values.1;
            entry.w = values.2;
            entry.h = values.3;
        } else {
            self.blocks.push(FreeBlock {
                block,
                open: true,
                x: values.0,
                y: values.1,
                w: values.2,
                h: values.3,
            });
        }
    }

    /// Igual que [`Self::set_rect`], expuesto para guardar el arrastre final.
    pub fn save_rect(&mut self, block: Block, rect: Rect) {
        self.set_rect(block, rect);
    }

    /// Indica si un bloque existe y está abierto.
    #[must_use]
    pub fn is_open(&self, block: Block) -> bool {
        self.blocks
            .iter()
            .any(|entry| entry.block == block && entry.open)
    }

    /// Abre o cierra un bloque; si no existe, lo crea en su sitio del mosaico.
    pub fn set_open(&mut self, block: Block, open: bool) {
        if let Some(entry) = self.blocks.iter_mut().find(|entry| entry.block == block) {
            entry.open = open;
            return;
        }
        let nominal = Self::tiled(nominal_screen());
        let rect = nominal.rect(block).unwrap_or_else(nominal_screen);
        self.blocks.push(FreeBlock {
            block,
            open,
            x: rect.min.x,
            y: rect.min.y,
            w: rect.width(),
            h: rect.height(),
        });
    }

    /// Añade los bloques ausentes y encierra todos los rectángulos en pantalla.
    ///
    /// Aplica los tamaños mínimos, encoge lo que no cabe y recoloca lo que se
    /// quedó fuera tras cambiar de monitor o de resolución.
    pub fn clamp_to(&mut self, screen: Rect) {
        self.open_missing();
        for entry in &mut self.blocks {
            let (min_w, min_h) = minimum_size(entry.block);
            let w = entry.w.max(min_w).min(screen.width());
            let h = entry.h.max(min_h).min(screen.height());
            let max_x = (screen.right() - w).max(screen.left());
            let max_y = (screen.bottom() - h).max(screen.top());
            entry.w = w;
            entry.h = h;
            entry.x = entry.x.clamp(screen.left(), max_x);
            entry.y = entry.y.clamp(screen.top(), max_y);
        }
    }

    /// Añade los bloques que falten con el rectángulo del mosaico nominal.
    pub fn open_missing(&mut self) {
        let nominal = Self::tiled(nominal_screen());
        for entry in nominal.blocks {
            if !self.blocks.iter().any(|item| item.block == entry.block) {
                self.blocks.push(entry);
            }
        }
    }
}

/// Área nominal del mosaico; el usuario puede reacomodarlo después.
fn nominal_screen() -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0))
}

/// Tamaño mínimo utilizable de cada bloque.
fn minimum_size(block: Block) -> (f32, f32) {
    match block {
        Block::Resources => (240.0, 80.0),
        _ => (240.0, 160.0),
    }
}

/// Preferencias de interfaz que sobreviven al cierre.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WorkspacePrefs {
    /// Disposición activa.
    pub workspace: Workspace,
    /// Barra superior plegada.
    pub top_bar_collapsed: bool,
    /// Última carpeta abierta en el navegador.
    pub browser_last_dir: Option<PathBuf>,
    /// Alcance de la búsqueda del omnibox.
    #[serde(default)]
    pub search_scope: SearchScope,
    /// Carpetas recientes del navegador, la más nueva primero.
    #[serde(default)]
    pub browser_recent: Vec<PathBuf>,
    /// Visibilidad y tamaños por disposición.
    #[serde(rename = "workspaces")]
    pub workspaces: std::collections::HashMap<Workspace, WorkspaceState>,
    /// Mosaico de la disposición libre.
    #[serde(rename = "free_blocks")]
    pub free: FreeLayout,
}

impl WorkspacePrefs {
    /// Añade una carpeta a las recientes: sin duplicados (sin distinguir
    /// mayúsculas), la más nueva primero y como máximo [`MAX_RECENT`].
    pub fn push_recent(&mut self, path: PathBuf) {
        let normalized = path.to_string_lossy().to_lowercase();
        self.browser_recent
            .retain(|existing| existing.to_string_lossy().to_lowercase() != normalized);
        self.browser_recent.insert(0, path);
        self.browser_recent.truncate(MAX_RECENT);
    }

    /// Estado de una disposición concreta; el por defecto si no se guardó.
    #[must_use]
    pub fn state(&self, workspace: Workspace) -> WorkspaceState {
        self.workspaces.get(&workspace).cloned().unwrap_or_default()
    }

    /// Estado mutable de una disposición; la inserta si no existe.
    pub fn state_mut(&mut self, workspace: Workspace) -> &mut WorkspaceState {
        self.workspaces.entry(workspace).or_default()
    }

    /// Estado de la disposición activa.
    #[must_use]
    pub fn active_state(&self) -> WorkspaceState {
        self.state(self.workspace)
    }

    /// Estado mutable de la disposición activa.
    pub fn active_state_mut(&mut self) -> &mut WorkspaceState {
        self.state_mut(self.workspace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Rect, pos2, vec2};
    use std::path::Path;

    #[test]
    fn defaults_are_classic_and_visible() {
        let prefs = WorkspacePrefs::default();
        assert_eq!(prefs.workspace, Workspace::Classic);
        assert!(prefs.active_state().browser);
        assert!(prefs.active_state().monitors);
        assert_eq!(prefs.active_state().browser_tab, BrowserTab::Equipment);
        assert!(prefs.free.is_open(Block::Monitors));
        assert_eq!(prefs.free.blocks.len(), 5);
    }

    #[test]
    fn active_state_mut_inserts_missing_state() {
        let mut prefs = WorkspacePrefs::default();
        prefs.active_state_mut().grid = false;
        assert!(!prefs.active_state().grid);
    }

    #[test]
    fn settings_shape_matches_the_spec() {
        let json = r#"{
          "workspace": "classic",
          "top_bar_collapsed": false,
          "browser_last_dir": "C:\\VJ",
          "workspaces": {
            "classic": {
              "browser": false, "grid": true, "layers": true, "footer": true,
              "browser_w": 300.0, "grid_h": 260.0, "layers_h": 120.0,
              "browser_tab": "equipo", "bottom_tab": "layers"
            }
          },
          "free_blocks": []
        }"#;
        let prefs: WorkspacePrefs = serde_json::from_str(json).expect("prefs del spec");
        let classic = prefs.state(Workspace::Classic);
        assert!(!classic.browser);
        assert!(classic.monitors);
        assert_eq!(classic.browser_tab, BrowserTab::Equipment);
        assert_eq!(classic.dock_tab, DockTab::Layers);
        assert_eq!(
            prefs.browser_last_dir.as_deref(),
            Some(Path::new(t("C:\\VJ")))
        );
    }

    #[test]
    fn empty_settings_give_default_sizes() {
        let prefs: WorkspacePrefs = serde_json::from_str(t("{}")).expect("prefs por defecto");
        assert_eq!(prefs.workspace, Workspace::Classic);
        assert_eq!(prefs.active_state().grid_h, 300.0);
        assert_eq!(prefs.active_state().browser_w, 286.0);
    }

    #[test]
    fn dock_tab_is_stored_per_workspace() {
        let mut prefs = WorkspacePrefs::default();
        prefs.state_mut(Workspace::Tabs).dock_tab = DockTab::Resources;
        assert_eq!(prefs.state(Workspace::Tabs).dock_tab, DockTab::Resources);
        assert_eq!(prefs.state(Workspace::Classic).dock_tab, DockTab::Grid);
        prefs.state_mut(Workspace::Tabs).layers_w = 410.0;
        assert_eq!(prefs.state(Workspace::Tabs).layers_w, 410.0);
        assert_eq!(prefs.state(Workspace::Mixer).layers_w, 320.0);
    }

    #[test]
    fn free_layout_saves_rect_and_closed_state() {
        let mut free = FreeLayout::default();
        let rect = Rect::from_min_size(pos2(30.0, 40.0), vec2(400.0, 300.0));
        free.save_rect(Block::Grid, rect);
        assert_eq!(free.rect(Block::Grid), Some(rect));
        free.set_open(Block::Grid, false);
        assert!(!free.is_open(Block::Grid));
        free.set_open(Block::Grid, true);
        assert!(free.is_open(Block::Grid));
    }

    #[test]
    fn free_layout_clamps_offscreen_windows() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0));
        let mut free = FreeLayout::default();
        free.set_rect(
            Block::Browser,
            Rect::from_min_size(pos2(5000.0, 5000.0), vec2(10.0, 10.0)),
        );
        free.clamp_to(screen);
        let rect = free.rect(Block::Browser).expect("bloque presente");
        assert!(screen.contains_rect(rect));
        assert!(rect.width() >= 240.0 && rect.height() >= 160.0);
    }

    #[test]
    fn tiled_layout_covers_every_block() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0));
        let free = FreeLayout::tiled(screen);
        for block in Block::ALL {
            assert!(free.is_open(block));
            assert!(screen.intersects(free.rect(block).expect("bloque del mosaico")));
        }
    }

    #[test]
    fn tiled_blocks_do_not_overlap_at_720p() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0));
        let free = FreeLayout::tiled(screen);
        for (index, a) in Block::ALL.iter().enumerate() {
            for b in &Block::ALL[index + 1..] {
                let ra = free.rect(*a).expect("bloque a");
                let rb = free.rect(*b).expect("bloque b");
                assert!(!ra.intersects(rb), "{a:?} se solapa con {b:?}");
            }
        }
    }

    #[test]
    fn recent_folders_dedupe_and_cap() {
        let mut prefs = WorkspacePrefs::default();
        for i in 0..10 {
            prefs.push_recent(PathBuf::from(crate::trf!("C:\\VJ\\{i}")));
        }
        assert_eq!(prefs.browser_recent.len(), MAX_RECENT);
        assert_eq!(prefs.browser_recent[0], PathBuf::from(t("C:\\VJ\\9")));
        prefs.push_recent(PathBuf::from(t("c:\\vj\\5")));
        assert_eq!(prefs.browser_recent.len(), MAX_RECENT);
        assert_eq!(prefs.browser_recent[0], PathBuf::from(t("c:\\vj\\5")));
        assert_eq!(
            prefs
                .browser_recent
                .iter()
                .filter(|p| p.to_string_lossy().eq_ignore_ascii_case(t("c:\\vj\\5")))
                .count(),
            1
        );
    }

    #[test]
    fn search_scope_round_trips() {
        let prefs: WorkspacePrefs =
            serde_json::from_str(r#"{"search_scope":"equipment"}"#).unwrap();
        assert_eq!(prefs.search_scope, SearchScope::Equipment);
        assert_eq!(WorkspacePrefs::default().search_scope, SearchScope::Folder);
    }

    #[test]
    fn free_layout_adds_missing_blocks_after_load() {
        let mut free: FreeLayout = serde_json::from_str(t("[]")).expect("lista vacía");
        free.open_missing();
        for block in Block::ALL {
            assert!(free.is_open(block));
        }
    }
}
