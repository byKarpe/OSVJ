# Espacios de trabajo, navegador y arrastrar-y-soltar — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Convertir la interfaz fija de OSVJ en cuatro espacios elegibles (Clásico, Mezclador, Pestañas y Libre), con navegador de carpetas real, preview de vídeo en vivo y arrastrar-y-soltar a la celda exacta.

**Architecture:** Los espacios A/B/C se dibujan con paneles de egui; el espacio Libre usa ventanas movibles con posición y tamaño persistidos. Un módulo `workspace` guarda el modelo y su serialización; `fs_browser` explora carpetas en segundo plano y encola miniaturas; `MediaBank` gana un stream de preview independiente. El arrastre usa `egui::DragAndDrop` con un payload propio y una función pura `apply_drop` para poder probarlo.

**Tech Stack:** Rust 2024, eframe/egui 0.38, wgpu 30, ffmpeg incluido, crates propias `dxv`, `media-library`, `video-io`, `project-model`.

**Spec:** `docs/superpowers/specs/2026-12-10-espacios-ui-navegador-design.md`

## Global Constraints

- Marca `OpenSource VJ` / `OSVJ`, extensión `.osvj`, interfaz y documentación en español.
- Windows x64, doble clic, sin instalación; `ffmpeg` dentro de `dist\ffmpeg`.
- Nada se reproduce solo al arrancar.
- GPU primero; CPU solo como respaldo. La pestaña Salida, las ventanas de salida abiertas o la grabación fuerzan el lienzo mapeado en CPU; el resto usa GPU.
- El autodiagnóstico `--selftest` debe seguir saliendo con código 0.
- Ningún proceso `ffmpeg` puede abrir ventana de consola.
- El navegador, el escaneo de carpetas y las miniaturas no pueden bloquear el hilo de UI.
- Versión objetivo `0.7.0`.
- Este entorno usa PowerShell 5.1: los comandos de verificación se ejecutan **uno por línea**; no encadenar con `&&` y no pasar dos filtros a la vez a `cargo test`.
- `osvj-app-shell` no depende de `egui` directamente: en los módulos nuevos usar `eframe::egui::{...}`.
- Repositorio sin commits y sin identidad de git configurada: los pasos de commit se omiten y los cambios quedan en el árbol de trabajo.

## Review Focus

- Cambiar de espacio con clips sonando no debe reiniciar, parar ni perder el vídeo.
- Abrir una carpeta enorme o sin permisos no debe congelar la interfaz; atrás/adelante deben responder durante el escaneo.
- Soltar un medio sobre una celda viva debe colocarlo, no dispararlo ni sobrescribir otra celda; soltarlo fuera no debe tocar celdas.
- El preview debe parar su proceso al cambiar a Salida, al plegar monitores o al quedarse sin selección.
- Las ventanas del espacio Libre deben seguir siendo alcanzables tras cambiar de monitor o reducir la ventana.

---

### Task 1: Modelo de espacios, persistencia y fixture de pruebas

**Files:**
- Create: `crates/app-shell/src/workspace.rs`
- Modify: `crates/app-shell/src/lib.rs`
- Modify: `crates/app-shell/src/app.rs:37-44`, `:128-235`, `:262-308`, `:381-470`, `:1584-1600`
- Modify: `crates/app-shell/src/ui.rs:10`, `:571-573`, `:600`, `:615`
- Test: `workspace.rs` y `app.rs`

**Interfaces:**
- Consumes: `serde`, `serde_json`, `eframe::egui::{Rect, Pos2, Vec2}`, `std::collections::HashMap`, `std::path::PathBuf`.
- Produces:
  - `pub enum Workspace { Classic, Mixer, Tabs, Free }` con `Workspace::ALL: [Workspace; 4]` y `label() -> &'static str`.
  - `pub enum Block { Browser, Monitors, Grid, Layers, Resources }` con `Block::ALL: [Block; 5]` y `label() -> &'static str`.
  - `pub enum BrowserTab { Equipment, Media, Generators }`.
  - `pub enum DockTab { Grid, Layers, Resources }`.
  - `pub struct WorkspaceState { browser, monitors, grid, layers, footer: bool, browser_w, grid_h, layers_h, layers_w, dock_h: f32, browser_tab: BrowserTab, dock_tab: DockTab }`.
  - `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] pub struct FreeBlock { pub block: Block, pub open: bool, pub x: f32, pub y: f32, pub w: f32, pub h: f32 }`.
  - `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] #[serde(transparent)] pub struct FreeLayout { pub blocks: Vec<FreeBlock> }` con `Default` manual (mosaico nominal 1280×720).
  - `FreeLayout::{rect, set_rect, save_rect, is_open, set_open, clamp_to, open_missing, tiled}` (todos `pub`).
  - `pub struct WorkspacePrefs { workspace, top_bar_collapsed, browser_last_dir: Option<PathBuf>, workspaces: HashMap<Workspace, WorkspaceState>, free: FreeLayout }`.
  - `OsvjApp::for_test() -> Self` (`#[cfg(test)]`).
  - `OsvjApp.ui_prefs: WorkspacePrefs` y `OsvjApp.persist_settings: bool`.

- [ ] **Step 1: Escribir las pruebas del modelo**

En `workspace.rs`, dentro de `#[cfg(test)] mod tests { use super::*; ... }`:

```rust
use eframe::egui::{pos2, vec2, Rect};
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
    assert_eq!(prefs.browser_last_dir.as_deref(), Some(Path::new("C:\\VJ")));
}

#[test]
fn empty_settings_give_default_sizes() {
    let prefs: WorkspacePrefs = serde_json::from_str("{}").expect("prefs por defecto");
    assert_eq!(prefs.workspace, Workspace::Classic);
    assert_eq!(prefs.active_state().grid_h, 300.0);
    assert_eq!(prefs.active_state().browser_w, 286.0);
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
fn free_layout_adds_missing_blocks_after_load() {
    let mut free: FreeLayout = serde_json::from_str("[]").expect("lista vacía");
    free.open_missing();
    for block in Block::ALL {
        assert!(free.is_open(block));
    }
}
```

En `app.rs`:

```rust
#[test]
fn settings_json_is_flat_and_defaults_to_classic() {
    let json = r#"{"workspace":"mixer","top_bar_collapsed":true,"free_blocks":[]}"#;
    let settings: Settings = serde_json::from_str(json).expect("ajustes planos");
    assert_eq!(settings.ui.workspace, crate::workspace::Workspace::Mixer);
    assert!(settings.ui.top_bar_collapsed);
    let value = serde_json::to_value(Settings::default()).expect("serializar");
    assert_eq!(value["workspace"], "classic");
}

#[test]
fn for_test_never_writes_settings() {
    let app = OsvjApp::for_test();
    assert!(!app.persist_settings);
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test -p osvj-app-shell workspace`
Expected: FAIL por módulo `workspace` inexistente.

- [ ] **Step 3: Implementar el modelo**

Tipos exactos (los derives son obligatorios: los tests usan `assert_eq!`, `Debug`, `Default` y serde):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Workspace {
    #[default]
    Classic,
    Mixer,
    Tabs,
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    #[default]
    Browser,
    Monitors,
    Grid,
    Layers,
    Resources,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrowserTab {
    #[serde(rename = "equipo")]
    #[default]
    Equipment,
    #[serde(rename = "biblioteca")]
    Media,
    #[serde(rename = "generadores")]
    Generators,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DockTab {
    #[default]
    Grid,
    Layers,
    Resources,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FreeBlock {
    pub block: Block,
    #[serde(default = "default_true")]
    pub open: bool,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default = "default_block_w")]
    pub w: f32,
    #[serde(default = "default_block_h")]
    pub h: f32,
}
```

Serde de `WorkspaceState`: cada campo con su valor por defecto real, no el `0` de serde:

```rust
fn default_true() -> bool { true }
fn default_browser_w() -> f32 { 286.0 }
fn default_grid_h() -> f32 { 300.0 }
fn default_layers_h() -> f32 { 146.0 }
fn default_layers_w() -> f32 { 320.0 }
fn default_dock_h() -> f32 { 300.0 }
fn default_block_w() -> f32 { 300.0 }
fn default_block_h() -> f32 { 200.0 }

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceState {
    #[serde(default = "default_true")] pub browser: bool,
    #[serde(default = "default_true")] pub monitors: bool,
    #[serde(default = "default_true")] pub grid: bool,
    #[serde(default = "default_true")] pub layers: bool,
    #[serde(default = "default_true")] pub footer: bool,
    #[serde(default = "default_browser_w")] pub browser_w: f32,
    #[serde(default = "default_grid_h")] pub grid_h: f32,
    #[serde(default = "default_layers_h")] pub layers_h: f32,
    #[serde(default = "default_layers_w")] pub layers_w: f32,
    #[serde(default = "default_dock_h")] pub dock_h: f32,
    #[serde(default)] pub browser_tab: BrowserTab,
    #[serde(default, rename = "bottom_tab")] pub dock_tab: DockTab,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WorkspacePrefs {
    pub workspace: Workspace,
    pub top_bar_collapsed: bool,
    pub browser_last_dir: Option<PathBuf>,
    #[serde(rename = "workspaces")]
    pub workspaces: HashMap<Workspace, WorkspaceState>,
    #[serde(rename = "free_blocks")]
    pub free: FreeLayout,
}
```

`WorkspaceState::default()` manual: todo `true`; `browser_w = 286.0`, `grid_h = 300.0`, `layers_h = 146.0`, `layers_w = 320.0`, `dock_h = 300.0`; `browser_tab = Equipment`, `dock_tab = Grid`.

`WorkspacePrefs`: `state(&self, w) -> WorkspaceState` devuelve `self.workspaces.get(&w).cloned().unwrap_or_default()`; `state_mut` **debe insertar** con `self.workspaces.entry(w).or_default()`; `active_state()`/`active_state_mut()` usan `self.workspace`.

`FreeLayout`:

```rust
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct FreeLayout {
    pub blocks: Vec<FreeBlock>,
}

impl Default for FreeLayout {
    fn default() -> Self {
        Self::tiled(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0)))
    }
}
```

`tiled` usa **tres columnas** para que nada se solape a 1280×720: navegador a la izquierda (300 px, alto completo); columna central (62 % del ancho restante) con monitores arriba (55 %) y rejilla debajo; columna derecha (el resto) con capas arriba (60 %) y recursos debajo. Separación de 8 px. `clamp_to`: añade los ausentes del mosaico, aplica mínimos (240×160; recursos 240×80), **recorta cada rect para que quede entero dentro de `screen`** (si el rect es mayor que la pantalla, lo encoge a la pantalla antes de posicionarlo). `open_missing` añade los ausentes con `open: true` y el rect del mosaico nominal. `is_open`/`set_open` consultan o modifican el bloque (si no existe, `is_open` devuelve `false` y `set_open` lo crea con el rect del mosaico). `save_rect` = `set_rect` con `pub` explícito.

Imports obligatorios al inicio de `workspace.rs`: `use eframe::egui::{pos2, vec2, Rect};` y `use std::path::PathBuf;`.

En `app.rs`:
- `Settings` gana `#[serde(flatten)] ui: crate::workspace::WorkspacePrefs`, de modo que el JSON guardado es plano y coincide con el spec 12; la tolerancia a settings antiguos la aporta el `#[serde(default)]` de contenedor en `WorkspacePrefs`. El `impl Default` manual añade `ui: WorkspacePrefs::default()`.
- `save_settings` pasa a `pub(crate) fn save_settings(&self)`: en el literal `Settings { ... }` añadir `ui: self.ui_prefs.clone()`; salir antes de escribir si `!self.persist_settings`.
- `OsvjApp` gana `pub(crate) ui_prefs: WorkspacePrefs` y `pub(crate) persist_settings: bool`; en el literal `Self { ... }` de `with_composition` añadir `ui_prefs: settings.ui.clone()` y `persist_settings: true` (el resto de campos nuevos se añaden en sus tareas, siempre en ese mismo literal).
- **Eliminar** el enum `app::BrowserTab` (`app.rs:37-44`), el campo `OsvjApp::browser_tab` (`app.rs:138`) y su inicialización (`app.rs:414`), sin dejar alias. En `ui.rs:10`, quitar `BrowserTab` del `use crate::app::{...}` y añadir `use crate::workspace::{Block, BrowserTab, Workspace};`. Sustituir los usos: `app.ui_prefs.active_state_mut().browser_tab` en los dos `selectable_value` (`:571-573`) y `app.ui_prefs.active_state().browser_tab` en las lecturas (`:600`, `:615`).
- Añadir la fixture:

```rust
#[cfg(test)]
fn for_test() -> Self {
    let mut app = Self::with_composition(
        Composition::empty("pruebas"),
        None,
        String::new(),
        Settings::default(),
    );
    app.persist_settings = false;
    app
}
```

- `lib.rs`: `pub mod workspace;`.

- [ ] **Step 4: Ejecutar y ver pasar**

Run: `cargo test -p osvj-app-shell workspace`
Expected: PASS.
Run: `cargo test -p osvj-app-shell settings_json_is_flat`
Expected: PASS.

- [ ] **Step 5: Compilar el workspace**

Run: `cargo check --workspace --all-targets`
Expected: `Finished` sin errores.

---

### Task 2: `ffmpeg` de fondo sin consola y con prioridad baja

**Files:**
- Modify: `crates/dxv/src/lib.rs:500-760`
- Test: `#[cfg(test)]` en `crates/dxv/src/lib.rs`

**Interfaces:**
- Consumes: `std::process::Command`.
- Produces:
  - `fn background_threads() -> u32` (ya existe; se conserva).
  - `fn background_command(ffmpeg: &Path) -> Command` privado.

- [ ] **Step 1: Escribir la prueba de hilos**

```rust
#[test]
fn background_threads_leave_headroom() {
    let threads = background_threads();
    assert!((2..=8).contains(&threads));
}
```

- [ ] **Step 2: Ejecutar la prueba existente**

Run: `cargo test -p osvj-dxv background_threads_leave_headroom`
Expected: PASS (la función ya existe). Sirve de red de seguridad.

- [ ] **Step 3: Implementar `background_command`**

```rust
fn background_command(ffmpeg: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW (0x0800_0000) | BELOW_NORMAL_PRIORITY_CLASS (0x0000_4000)
        command.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    command
}
```

Sustituir **solo los dos spawns de producción**: `probe_info` (`crates/dxv/src/lib.rs:526`) y `convert_resized` (`:654`). El tercer `Command::new` (`:838`) es el fixture de `converts_a_real_video_end_to_end` y no se toca. La reproducción de `video-io` no cambia.

- [ ] **Step 4: Verificar que no quedan spawns de producción sin ocultar**

Run: `Select-String -Path crates\dxv\src\lib.rs -Pattern "Command::new"`
Expected: cuatro coincidencias: el helper `background_command` y las líneas `526`, `654` y `838`; solo `838` es de test.

- [ ] **Step 5: Ejecutar pruebas**

Run: `cargo test -p osvj-dxv`
Expected: PASS.

---

### Task 3: Preview de vídeo en vivo en `MediaBank`

**Files:**
- Modify: `crates/app-shell/src/media_cache.rs:33-120`, `:189-270`, `:387`
- Test: `#[cfg(test)] mod tests` en `media_cache.rs`

**Interfaces:**
- Consumes: `video_io::start`, `VideoEvent`, `CompressedFrame`, `MediaSource::cache_key()`.
- Produces:
  - `pub const PREVIEW_SIZE: (u32, u32) = (480, 270);`
  - `pub fn set_preview(&mut self, source: Option<&MediaSource>) -> Result<(), String>`.
  - `pub fn preview_frame(&self) -> Option<&Frame>`.
  - `pub fn preview_backend(&self) -> Option<&'static str>`.
  - `#[cfg(test)] pub fn preview_source_key(&self) -> Option<&str>` y `#[cfg(test)] pub fn preview_generation(&self) -> u64`.
  - `struct PreviewRuntime { stream, key, generation, rgba, compressed, ended, last_sent, last_dropped }`.

- [ ] **Step 1: Escribir las pruebas de selección**

```rust
#[test]
fn preview_without_source_is_none() {
    let mut bank = MediaBank::new((320, 180));
    bank.set_preview(None).expect("limpiar preview");
    assert!(bank.preview_frame().is_none());
    assert!(bank.preview_backend().is_none());
    assert!(bank.preview_source_key().is_none());
}

#[test]
fn preview_does_not_restart_for_the_same_source() {
    let mut bank = MediaBank::new((320, 180));
    let image = MediaSource::Image("C:/a.png".into());
    bank.set_preview(Some(&image)).expect("preview de imagen");
    let first_key = bank.preview_source_key().expect("clave").to_owned();
    let first_generation = bank.preview_generation();
    bank.set_preview(Some(&image)).expect("misma imagen");
    assert_eq!(bank.preview_source_key(), Some(first_key.as_str()));
    assert_eq!(bank.preview_generation(), first_generation);
}

#[test]
fn preview_changes_key_and_generation_with_the_source() {
    let mut bank = MediaBank::new((320, 180));
    bank.set_preview(Some(&MediaSource::Image("C:/a.png".into()))).expect("a");
    let first_generation = bank.preview_generation();
    bank.set_preview(Some(&MediaSource::Image("C:/b.png".into()))).expect("b");
    assert_eq!(bank.preview_source_key(), Some("image:C:/b.png"));
    assert!(bank.preview_generation() > first_generation);
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test -p osvj-app-shell preview_`
Expected: FAIL por campos/función inexistentes.

- [ ] **Step 3: Implementar el runtime**

- `set_preview(None)`: `shutdown` del stream, limpia `key`, `rgba`, `compressed` y `ended`.
- `set_preview(Some(source))`: `key = source.cache_key()`; si coincide con el actual, no hace nada. Si no coincide, incrementa `generation`; si es `MediaSource::Video(path)`, detiene el anterior y arranca `video_io::start(path, 480, 270, true, 30.0, 1.0)`. Para imágenes, audio, GIF, secuencias o generadores solo guarda `key` (la UI usa la miniatura).
- `tick_videos`: tras drenar las capas, drenar el preview con la misma regla de “solo el último fotograma”; si llega `Compressed`, descomprimir a RGBA y reciclar el buffer.
- `preview_frame`: devuelve `rgba`; `preview_backend`: `"DXV"` o `"ffmpeg"` según `video_io`.
- `Drop for MediaBank`: `stop_all_videos()` y `let _ = self.set_preview(None);`. **No** implementar `Drop for VideoStream`: ya existe en `crates/video-io/src/lib.rs:148`.
- Reutilizar `MediaBank::video_frame(layer)` (`media_cache.rs:387`) para leer el fotograma de una capa; no crear un `layer_frame` nuevo.

- [ ] **Step 4: Ejecutar y ver pasar**

Run: `cargo test -p osvj-app-shell preview_`
Expected: PASS.
Run: `cargo test -p osvj-app-shell`
Expected: PASS.

---

### Task 4: Backend del navegador de carpetas y miniaturas

**Files:**
- Create: `crates/app-shell/src/fs_browser.rs`
- Modify: `crates/app-shell/src/lib.rs`
- Modify: `crates/video-io/src/lib.rs` (añadir `thumbnail`)
- Test: tests en `fs_browser.rs` y `video-io`

**Interfaces:**
- Consumes: `media_library::{classify_path, thumbnail}`, `video_io::thumbnail`, `eframe::egui::TextureHandle`.
- Produces:
  - `pub struct Root { pub label: String, pub path: PathBuf, pub kind: RootKind }`.
  - `pub enum RootKind { Home, Desktop, Documents, Downloads, Pictures, Videos, Music, Drive }`.
  - `pub struct FsEntry { pub path: PathBuf, pub name: String, pub is_dir: bool, pub source: Option<MediaSource>, pub size: u64 }`.
  - `pub struct FsBrowser` con `new(Option<PathBuf>)`, `navigate(PathBuf)`, `go_up()`, `go_back()`, `go_forward()`, `tick(&mut self, ctx: &eframe::egui::Context)`, `cancel(&mut self)`, `entries()`, `visible_entries()`, `roots()`, `current()`, `is_loading()`, `error()`, `truncated()`, `crumb_for(&self, path: &Path) -> Vec<(String, PathBuf)>`, `select(Option<PathBuf>)`, `selected()`, `pub filter: String`, `thumb(&mut self, ctx, path: &Path, is_video: bool) -> Option<eframe::egui::TextureId>`.
  - `pub fn system_roots() -> Vec<Root>`.
  - `pub fn sort_entries(entries: &mut Vec<FsEntry>)`.
  - En `video-io`: `pub fn thumbnail(path: &Path, width: u32, height: u32) -> Result<(u32, u32, Vec<u8>), String>`.
  - Solo tests: `FsBrowser::for_test(Vec<FsEntry>)` y helper `entry(name: &str, is_dir: bool) -> FsEntry`.

- [ ] **Step 1: Escribir las pruebas puras**

```rust
#[test]
fn sorts_folders_first_then_name() {
    let mut entries = vec![
        entry("b.mp4", false),
        entry("A", true),
        entry("a.mp4", false),
        entry("B", true),
    ];
    sort_entries(&mut entries);
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["A", "B", "a.mp4", "b.mp4"]);
}

#[test]
fn filters_case_insensitive() {
    let mut browser = FsBrowser::for_test(vec![entry("Boda.MP4", false), entry("otro.mp4", false)]);
    browser.filter = "boda".to_owned();
    assert_eq!(browser.visible_entries().len(), 1);
}

#[test]
fn crumbs_start_at_root() {
    let browser = FsBrowser::for_test(Vec::new());
    let crumb = browser.crumb_for(Path::new("C:\\VJ\\Loops"));
    assert_eq!(crumb.first().map(|c| c.0.as_str()), Some("C:"));
    assert_eq!(crumb.last().map(|c| c.0.as_str()), Some("Loops"));
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test -p osvj-app-shell fs_browser`
Expected: FAIL por módulo inexistente.

- [ ] **Step 3: Implementar el escaneo y las raíces**

- `system_roots`: perfil (`USERPROFILE`) con Inicio, Escritorio, Documentos, Descargas, Imágenes, Vídeos y Música; después unidades `A:\` a `Z:\` que sean `is_dir()`.
- `navigate`: valida `is_dir`, guarda la actual en historial, limpia adelante y marca `loading`. **Antes de nada** incrementa `epoch` y hace `cancel.store(true)` sobre el `AtomicBool` del escaneo en curso, aunque el nuevo objetivo espere. El escaneo arranca desde `tick` con **debounce de 120 ms** (`pending: Option<(PathBuf, Instant)>`): cada navegación nueva sustituye el objetivo y cancela el anterior; `tick` lanza el hilo cuando vence el plazo. El hilo envía `ScanMsg::Done(epoch, Vec<FsEntry>, truncated)`; `tick` descarta mensajes de épocas viejas. `pub fn cancel(&mut self)` activa el flag, limpia `pending`, vacía la cola de miniaturas y descarta los resultados pendientes; se llama al cambiar de carpeta y desde `on_exit`. `impl Drop for FsBrowser` vuelve a llamar a `cancel()` para no dejar hilos vivos al cerrar.
- El hilo lista solo carpetas y `classify_path` reconocidos, omite entradas ocultas/sistema, corta a 500 y marca `truncated`. Los errores de permiso se guardan en `error`.
- `visible_entries` filtra por nombre sin distinguir mayúsculas y devuelve copia ordenada (carpetas primero).
- `crumb_for`: en Windows, `C:` + componentes; en otras plataformas, raíz + componentes.
- Historial: `go_back` mueve la actual a adelante y navega a la anterior; `go_forward` al revés; `go_up` usa `parent()`.

- [ ] **Step 4: Implementar la caché de miniaturas**

- `ThumbKey { path: PathBuf, size: (u32, u32), mtime: u64 }`; la fecha se lee con `metadata().modified()` truncada a segundos. Al cambiar de carpeta se vacían las texturas y se incrementa la época de trabajos.
- `ThumbCache`: `HashMap<ThumbKey, TextureHandle>`, orden LRU en `VecDeque` con límite 400, `requested: HashSet<ThumbKey>`, `failed: HashSet<ThumbKey>` y un `SyncSender<ThumbJob>` a un hilo que procesa **un trabajo a la vez**.
- Imágenes y secuencias: `media_library::thumbnail(&source, (192, 108))`. Vídeos: `video_io::thumbnail(path, 192, 108)`. El resultado sube a textura egui en `tick` y se guarda el `TextureHandle` (nunca solo el `TextureId`).
- `thumb(ctx, path, is_video)`: devuelve la textura si está; si no, encola una sola vez y devuelve `None`; si el trabajo falló, no reintentar.
- `video_io::thumbnail`: `ffmpeg -ss 1 -i <path> -frames:v 1 -vf scale=...:force_original_aspect_ratio=decrease,pad=... -f rawvideo -pix_fmt rgba pipe:1`, con `CREATE_NO_WINDOW` y `BELOW_NORMAL_PRIORITY_CLASS`; si falla, reintenta con `-ss 0`. Lee exactamente `width*height*4` bytes.

- [ ] **Step 5: Probar la extracción de miniaturas**

En `video-io`, dentro de `#[cfg(test)] mod tests { use super::*; use std::path::Path; ... }`:

```rust
#[test]
fn thumbnail_rejects_missing_video() {
    let err = thumbnail(Path::new("C:/no-existe-osvj.mp4"), 192, 108);
    assert!(err.is_err());
}

fn find_ffmpeg_for_tests() -> Option<std::path::PathBuf> {
    std::env::var_os("OSVJ_FFMPEG")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_file())
}

#[test]
fn thumbnail_extracts_192_by_108_rgba() {
    // Requiere ffmpeg; se omite si no está definida OSVJ_FFMPEG.
    let Some(ffmpeg) = find_ffmpeg_for_tests() else {
        return;
    };
    let dir = std::env::temp_dir().join("osvj-thumb-test");
    let _ = std::fs::create_dir_all(&dir);
    let video = dir.join("muestra.mp4");
    let ok = std::process::Command::new(&ffmpeg)
        .args(["-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=30"])
        .args(["-t", "1", "-pix_fmt", "yuv420p"])
        .arg(&video)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ffmpeg no pudo crear el vídeo de prueba");
    let (width, height, data) = thumbnail(&video, 192, 108).expect("miniatura");
    assert_eq!((width, height), (192, 108));
    assert_eq!(data.len(), 192 * 108 * 4);
}
```

Run: `cargo test -p osvj-app-shell fs_browser`
Expected: PASS.
Run: `cargo test -p osvj-video-io thumbnail_`
Expected: PASS (o solo el test de error si no hay `ffmpeg` en el equipo).

---

### Task 5: Interfaz del navegador (Equipo / Biblioteca / Generadores)

**Files:**
- Create: `crates/app-shell/src/ui/browser.rs`
- Modify: `crates/app-shell/src/ui.rs:6-8` (registrar módulo), `:543-760` (mover y adaptar), `:838-1005` (selección desde listas), `:25-31` (llamada)
- Modify: `crates/app-shell/src/app.rs` (dueño del navegador y selección)
- Test: `app.rs`

**Interfaces:**
- Consumes: `FsBrowser`, `MediaSource`, `Ui`, `OsvjApp`, `eframe::egui::Panel`.
- Produces:
  - `pub(super) fn content(app: &mut OsvjApp, ui: &mut Ui)` — sin `Panel`; llama a `app.fs_browser.tick(ui.ctx())` al empezar.
  - `fn browser_panel(app, ui)` — envoltorio `Panel::left("navegador")` que usa `content` y persiste `browser_w` (privado de `ui.rs`, que es su único llamador en A/B/C).
  - `pub(crate) fn select_browser_source(&mut self, source: Option<MediaSource>)`.
  - `pub(crate) fn import_browser_source(&mut self, source: MediaSource)`.
  - `pub(crate) fn use_browser_selection(&mut self)`.
  - `pub(crate) selected_browser: Option<MediaSource>`, `pub(crate) fs_browser: FsBrowser`, `pub(crate) preview_target: PreviewTarget`.

- [ ] **Step 1: Escribir la prueba de selección**

```rust
#[test]
fn selecting_browser_source_sets_preview_target() {
    let mut app = OsvjApp::for_test();
    app.preview_target = PreviewTarget::Cell;
    app.select_browser_source(Some(MediaSource::Image("C:/x.png".into())));
    assert_eq!(app.preview_target, PreviewTarget::Browser);
    assert!(app.selected_browser.is_some());
    app.select_browser_source(None);
    assert!(app.selected_browser.is_none());
    assert_eq!(app.preview_target, PreviewTarget::Browser);
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test -p osvj-app-shell selecting_browser_source`
Expected: FAIL por `PreviewTarget`/método inexistente.

- [ ] **Step 3: Implementar la selección y el dueño en `app.rs`**

- `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub(crate) enum PreviewTarget { #[default] Cell, Browser }`.
- En el literal `Self { ... }` de `with_composition` añadir `fs_browser: FsBrowser::new(settings.ui.browser_last_dir.clone())`, `selected_browser: None` y `preview_target: PreviewTarget::Cell`. Si la ruta no existe, el propio navegador cae a Inicio.
- `select_browser_source(source)`: `selected_browser = source`, `preview_target = Browser`. Si es `MediaSource::Builtin(kind)`, fija `selected_generator` en el índice de `BuiltinVisual::all()` y limpia `selected_media`. En cualquier otro caso fija `selected_media` con el índice en `comp.media` (o `None`). No toca `selected_cell`.
- `import_browser_source`: `comp.add_media`, `bank.ensure` (consumir su `Result` con `let _ =` o registrar el error), `schedule_dxv_for`, y después `select_browser_source(Some(source))`; `dirty = true`, estado.
- `use_browser_selection`: `selected_browser` → `assign_source`; si no, `assign_selected_media`.

- [ ] **Step 4: Implementar el panel**

- `ui.rs`: añadir `mod browser;` y cambiar la llamada `browser_panel(app, ui)` por el envoltorio que llama a `browser::content`.
- Imports de `ui/browser.rs`: `use crate::workspace::BrowserTab;` y `use eframe::egui::{self, RichText, Ui};` (no importar `Workspace` si no se usa).
- `ui::browser_panel`: `Panel::left("navegador").resizable(true).default_size(st.browser_w).size_range(230.0..=390.0)`, persistir el ancho real en `active_state_mut().browser_w`.
- Cabecera con tres pestañas: **Equipo**, **Biblioteca**, **Generadores** (desde `active_state().browser_tab`), y los botones **Importar** y **Carpeta** actuales (este último importa secuencias).
- Equipo:
  - fila de raíces y accesos rápidos; atrás / adelante / arriba / migas;
  - filtro y **Buscar en el equipo** plegable (reutiliza `app.search` y `equipment_search`); con consulta no vacía, muestra resultados en vez de la carpeta;
  - lista en tarjetas de 2 columnas con `thumb`; carpeta = icono; medio = miniatura;
  - un clic en medio: `select_browser_source(Some(source))`; un clic en carpeta: `select_browser_source(None)` (cancela preview);
  - doble clic en carpeta: `navigate`; doble clic en medio: `import_browser_source`;
  - botón **Usar aquí** → `use_browser_selection`.
- Al navegar, actualizar `ui_prefs.browser_last_dir` y llamar a `save_settings` una vez.
- Biblioteca: reutiliza `super::media_list` y el inspector plegable `super::clip_inspector`. En `media_list`, al seleccionar un medio llamar a `select_browser_source(Some(source))` (así el preview y “Usar aquí” apuntan a la biblioteca).
- Generadores: reutiliza `super::generator_list`; al seleccionar un generador, `select_browser_source(Some(MediaSource::Builtin(kind)))`.

- [ ] **Step 5: Ejecutar pruebas, compilar y autodiagnóstico**

Run: `cargo test -p osvj-app-shell selecting_browser_source`
Expected: PASS.
Run: `cargo check --workspace --all-targets`
Expected: `Finished`.
Run: `cargo build --release -p osvj-app-shell`
Run: `.\target\release\OSVJ.exe --selftest`
Expected: código 0.

---

### Task 6: Barra superior, selector de espacio y paneles colapsables

**Files:**
- Modify: `crates/app-shell/src/ui.rs:113-310`
- Modify: `crates/app-shell/src/app.rs` (atajos Ctrl+1..4, `set_workspace`, `set_top_bar_collapsed`)
- Test: `app.rs`

**Interfaces:**
- Consumes: `Workspace`, `WorkspacePrefs`.
- Produces:
  - `fn workspace_selector(app, ui)`.
  - `fn panels_menu(app, ui)` (solo bloques de A/B/C; Libre se amplía en Task 8).
  - `fn panel_header(ui, title: &str, open: &mut bool) -> bool`.
  - `pub(crate) fn set_workspace(&mut self, workspace: Workspace)`.
  - `pub(crate) fn set_top_bar_collapsed(&mut self, collapsed: bool)`.
  - `pub(crate) fn set_monitors(&mut self, visible: bool)` — en Libre actúa sobre `free.set_open(Block::Monitors, visible)`; en A/B/C sobre `active_state_mut().monitors`.

- [ ] **Step 1: Escribir la prueba de estado**

```rust
#[test]
fn set_workspace_keeps_separate_visibility() {
    let mut app = OsvjApp::for_test();
    app.set_workspace(crate::workspace::Workspace::Mixer);
    app.ui_prefs.active_state_mut().grid = false;
    app.set_workspace(crate::workspace::Workspace::Classic);
    assert!(app.ui_prefs.active_state().grid);
    app.set_workspace(crate::workspace::Workspace::Mixer);
    assert!(!app.ui_prefs.active_state().grid);
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test -p osvj-app-shell set_workspace_keeps`
Expected: FAIL por método inexistente.

- [ ] **Step 3: Implementar selector y menú**

- En `app.rs`, añadir `use crate::workspace::{Block, Workspace};` para `set_monitors`; el resto de tipos ya se usan con ruta completa.
- Cuatro botones segmentados con `Workspace::ALL` y `label()`.
- `set_workspace` cambia `ui_prefs.workspace`, marca `needs_render` y llama a `save_settings` (la fixture no escribe por `persist_settings`).
- `Ctrl+1..4` en `handle_shortcuts` llama a `set_workspace`.
- `set_monitors(visible)`: en Libre `self.ui_prefs.free.set_open(Block::Monitors, visible)`; en A/B/C `self.ui_prefs.active_state_mut().monitors = visible`. En ambos casos `save_settings()`.
- Menú **Paneles** con casillas para navegador, monitores, rejilla, capas y pie del espacio activo (en Libre se amplía en Task 8). La casilla de monitores usa siempre `set_monitors` y guarda ajustes; no escribir el estado a mano.
- Menú **Proyecto** que agrupa Nuevo/Abrir/Guardar/Guardar como.
- Botón para plegar la barra superior; plegada muestra solo marca, transporte, espacio y FPS. Persistir con `set_top_bar_collapsed`.

- [ ] **Step 4: Implementar cabeceras colapsables**

`panel_header` dibuja título, un botón `▾`/`▸` y devuelve si sigue abierto. Cada panel llama a su cabecera y, si está cerrado, no dibuja contenido. El Menú Paneles siempre permite recuperarlo. El parámetro `ui` es el único que necesita; no añadir `app`.

- [ ] **Step 5: Ejecutar, compilar y autodiagnóstico**

Run: `cargo test -p osvj-app-shell set_workspace_keeps`
Expected: PASS.
Run: `cargo check --workspace --all-targets`
Expected: `Finished`.
Run: `cargo build --release -p osvj-app-shell`
Run: `.\target\release\OSVJ.exe --selftest`
Expected: código 0.

---

### Task 7: Piezas compartidas y layouts Clásico, Mezclador y Pestañas

**Files:**
- Modify: `crates/app-shell/src/ui.rs:21-35`, `:335-469` (extraer contenidos), `:1148-1172`, `:1470-1600`
- Test: `workspace.rs` + verificación manual

**Interfaces:**
- Consumes: `Workspace`, `WorkspaceState`, `browser::content`, `grid::draw`.
- Produces:
  - `fn layout_classic(app, ui)`, `fn layout_mixer(app, ui)`, `fn layout_tabs(app, ui)`.
  - `pub(super) fn monitors(app, ui)` (barra de acciones + pestañas + monitores, sin `CentralPanel`).
  - `fn monitors_visible(app: &OsvjApp) -> bool` — Libre: `free.is_open(Block::Monitors)`; A/B/C: `active_state().monitors`.
  - `pub(super) fn layers_strip(app, ui)`, `fn layers_column(app, ui)`, `fn dock_panel(app, ui)`.
  - `pub(super) fn status_content(app, ui)` y `pub(super) fn resources_content(app, ui)` (contenido sin `Panel`).

- [ ] **Step 1: Despachar por espacio en `ui::draw`**

Sustituir las llamadas incondicionales de `ui.rs:25-31` por:

```rust
match app.ui_prefs.workspace {
    Workspace::Classic => layout_classic(app, ui),
    Workspace::Mixer => layout_mixer(app, ui),
    Workspace::Tabs => layout_tabs(app, ui),
    // Task 8 sustituye esta rama por free::draw(app, ui).
    Workspace::Free => {
        ui.label("Espacio Libre: en construcción");
    }
}
windows(app, &ctx);
output::viewports(app, &ctx);
live::viewports(app, &ctx);
```

`windows` y los viewports siguen ejecutándose en todos los espacios.

- [ ] **Step 2: Extraer piezas compartidas**

- `monitors`: sacar de `central()` la barra de acciones y los monitores, sin `CentralPanel`. La visibilidad la decide `monitors_visible` en el layout: si está oculto, el centro muestra solo un botón **Mostrar monitores** que llama a `set_monitors(true)`.
- `status_content` y `resources_content`: sacar el contenido de `status_bar` y `resource_bar` (`ui.rs:335-469`) para poder reutilizarlo en el espacio Libre y en la pestaña Recursos.
- `layers_strip`: contenido horizontal actual de `layers_bar` (`:1148`); `layers_column`: tarjetas verticales con el mismo estado.

- [ ] **Step 3: Implementar Clásico**

Orden de paneles en `layout_classic`:
1. `top_bar`.
2. Si pie visible: `status_bar` y `resource_bar`.
3. Si capas visibles: `Panel::bottom("franja-capas")` con alto `layers_h` y `layers_strip`.
4. Si rejilla visible: `clip_grid_panel`.
5. Si navegador visible: `browser_panel` (`Panel::left`).
6. `central`.

Cada panel lee su tamaño de `active_state()` y escribe el tamaño real en `active_state_mut()` cuando cambia.

- [ ] **Step 4: Implementar Mezclador y Pestañas**

- Mezclador: igual, pero las capas usan `Panel::right("capas-derecha")` con ancho `layers_w` y `layers_column`; la rejilla sigue abajo.
- Pestañas: sin rejilla ni capas sueltas; `Panel::bottom("dock")` con alto `dock_h` y pestañas **Rejilla / Capas / Recursos** según `dock_tab`. Recursos usa `resources_content` sin panel propio. El pie sigue mostrando estado.

- [ ] **Step 5: Verificar**

Run: `cargo check --workspace --all-targets`
Expected: `Finished`.
Run: `cargo build --release -p osvj-app-shell`
Run: `.\target\release\OSVJ.exe --selftest`
Expected: código 0.
Manual: cambiar entre los tres espacios con un clip sonando; el vídeo no debe reiniciarse ni parpadear.

---

### Task 8: Espacio Libre con bloques movibles

**Files:**
- Create: `crates/app-shell/src/ui/free.rs`
- Modify: `crates/app-shell/src/ui.rs:6-8` (registrar módulo), `:21-35` (rama Free), `:113-310` (menú Bloques en `panels_menu`)
- Modify: `crates/app-shell/src/workspace.rs`
- Test: `workspace.rs`

**Interfaces:**
- Consumes: `FreeLayout`, `Block`, `browser::content`, `monitors`, `grid::draw`, `layers_strip`, `resources_content`, `status_content`.
- Produces:
  - `pub(super) fn draw(app: &mut OsvjApp, ui: &mut Ui)`.
  - `FreeLayout::save_rect(Block, Rect)`, `open_missing()`, `is_open`, `set_open`.
  - `pub(crate) fn tile_free(&mut self, screen: eframe::egui::Rect)` y `pub(crate) fn reset_free(&mut self, screen: eframe::egui::Rect)`. El menú les pasa `ui.available_rect_before_wrap()`.

- [ ] **Step 1: Escribir la prueba de restauración**

En `workspace.rs`, como regresión de `save_rect`/`set_open`:

```rust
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
```

En `app.rs`, la prueba que guía el comportamiento nuevo de Task 8:

```rust
#[test]
fn reset_free_tiles_and_opens_everything() {
    let mut app = OsvjApp::for_test();
    let screen = eframe::egui::Rect::from_min_size(
        eframe::egui::pos2(0.0, 0.0),
        eframe::egui::vec2(1280.0, 720.0),
    );
    app.ui_prefs
        .free
        .set_open(crate::workspace::Block::Grid, false);
    app.reset_free(screen);
    for block in crate::workspace::Block::ALL {
        assert!(app.ui_prefs.free.is_open(block));
    }
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test -p osvj-app-shell free_layout_saves`
Expected: PASS (regresión de lo ya implementado en Task 1).
Run: `cargo test -p osvj-app-shell reset_free_tiles`
Expected: FAIL por `reset_free` inexistente.

- [ ] **Step 3: Implementar `free::draw`**

- `ui.rs`: añadir `mod free;` y cambiar la rama `Workspace::Free` del `match` a `free::draw(app, ui)`.
- Área útil = `ui.available_rect_before_wrap()` (ya excluye la barra superior, sea de 80 px o plegada). Antes de dibujar, `ui_prefs.free.clamp_to(screen)` y `open_missing()`.
- Imports de `free.rs`: `use super::{browser, grid, layers_strip, monitors, resources_content, status_content};`, `use crate::app::OsvjApp;`, `use crate::workspace::Block;` y `use eframe::egui::{self, Align2, Id, Ui, vec2};`.
- Para cada `Block::ALL` abierto, crear `eframe::egui::Window::new(block.label())` con `.id(eframe::egui::Id::new(("libre", block)))`, `.default_pos`, `.default_size`, `.resizable(true)`, `.collapsible(true)`, `.constrain_to(screen)` y `.open(&mut open)`.
- Contenido: navegador → `browser::content`; monitores → `monitors`; rejilla → `grid::draw`; capas → `layers_strip`; recursos → `resources_content`.
- Pie como chip flotante: `egui::Area::new(Id::new("pie-libre")).anchor(Align2::RIGHT_BOTTOM, vec2(-12.0, -12.0))` con `status_content` resumido (CPU/RAM/FPS).
- Tras `show`, guardar el rect real con `save_rect`. Si el usuario cierra la ventana (`open == false`), `set_open(block, false)`.
- Menú **Bloques** dentro de `panels_menu` cuando `workspace == Free`: casillas para cada bloque (usan `set_open`), **Mosaico** (`tile_free`) y **Restablecer** (`reset_free` = mosaico + todos abiertos). Cada acción marca `changed` y guarda.
- Guardar posiciones, tamaños y estados como máximo una vez por frame (bandera `changed`) con `save_settings()`, también al soltar una ventana (`response.drag_stopped()`).
- Añadir al `on_exit` existente (`app.rs:1994`): `self.fs_browser.cancel();` y `let _ = self.bank.set_preview(None);`, y un `save_settings()` final (ya existe; comprobar que corre después de los cambios de Libre).

- [ ] **Step 4: Ejecutar, compilar y autodiagnóstico**

Run: `cargo test -p osvj-app-shell free_layout`
Expected: PASS.
Run: `cargo check --workspace --all-targets`
Expected: `Finished`.
Run: `cargo build --release -p osvj-app-shell`
Run: `.\target\release\OSVJ.exe --selftest`
Expected: código 0.
Manual: mover cada bloque, cerrar uno, reabrirlo desde Bloques, reiniciar y comprobar que se recuerda.

---

### Task 9: Preview en vivo en los monitores

**Files:**
- Modify: `crates/app-shell/src/ui/live.rs:77-113`
- Modify: `crates/app-shell/src/ui/grid.rs:228-237` (clic de celda fija el preview)
- Modify: `crates/app-shell/src/app.rs` (selección, textura y `preview_tex`)
- Modify: `crates/app-shell/src/ui.rs:21-24` (llamar a `sync_preview`)
- Test: `app.rs`

**Interfaces:**
- Consumes: `MediaBank::{set_preview, preview_frame, preview_backend, video_frame}`, `PreviewTarget`, `MediaSource::display_name`.
- Produces:
  - `pub(crate) fn preview_source(&self) -> Option<MediaSource>`.
  - `pub(crate) fn preview_active_layer(&self, source: &MediaSource) -> Option<usize>`.
  - `pub(crate) fn sync_preview(&mut self, visible: bool)`.
  - `pub(crate) fn preview_id(&mut self, ctx: &eframe::egui::Context) -> Option<eframe::egui::TextureId>`.
  - `pub(crate) fn preview_label(&self) -> Option<&'static str>`.
  - `pub(crate) preview_tex: Option<(String, TextureHandle)>`, inicializado a `None` en `with_composition`.

- [ ] **Step 1: Escribir la prueba de origen**

```rust
#[test]
fn preview_source_follows_last_selection() {
    let mut app = OsvjApp::for_test();
    assert!(app.preview_source().is_none());
    app.select_browser_source(Some(MediaSource::Image("C:/x.png".into())));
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
    app.select_browser_source(Some(MediaSource::Image("C:/x.png".into())));
    app.sync_preview(true);
    assert!(app.bank.preview_source_key().is_some());
    app.sync_preview(false);
    assert!(app.bank.preview_source_key().is_none());
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test -p osvj-app-shell preview_source_follows`
Expected: FAIL por método inexistente.

- [ ] **Step 3: Implementar la selección y el stream**

- `preview_source`: si `preview_target == Browser`, clona `selected_browser`; si no, el clip de `selected_cell`.
- `preview_active_layer(source)`: recorre las capas y devuelve la capa cuyo `runtime.active` apunta a una columna cuyo `clip.source == *source`.
- `sync_preview(visible)`: si no visible o no hay fuente, `bank.set_preview(None)`; si `preview_active_layer` devuelve capa, `set_preview(None)` (se reutiliza `video_frame`); si no, `bank.set_preview(Some(&source))`. Como `set_preview` devuelve `Result`, consumirlo con `if let Err(err) = ... { log::warn!("preview: {err}"); }` para no disparar `unused_must_use` con `-D warnings`.
- `preview_id`: obtiene `preview_source`; si hay capa activa usa `bank.video_frame(layer)`, si no `bank.preview_frame`; sube con clave `preview:<cache_key>` y reutiliza `preview_tex`.
- `preview_label`: `None` para imágenes; para vídeo, usar el backend de la capa activa si `preview_active_layer` devuelve `Some(layer)` (`bank.video_backend(layer)`), y si no `preview_backend()`. Devuelve `"DXV·GPU"` si el backend es `"DXV"` y `"ffmpeg·CPU"` en el resto.
- En `ui::draw`, antes de dibujar: `let visible = app.tab != Tab::Output && monitors_visible(app); app.sync_preview(visible);` usando el helper `monitors_visible` de Task 7.
- En `grid.rs`, sustituir el import existente `use crate::app::OsvjApp;` por `use crate::app::{OsvjApp, PreviewTarget};` y, al hacer clic en una celda: `app.selected_cell = Some((layer, column)); app.preview_target = PreviewTarget::Cell;`.
- En `live::draw_pair`: calcular `selection` con `app.preview_source()` (no con `selected_cell`); el nombre sale de `source.display_name()`; la textura viva de `app.preview_id(ui.ctx())` y, si no hay, `app.thumb_id(ui.ctx(), &source)`; añadir la etiqueta de `preview_label`.

- [ ] **Step 4: Ejecutar, compilar y autodiagnóstico**

Run: `cargo test -p osvj-app-shell preview_source_follows`
Expected: PASS.
Run: `cargo check --workspace --all-targets`
Expected: `Finished`.
Run: `cargo build --release -p osvj-app-shell`
Run: `.\target\release\OSVJ.exe --selftest`
Expected: código 0.
Manual: seleccionar un vídeo en Equipo y ver movimiento; cambiar a Salida y comprobar que el proceso de preview desaparece del administrador de tareas.

---

### Task 10: Arrastrar y soltar a celdas

**Files:**
- Modify: `crates/app-shell/src/app.rs` (payloads y acciones)
- Modify: `crates/app-shell/src/ui/browser.rs` (origen de arrastre)
- Modify: `crates/app-shell/src/ui.rs:838-1005` (arrastre desde Biblioteca y Generadores)
- Modify: `crates/app-shell/src/ui/grid.rs:143-263` (destino, origen y resaltado)
- Modify: `crates/project-model/src/lib.rs` (`swap_clips`)
- Test: `app.rs` y `project-model`

**Interfaces:**
- Consumes: `eframe::egui::{DragAndDrop, Response}`, `Composition::set_clip(layer, column, Option<Clip>)`.
- Produces:
  - `#[derive(Debug, Clone, PartialEq)] pub(crate) enum DndPayload { Browser(MediaSource), GridClip { layer: usize, column: usize } }`.
  - `pub(crate) fn apply_drop(comp: &mut Composition, payload: &DndPayload, target: (usize, usize)) -> bool`.
  - `pub(crate) fn apply_drop_to_cell(&mut self, payload: DndPayload, target: (usize, usize))`.
  - `pub(crate) fn assign_source_to_cell(&mut self, source: MediaSource, layer: usize, column: usize)`.
  - `pub fn swap_clips(&mut self, a: (usize, usize), b: (usize, usize))` en `project-model`.

- [ ] **Step 1: Escribir las pruebas**

En `project-model`:

```rust
#[test]
fn swap_clips_exchanges_two_cells() {
    let mut comp = Composition::demo();
    let a = comp.clip(0, 0).map(|c| c.name.clone());
    let b = comp.clip(0, 1).map(|c| c.name.clone());
    comp.swap_clips((0, 0), (0, 1));
    assert_eq!(comp.clip(0, 0).map(|c| c.name.clone()), b);
    assert_eq!(comp.clip(0, 1).map(|c| c.name.clone()), a);
}
```

En `app.rs`:

```rust
#[test]
fn drop_browser_source_places_without_triggering() {
    let mut app = OsvjApp::for_test();
    let active_before = app.runtime.active.clone();
    app.apply_drop_to_cell(
        DndPayload::Browser(MediaSource::Image("C:/nueva.png".into())),
        (0, 2),
    );
    assert!(app.comp.clip(0, 2).is_some());
    assert_eq!(
        app.comp.clip(0, 2).map(|clip| clip.source.clone()),
        Some(MediaSource::Image("C:/nueva.png".into()))
    );
    assert_eq!(app.runtime.active, active_before);
    assert!(app.runtime.pending.is_empty());
}

#[test]
fn drop_outside_grid_does_nothing() {
    let mut comp = Composition::demo();
    let payload = DndPayload::Browser(MediaSource::Image("C:/nueva.png".into()));
    assert!(!apply_drop(&mut comp, &payload, (99, 99)));
}

#[test]
fn drop_on_same_cell_does_nothing() {
    let mut comp = Composition::demo();
    let payload = DndPayload::GridClip { layer: 0, column: 0 };
    assert!(!apply_drop(&mut comp, &payload, (0, 0)));
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test -p osvj-app-shell drop_`
Expected: FAIL por funciones inexistentes.
Run: `cargo test -p osvj-project-model swap_clips_exchanges`
Expected: FAIL.

- [ ] **Step 3: Implementar payload y acciones**

- `apply_drop`: validar con `comp.layers.get(target.0)` y `clips.get(target.1)`; si no existe, `false`.
- `Browser(source)`: `add_media(source.clone())` y `set_clip(target.0, target.1, Some(Clip::new(source)))`; `true`.
- `GridClip { layer, column }`: si coincide con el destino, `false`; si no, `comp.swap_clips((layer, column), target)`; `true`.
- `assign_source_to_cell`: usa `apply_drop`, luego `bank.ensure`, `schedule_dxv_for`, `select_browser_source(Some(source))` como selección, `dirty`, `needs_render` y estado.
- `Composition::swap_clips` en `project-model/src/lib.rs`:

```rust
pub fn swap_clips(&mut self, a: (usize, usize), b: (usize, usize)) {
    if a == b || a.0 >= self.layers.len() || b.0 >= self.layers.len() {
        return;
    }
    if a.0 == b.0 {
        let clips = &mut self.layers[a.0].clips;
        if a.1 < clips.len() && b.1 < clips.len() {
            clips.swap(a.1, b.1);
        }
        return;
    }
    let (lo, hi) = if a.0 < b.0 { (a, b) } else { (b, a) };
    let (first, rest) = self.layers.split_at_mut(hi.0);
    let layer_lo = &mut first[lo.0];
    let layer_hi = &mut rest[0];
    if lo.1 < layer_lo.clips.len() && hi.1 < layer_hi.clips.len() {
        std::mem::swap(&mut layer_lo.clips[lo.1], &mut layer_hi.clips[hi.1]);
    }
}
```

- **No** disparar la celda al soltar.

- [ ] **Step 4: Conectar la UI**

- Navegador: envolver cada tarjeta de medio en `ui.dnd_drag_source(id, DndPayload::Browser(source), |ui| card)` con `id = eframe::egui::Id::new(("tarjeta-medio", source.cache_key()))` (único por tarjeta). En `ui/browser.rs`, añadir `DndPayload` al `use crate::app::{...}`.
- Biblioteca y Generadores: envolver también cada tarjeta de `media_list`/`generator_list` como origen de arrastre (los generadores usan `MediaSource::Builtin`). En `ui.rs`, ampliar el import de `crate::app` con `DndPayload`.
- En `grid.rs`, ampliar el import a `use crate::app::{DndPayload, OsvjApp, PreviewTarget};` y añadir `DragAndDrop` a la lista existente de `eframe::egui::{...}` (`Sense` ya está).
- Rejilla: `Sense::click_and_drag()`; si hay clip, `response.dnd_set_drag_payload(DndPayload::GridClip { layer, column })` al empezar el arrastre.
- Destino: `if let Some(payload) = response.dnd_release_payload::<DndPayload>() { app.apply_drop_to_cell((*payload).clone(), (layer, column)); }` (el `Arc<Payload>` requiere `DndPayload: Clone`).
- Resaltado: si `DragAndDrop::has_payload_of_type::<DndPayload>(ctx)` y `response.contains_pointer()`, borde `ORANGE` de 2 px.
- Mostrar el nombre junto al puntero mientras se arrastra (una `egui::Area` pequeña con el nombre del payload).
- Si `app.pending_dxv` contiene el origen del clip, pintar `convirtiendo…` sobre la celda. **No** usar `runtime.pending` (es la cola de disparo cuantizado).
- Mantener el clic normal para disparar y el clic en el nombre para seleccionar.

- [ ] **Step 5: Ejecutar pruebas y autodiagnóstico**

Run: `cargo test -p osvj-app-shell drop_`
Expected: PASS.
Run: `cargo test -p osvj-project-model swap_clips`
Expected: PASS.
Run: `cargo build --release -p osvj-app-shell`
Run: `.\target\release\OSVJ.exe --selftest`
Expected: código 0.
Manual: arrastrar una imagen de Equipo a la celda 2 de la capa 1; debe aparecer sin dispararse. Arrastrar un clip de una celda a otra; deben intercambiarse.

---

### Task 11: Arrastre externo seguro y revisión de bugs

**Files:**
- Modify: `crates/app-shell/src/app.rs:1031-1069`, `:1174-1235`
- Modify: `crates/app-shell/src/ui.rs:21-24` (limpiar rectángulos de celdas por frame)
- Modify: `crates/app-shell/src/ui/grid.rs` (registrar rectángulos de celdas)
- Modify: `crates/app-shell/src/media_cache.rs` (`Drop` de `MediaBank`)
- Test: `app.rs`

**Interfaces:**
- Consumes: `eframe::egui::Rect`, `DndPayload`.
- Produces:
  - `pub(crate) fn cell_at(&self, pos: eframe::egui::Pos2) -> Option<(usize, usize)>`.
  - `pub(crate) cell_rects: Vec<((usize, usize), eframe::egui::Rect)>`, inicializado a `Vec::new()` en `with_composition`.
  - `import_paths` ya no asigna a la celda seleccionada.

- [ ] **Step 1: Escribir las pruebas**

```rust
#[test]
fn import_paths_does_not_overwrite_selected_cell() {
    let mut app = OsvjApp::for_test();
    let before = app.comp.clip(0, 0).map(|c| c.name.clone());
    app.import_paths(vec![std::path::PathBuf::from("C:/no-existe-osvj.png")]);
    assert_eq!(app.comp.clip(0, 0).map(|c| c.name.clone()), before);
}

#[test]
fn empty_composition_has_no_cells() {
    let mut app = OsvjApp::for_test();
    app.comp.layers.clear();
    app.selected_cell = None;
    assert!(app.cell_at(eframe::egui::pos2(10.0, 10.0)).is_none());
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test -p osvj-app-shell import_paths_does_not_overwrite`
Expected: FAIL de forma determinista: `classify_path` no comprueba que el archivo exista, así que la ruta `.png` se clasifica y el `import_paths` actual la asigna a `selected_cell`, sobrescribiendo `(0, 0)`.
Run: `cargo test -p osvj-app-shell empty_composition_has_no_cells`
Expected: FAIL por `cell_at` inexistente.

- [ ] **Step 3: Implementar el arrastre externo**

- `ui::draw` hace `app.cell_rects.clear()` al inicio de **cada frame**, antes del despacho de espacios; `grid::draw` solo añade los rectángulos de las celdas que dibuja. Así `cell_at` nunca devuelve celdas de un espacio o bloque ya oculto.
- `handle_dropped_files`: obtener `ctx.input(|i| i.pointer.hover_pos())`; si hay celda bajo el puntero, `assign_source_to_cell` para el primer medio y el resto a la biblioteca; si no, `import_paths`.
- `import_paths`: `add_media` (ya deduplica), `bank.ensure`, `schedule_dxv_for`; seleccionar el primero con `select_browser_source(Some(first))`; **no** llamar a `assign_source`.
- Mensajes de estado: “N medios importados · elige una celda o arrastra a la rejilla”.

- [ ] **Step 4: Revisar fugas y casos límite**

- `Drop for MediaBank`: `stop_all_videos` + `set_preview(None)`. No duplicar `Drop for VideoStream` (ya existe).
- `FsBrowser` cancela el escaneo anterior al navegar y al soltar; las miniaturas se cancelan y vacían al cambiar de carpeta.
- `PreviewRuntime` se detiene al cambiar a Salida, al cerrar el bloque Monitores y al quedarse sin selección.
- Paneles con 0 capas/medios: proteger los índices (`layers.get`, `clips.get`); la rejilla muestra vacío.
- `WorkspaceState` y `FreeLayout` con ventana pequeña: tamaños mínimos.
- Revisar que ningún `ffmpeg` nuevo quede sin `CREATE_NO_WINDOW`.

- [ ] **Step 5: Ejecutar pruebas y clippy**

Run: `cargo test --workspace`
Expected: todas las suites PASS.
Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: `Finished` sin avisos.

---

### Task 12: Versión, documentación y paquete

**Files:**
- Modify: `Cargo.toml`
- Modify: `README.md`, `docs/QUICKSTART.md`, `docs/SPEC.md`, `docs/ARCHITECTURE.md`, `docs/FUNCTION-MATRIX.md`, `docs/PERF-BUDGET.md`
- Modify: `dist/LEEME - Como empezar.txt`
- Create: `dist/NOVEDADES-v0.7.txt`
- Package: `dist/OSVJ.exe`, `OSVJ-0.7-win64.zip`

- [ ] **Step 1: Subir versión**

`Cargo.toml`: `version = "0.7.0"`. Ejecutar `cargo update -w` solo si es necesario para refrescar el lockfile.

- [ ] **Step 2: Documentar**

- README: estado v0.7 y lista de espacios/navegador/preview/arrastre.
- QUICKSTART: cómo elegir espacio, navegar carpetas, arrastrar a una celda, usar el preview y plegar paneles.
- SPEC: fila de versión 0.7 con los cambios.
- ARCHITECTURE: scroll de UI, `workspace`, `fs_browser`, preview y DnD.
- FUNCTION-MATRIX: nuevas funciones (espacios, navegador, miniaturas, preview vivo, DnD).
- PERF-BUDGET: escaneo y miniaturas en segundo plano, un preview, sin consola.
- `dist/NOVEDADES-v0.7.txt` en español, con tono de “qué cambia para ti”.

- [ ] **Step 3: Formatear, probar y compilar**

Run: `cargo fmt --all`
Run: `cargo test --workspace`
Run: `cargo clippy --workspace --all-targets -- -D warnings`
Run: `cargo build --release --workspace`
Expected: `Finished` sin errores.

- [ ] **Step 4: Copiar y autodiagnóstico**

Run: `Copy-Item target\release\OSVJ.exe dist\OSVJ.exe -Force`
Run: `Start-Process -FilePath "dist\OSVJ.exe" -ArgumentList "--selftest" -Wait -PassThru -WindowStyle Hidden`
Expected: `ExitCode = 0` y `dist\selftest.txt` con `RESULTADO: OK`.

- [ ] **Step 5: Empaquetar y verificar en limpio**

- Borrar `dist\selftest*.png`, `dist\selftest.txt` y `dist\selftest-grabacion.mp4` si existen.
- Crear `OSVJ-0.7-win64.zip` desde `dist\*`.
- Extraer en una carpeta temporal limpia, ejecutar `OSVJ.exe --selftest` y comprobar código 0.
- Registrar tamaño y SHA256 del `.exe` y del ZIP para el resumen final.

---

## Verificación final

- [ ] `cargo fmt --all`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cargo build --release --workspace`
- [ ] `.\target\release\OSVJ.exe --selftest` → código 0
- [ ] `OSVJ-0.7-win64.zip` extraído en limpio → selftest 0
- [ ] Manual: 4 espacios, navegador de carpetas, miniaturas, preview vivo, DnD a celda, reinicio con estado recordado, sin ventanas de consola.
