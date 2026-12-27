# UI fresca, omnibox y componentes responsivos — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Convertir la interfaz de OSVJ 0.7 en una experiencia más fresca y directa: buscador de medios desplegable, menús transitorios en popups y paneles/celdas que se recomponen al redimensionar.

**Architecture:** Se conservan los cuatro espacios y el motor actual. Un módulo puro `ui::metrics` decide tamaños y modos responsivos; `ui::omnibox` dibuja la caja de búsqueda y su popup; `theme` amplía tokens y superficies; `workspace` gana alcance de búsqueda y carpetas recientes; `search`/`fs_browser` aportan ranking y filtrado sin tocar sus hilos.

**Tech Stack:** Rust 2024, eframe/egui 0.38, `egui::Popup`, serde, crates propias `project-model` y `media-library`.

**Spec:** `docs/superpowers/specs/2026-12-13-ui-fresca-omnibox-design.md`

## Global Constraints

- Marca `OpenSource VJ` / `OSVJ`, extensión `.osvj`, interfaz y documentación en español.
- Versión objetivo `0.8.0`.
- Windows x64, doble clic, sin instalación; `ffmpeg` dentro de `dist\ffmpeg`.
- Nada se reproduce solo al arrancar.
- GPU primero; CPU como respaldo. No se toca el motor de vídeo, la conversión DXV, la grabación ni las salidas.
- El autodiagnóstico `--selftest` debe seguir saliendo con código 0.
- Ningún proceso `ffmpeg` puede abrir ventana de consola.
- El escaneo de discos, la búsqueda y las miniaturas no bloquean el hilo de UI.
- `osvj-app-shell` no depende de `egui` directamente: usar `eframe::egui`.
- Los ajustes nuevos usan `serde(default)`; un `settings.json` de 0.7 debe cargarse sin migración manual.
- No se añaden dependencias nuevas.
- Repositorio sin commits ni identidad de git: los pasos de commit se sustituyen por un snapshot y una entrada en el ledger SDD.
- PowerShell 5.1: un comando por línea, sin `&&`; no pasar dos filtros a la vez a `cargo test`; comprobar `Finished`.
- `dist\` y `OSVJ-0.7-win64.zip` no se tocan hasta la tarea de cierre.
- `dist\Guia-rapida.md` debe seguir siendo idéntica a `docs/QUICKSTART.md`.

## Review Focus

- `Ctrl+K`/`Ctrl+F` mientras se escribe en otro campo debe abrir el omnibox, no escribir una «k» ni disparar una columna.
- Una carpeta y un medio con el mismo nombre deben abrir/importar lo correcto; `Enter` nunca asigna un medio a una celda sin `Ctrl+Enter`.
- Redimensionar por debajo de los puntos de ruptura no debe producir texto desbordado, rectángulos negativos ni pánicos.
- `Esc` con el omnibox abierto debe cerrar solo el popup; no debe detener todos los clips. El segundo `Esc` sí detiene todo.
- Un `settings.json` de 0.7 con `browser: true` debe conservar el panel abierto; una instalación nueva debe arrancar con el panel cerrado.

---

### Task 1: Tokens, escala tipográfica y superficies

**Files:**
- Modify: `crates/app-shell/src/theme.rs`
- Modify: `crates/app-shell/src/ui.rs:194-215` (`accent_button`/`chip`)
- Test: `crates/app-shell/src/theme.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Consumes: `eframe::egui::{Color32, CornerRadius, FontId, Frame, Margin, Painter, Rect, Stroke, Shadow}`.
- Produces:
  - `pub const SURFACE_1: Color32`, `SURFACE_2`, `HAIRLINE`, `ACCENT_SOFT`, `SHADOW`.
  - `pub enum TextRole { Display, Title, Body, Label, Caption, Micro }`.
  - `pub fn text_size(role: TextRole) -> f32`.
  - `pub fn font(role: TextRole) -> FontId`.
  - `pub fn popup_frame() -> Frame` (radio 10, `SURFACE_2`, borde `HAIRLINE`, sombra).
  - `pub fn card_frame(selected: bool) -> Frame` (radio 6, `CARD`/`SURFACE_1`).
  - `pub fn gradient_fill(painter: &Painter, rect: Rect, radius: CornerRadius)`.

- [ ] **Step 1: Escribir las pruebas del tema**

```rust
#[test]
fn type_scale_is_ordered_and_nonzero() {
    let sizes = [
        text_size(TextRole::Display),
        text_size(TextRole::Title),
        text_size(TextRole::Body),
        text_size(TextRole::Label),
        text_size(TextRole::Caption),
        text_size(TextRole::Micro),
    ];
    assert!(sizes.iter().all(|s| *s > 0.0));
    assert!(sizes.windows(2).all(|w| w[0] > w[1]));
}

#[test]
fn popup_and_card_frames_use_the_new_radii() {
    let popup = popup_frame();
    assert_eq!(popup.corner_radius.nw, 10);
    assert_eq!(popup.fill, SURFACE_2);
    assert_eq!(card_frame(false).corner_radius.nw, 6);
    assert_eq!(card_frame(true).stroke.color, ORANGE);
}
```

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell type_scale_is_ordered_and_nonzero`
Expected: FAIL porque `TextRole`, `text_size` y `popup_frame` no existen.

- [ ] **Step 3: Implementar tokens, escala y helpers**

Valores de la escala: `Display 19.0`, `Title 15.0`, `Body 13.0`, `Label 11.0`, `Caption 9.5`, `Micro 8.5`. `font` devuelve `FontId::proportional(text_size(role))`. `gradient_fill` pinta 8 bandas horizontales entre `ORANGE` y `Color32::from_rgb(255, 176, 64)` respetando el radio. Aplicar `SURFACE_*`/`HAIRLINE` en `theme::apply` y reestilizar `accent_button` y `chip` en `ui.rs` para usar `gradient_fill` y los radios nuevos.

- [ ] **Step 4: Ejecutar y ver el pase**

Run: `cargo test -p osvj-app-shell type_scale_is_ordered_and_nonzero`
Expected: PASS.

Run: `cargo test -p osvj-app-shell popup_and_card_frames_use_the_new_radii`
Expected: PASS.

- [ ] **Step 5: Snapshot y ledger**

Guardar `snapshots/task-1` y anotar en `.superpowers/sdd/2026-12-13-ui-fresca-omnibox/progress.md`.

---

### Task 2: Métricas responsivas puras

**Files:**
- Create: `crates/app-shell/src/ui/metrics.rs`
- Modify: `crates/app-shell/src/ui.rs:6-11` (`mod metrics;`)
- Test: `crates/app-shell/src/ui/metrics.rs`

**Interfaces:**
- Consumes: `eframe::egui::Vec2`.
- Produces:
  - `pub(crate) struct GridMetrics { pub label_w: f32, pub cell_w: f32, pub cell_h: f32, pub show_header: bool }`.
  - `pub(crate) fn grid_metrics(available: Vec2, columns: usize) -> GridMetrics`.
  - `pub(crate) enum CellMode { Full, Compact, Minimal, ThumbOnly }`.
  - `pub(crate) fn cell_mode(cell_w: f32) -> CellMode`.
  - `pub(crate) fn cell_text_chars(cell_w: f32) -> usize`.
  - `pub(crate) fn card_columns(panel_w: f32) -> usize`.
  - `pub(crate) enum FooterMode { Full, Compact, Minimal }`.
  - `pub(crate) fn compact_footer(width: f32) -> FooterMode`.
  - `pub(crate) fn visible_grid_rows(available_h: f32, cell_h: f32, rows: usize) -> usize`.
  - `pub(crate) fn layer_card_compact(width: f32) -> bool`.

- [ ] **Step 1: Escribir las pruebas de los puntos de ruptura**

```rust
#[test]
fn grid_metrics_handles_wide_and_tiny_areas() {
    let wide = grid_metrics(vec2(1000.0, 600.0), 8);
    assert_eq!(wide.label_w, 80.0);
    assert!(wide.show_header);
    assert!((wide.cell_w - 110.5).abs() < 0.01);
    assert!(wide.cell_h > 50.0 && wide.cell_h < 70.0);

    let tiny = grid_metrics(vec2(200.0, 100.0), 8);
    assert_eq!(tiny.label_w, 44.0);
    assert_eq!(tiny.cell_w, 40.0);
    assert_eq!(tiny.cell_h, 26.0);
    assert!(!tiny.show_header);
    assert_eq!(grid_metrics(vec2(0.0, 0.0), 0).cell_w, 40.0);
}

#[test]
fn cell_modes_follow_the_breakpoints() {
    assert_eq!(cell_mode(120.0), CellMode::Full);
    assert_eq!(cell_mode(104.0), CellMode::Full);
    assert_eq!(cell_mode(103.9), CellMode::Compact);
    assert_eq!(cell_mode(72.0), CellMode::Compact);
    assert_eq!(cell_mode(71.9), CellMode::Minimal);
    assert_eq!(cell_mode(52.0), CellMode::Minimal);
    assert_eq!(cell_mode(51.9), CellMode::ThumbOnly);
}

#[test]
fn cards_footer_and_rows_are_bounded() {
    assert_eq!(card_columns(240.0), 2);
    assert_eq!(card_columns(219.9), 1);
    assert_eq!(card_columns(0.0), 1);
    assert_eq!(compact_footer(600.0), FooterMode::Full);
    assert_eq!(compact_footer(360.0), FooterMode::Compact);
    assert_eq!(compact_footer(359.9), FooterMode::Minimal);
    assert_eq!(visible_grid_rows(200.0, 60.0, 8), 3);
    assert_eq!(visible_grid_rows(10.0, 60.0, 8), 1);
    assert_eq!(visible_grid_rows(200.0, 60.0, 0), 0);
    assert_eq!(cell_text_chars(142.0), 25);
    assert_eq!(cell_text_chars(30.0), 4);
    assert!(layer_card_compact(259.9));
    assert!(!layer_card_compact(260.0));
}
```

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell metrics::tests`
Expected: FAIL porque el módulo no existe.

- [ ] **Step 3: Implementar `metrics.rs`**

Fórmulas:
- `label_w`: `80.0` si `available.x >= 560.0`; `56.0` si `>= 420.0`; si no, `44.0`.
- `columns = columns.max(1)`; `cell_w = ((available.x - label_w - 4.0 * (columns + 1)) / columns).max(40.0)`.
- `cell_h = (cell_w * 9.0 / 16.0).clamp(26.0, 96.0)`.
- `show_header = available.x >= 560.0`.
- `cell_text_chars = ((cell_w - 8.0) / 5.2).max(4.0) as usize`.
- `visible_grid_rows`: `0` si `rows == 0`; si no `((available_h / (cell_h + 4.0)).floor() as usize).clamp(1, rows)`.
- `card_columns`: `2` si `panel_w >= 220.0`, si no `1`.
- `compact_footer`: `Full >= 520`, `Compact >= 360`, `Minimal` por debajo.
- `layer_card_compact`: `width < 260.0`.

- [ ] **Step 4: Ejecutar y ver el pase**

Run: `cargo test -p osvj-app-shell metrics::tests`
Expected: PASS con 3 pruebas.

- [ ] **Step 5: Snapshot y ledger**

---

### Task 3: Rejilla de clips responsiva y con scroll

**Files:**
- Modify: `crates/app-shell/src/ui/grid.rs:13-332`
- Test: `crates/app-shell/src/ui/grid.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Consumes: `metrics::{grid_metrics, cell_mode, cell_text_chars, visible_grid_rows, CellMode}`, `theme::card_frame`.
- Produces:
  - `fn strip_height(mode: CellMode) -> f32` (`Full|Compact => 14.0`, `Minimal => 11.0`, `ThumbOnly => 0.0`).
  - Rejilla que registra en `app.cell_rects` solo las celdas con `rect.intersects(ui.clip_rect())`.

- [ ] **Step 1: Escribir la prueba del alto de franja**

```rust
#[test]
fn strip_height_matches_the_cell_mode() {
    assert_eq!(strip_height(CellMode::Full), 14.0);
    assert_eq!(strip_height(CellMode::Compact), 14.0);
    assert_eq!(strip_height(CellMode::Minimal), 11.0);
    assert_eq!(strip_height(CellMode::ThumbOnly), 0.0);
}
```

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell strip_height_matches_the_cell_mode`
Expected: FAIL porque `strip_height` no existe.

- [ ] **Step 3: Reescribir el dibujo de la rejilla**

Sustituir el cálculo fijo de `cell_w`/`cell_h` por `grid_metrics(ui.available_size(), COLUMNS)`. La cabecera de columnas se dibuja solo si `show_header`; si no, se omite el rótulo «COLUMNAS» y se conserva una fila compacta de números. Envolver las filas en `egui::ScrollArea::vertical().id_salt("rejilla-clips").max_height((ui.available_height() - 24.0).max(80.0)).auto_shrink([false, false])`, dejando la cabecera fija fuera del scroll. Calcular `let mode = cell_mode(metrics.cell_w);` y:
- `strip_height(mode) > 0.0` dibuja la franja; el texto usa `cell_text_chars(metrics.cell_w)`.
- `ThumbOnly` no dibuja franja; el nombre queda en el tooltip.
- El indicador `>` y el punto de cola solo se dibujan si `metrics.cell_w >= 52.0`.
- El «+» de celda vacía usa `FontId::proportional(if mode == CellMode::ThumbOnly { 12.0 } else { 17.0 })`.
- Registrar `app.cell_rects.push(...)` solo si `rect.intersects(ui.clip_rect())`.

Mantener intactos el DnD, el menú contextual, el disparo por clic y el arrastre de etiqueta.

- [ ] **Step 4: Verificar**

Run: `cargo test -p osvj-app-shell strip_height_matches_the_cell_mode`
Expected: PASS.

Run: `cargo test -p osvj-app-shell`
Expected: todos los tests existentes siguen en verde.

Run: `cargo clippy -p osvj-app-shell --all-targets -- -D warnings`
Expected: `Finished` sin avisos.

- [ ] **Step 5: Snapshot y ledger**

Anotar la verificación manual pendiente: rejilla a 300 px de alto y panel estrecho.

---

### Task 4: Estado del omnibox, recientes y ranking

**Files:**
- Modify: `crates/app-shell/src/workspace.rs:86-230`, `:446-468`
- Modify: `crates/app-shell/src/search.rs:1-130`
- Modify: `crates/app-shell/src/fs_browser.rs:304-322`
- Modify: `crates/app-shell/src/app.rs:189-294`, `:497-560`, `:1036-1143`, `:1962-1982`
- Test: los cuatro archivos

**Interfaces:**
- Consumes: `serde`, `PathBuf`, `egui::Key`.
- Produces:
  - `pub enum SearchScope { Folder, Equipment }` con `Default = Folder` y serde `folder`/`equipment`.
  - `WorkspacePrefs { pub search_scope: SearchScope, pub browser_recent: Vec<PathBuf> }`.
  - `pub const MAX_RECENT: usize = 8` y `WorkspacePrefs::push_recent(&mut self, path: PathBuf)`.
  - `pub fn rank_match(query: &str, name: &str, path: &str) -> Option<u32>` (`0` prefijo, `1` contiene en nombre, `2` contiene en ruta).
  - `FsBrowser::matching(&self, query: &str) -> Vec<FsEntry>` (filtra y ordena por ranking; carpetas primero).
  - `pub(crate) struct OmniboxState { pub open: bool, pub focus_requested: bool, pub highlight: usize }` en `app.rs`.
  - `OsvjApp { pub(crate) omnibox: OmniboxState }`, `open_omnibox()`, `close_omnibox()`.
  - `pub(crate) enum EscapeAction { CloseOmnibox, ClearSearch, CloseWindows, StopAll }` y `escape_action(omnibox_open: bool, query_empty: bool, windows_open: bool) -> EscapeAction`.
  - `pub(crate) fn is_omnibox_shortcut(command: bool, key: egui::Key) -> bool`.

- [ ] **Step 1: Escribir las pruebas de estado y ranking**

En `workspace.rs`:

```rust
#[test]
fn recent_folders_dedupe_and_cap() {
    let mut prefs = WorkspacePrefs::default();
    for i in 0..10 {
        prefs.push_recent(PathBuf::from(format!("C:\\VJ\\{i}")));
    }
    assert_eq!(prefs.browser_recent.len(), MAX_RECENT);
    assert_eq!(prefs.browser_recent[0], PathBuf::from("C:\\VJ\\9"));
    prefs.push_recent(PathBuf::from("c:\\vj\\5"));
    assert_eq!(prefs.browser_recent.len(), MAX_RECENT);
    assert_eq!(prefs.browser_recent[0], PathBuf::from("c:\\vj\\5"));
    assert_eq!(prefs.browser_recent.iter().filter(|p| p.to_string_lossy().eq_ignore_ascii_case("c:\\vj\\5")).count(), 1);
}

#[test]
fn search_scope_round_trips() {
    let prefs: WorkspacePrefs = serde_json::from_str(r#"{"search_scope":"equipment"}"#).unwrap();
    assert_eq!(prefs.search_scope, SearchScope::Equipment);
    assert_eq!(WorkspacePrefs::default().search_scope, SearchScope::Folder);
}
```

En `search.rs`:

```rust
#[test]
fn rank_prefers_name_prefix_then_name_then_path() {
    let prefix = rank_match("fue", "fuego.mp4", "C:\\x\\fuego.mp4").unwrap();
    let contains = rank_match("fue", "mi-fuego.mp4", "C:\\x\\mi-fuego.mp4").unwrap();
    let path = rank_match("fue", "otro.mp4", "C:\\fue\\otro.mp4").unwrap();
    assert!(prefix < contains && contains < path);
    assert_eq!(rank_match("zzz", "otro.mp4", "C:\\x\\otro.mp4"), None);
}
```

En `fs_browser.rs`:

```rust
#[test]
fn matching_filters_and_puts_folders_first() {
    let browser = FsBrowser::for_test(vec![
        entry("fuego.mp4", false),
        entry("Fuego", true),
        entry("agua.mp4", false),
    ]);
    let hits = browser.matching("fue");
    assert_eq!(hits.len(), 2);
    assert!(hits[0].is_dir);
}
```

En `app.rs`:

```rust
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
```

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell recent_folders_dedupe_and_cap`
Expected: FAIL porque `push_recent` no existe.

- [ ] **Step 3: Implementar**

- `WorkspaceState.browser` sigue como está en esta tarea; el valor por defecto se cambia en Task 6.
- `push_recent`: normaliza con `to_string_lossy().to_lowercase()`, elimina la entrada repetida, inserta al inicio y trunca a `MAX_RECENT`.
- `rank_match`: `query.trim()` vacío devuelve `Some(3)`; comparación en minúsculas sobre nombre y ruta.
- `FsBrowser::matching`: filtra por `rank_match.is_some()`, ordena por `(rank, !is_dir, name.to_lowercase())` y devuelve una copia.
- `OmniboxState::default() = { open: false, focus_requested: false, highlight: 0 }`.
- `open_omnibox` pone `open = true`, `focus_requested = true`, `highlight = 0`; `close_omnibox` apaga ambos.
- `escape_action`: `omnibox_open` primero, luego consulta no vacía, luego `windows_open`, luego `StopAll`.
- `is_omnibox_shortcut`: `command && matches!(key, Key::K | Key::F)`.
- En `remember_dir` (browser.rs) llamar a `app.ui_prefs.push_recent(dir)` antes de guardar.

- [ ] **Step 4: Ejecutar y ver el pase**

Run: `cargo test -p osvj-app-shell`
Expected: PASS.

- [ ] **Step 5: Snapshot y ledger**

---

### Task 5: Omnibox en la barra superior

**Files:**
- Create: `crates/app-shell/src/ui/omnibox.rs`
- Modify: `crates/app-shell/src/ui.rs:6-11`, `:281-355`, `:484-539`, `:1036-1143`
- Modify: `crates/app-shell/src/app.rs:1036-1143`
- Test: `crates/app-shell/src/ui/omnibox.rs`

**Interfaces:**
- Consumes: `SearchScope`, `rank_match`, `FsBrowser::matching`, `MediaSearch`, `DndPayload::Browser`, `theme::{popup_frame, font, TextRole}`, `OmniboxState`.
- Produces:
  - `pub(super) fn bar(app: &mut OsvjApp, ui: &mut Ui)`.
  - `pub(super) enum OmniboxTarget { Folder(PathBuf), Media(MediaSource) }` con `Debug, Clone, PartialEq`.
  - `fn target_for_entry(entry: &FsEntry) -> Option<OmniboxTarget>`.
  - `fn activate(app: &mut OsvjApp, target: OmniboxTarget, assign: bool)`.

- [ ] **Step 1: Escribir las pruebas de objetivo**

```rust
#[test]
fn folder_and_media_entries_produce_the_right_target() {
    let folder = FsEntry { path: PathBuf::from("C:\\VJ\\Clips"), name: "Clips".into(), is_dir: true, source: None, size: 0 };
    assert!(matches!(target_for_entry(&folder), Some(OmniboxTarget::Folder(_))));

    let media = FsEntry { path: PathBuf::from("C:\\VJ\\fuego.mp4"), name: "fuego.mp4".into(), is_dir: false, source: Some(MediaSource::Video(PathBuf::from("C:\\VJ\\fuego.mp4"))), size: 1 };
    assert!(matches!(target_for_entry(&media), Some(OmniboxTarget::Media(_))));

    let broken = FsEntry { path: PathBuf::from("C:\\VJ\\nota.txt"), name: "nota.txt".into(), is_dir: false, source: None, size: 1 };
    assert_eq!(target_for_entry(&broken), None);
}
```

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell folder_and_media_entries_produce_the_right_target`
Expected: FAIL porque el módulo no existe.

- [ ] **Step 3: Implementar la caja y el popup**

`bar`:
1. Ancho `ui.available_width().clamp(220.0, 520.0)`; en ventanas menores a 780 px usa `180.0` y oculta el chip de alcance. Alto 28.
2. `TextEdit::singleline(&mut app.search.query).hint_text("Buscar medios o escribir una carpeta…")` con icono de lupa a la izquierda.
3. Chip de alcance con `ui.selectable_value` («Esta carpeta» / «Todo el equipo»); al cambiar, `app.save_settings()`.
4. Si `app.omnibox.focus_requested`, `response.request_focus()` y limpiar la bandera.
5. Abrir el popup si `response.clicked() || response.gained_focus() || app.omnibox.open`.
6. `egui::Popup::from_response(&response).id(Id::unique("omnibox-popup")).open(open).width(520.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).frame(theme::popup_frame()).show(|ui| { ... })`.
7. Guardar el `popup_id` y, tras `show`, si `!egui::Popup::is_id_open(ui.ctx(), popup_id)` poner `app.omnibox.open = false`.

Dentro del popup:
- Sin consulta: sección «Equipo» con `app.fs_browser.roots()`, sección «Recientes» con `app.ui_prefs.browser_recent`, botón «Vaciar recientes».
- Con consulta y alcance `Folder`: `app.fs_browser.matching(query)`.
- Con consulta y alcance `Equipment`: `app.search.results()` filtrados con `rank_match` y mapeados con `media_library::classify_path`.
- Estados: si `app.search.is_busy()` mostrar spinner y «Buscando…»; si no hay resultados, «Sin resultados en {alcance}»; si `app.fs_browser.error()` existe, mostrarlo elidido.
- Cada fila: miniatura 56×32 con `app.fs_browser.thumb(...)`, nombre, tipo y ruta padre. Fila resaltada si coincide con `highlight`.
- Teclado con `ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown/ArrowUp))`, `Enter`, `Tab` y `Esc`. `Enter` con `Modifiers::COMMAND` activa `assign = true`.
- Clic o arrastre: fila con `Sense::click_and_drag()`; al arrastrar un medio, `response.dnd_set_drag_payload(DndPayload::Browser(source))`.
- `activate`: carpeta → `navigate_to` (o `app.fs_browser.navigate` + `app.set_panel_open(Block::Browser, true)`), `push_recent`, `save_settings`; medio → `app.import_browser_source(source)`; si `assign` y hay celda, `app.use_browser_selection()`. Para reutilizar la navegación, cambiar `browser::navigate_to` y `browser::remember_dir` a `pub(super)`.
- Cerrar el popup tras activar.

Integración:
- En `top_bar`, tras `panels_menu(app, ui)`, `ui.add_space(6.0); super::omnibox::bar(app, ui);`.
- En `top_bar_collapsed`, tras `workspace_selector`, la misma llamada con ancho máximo 280.
- En `handle_shortcuts`, **antes** de `if typing { return; }`, detectar `Key::K`/`Key::F` con `is_omnibox_shortcut` y llamar `self.open_omnibox()`.
- En el bloque final de `Escape`, usar `escape_action(self.omnibox.open, self.search.query.trim().is_empty(), self.show_help || self.show_settings)`: `CloseOmnibox` cierra solo el popup; `ClearSearch` limpia `search.query` y cancela la búsqueda; `CloseWindows` cierra Ajustes/Ayuda; `StopAll` conserva el comportamiento actual.
- En `set_workspace`, llamar a `self.close_omnibox()` para que el popup no quede flotando sobre otro espacio.

- [ ] **Step 4: Verificar**

Run: `cargo test -p osvj-app-shell folder_and_media_entries_produce_the_right_target`
Expected: PASS.

Run: `cargo test -p osvj-app-shell`
Expected: PASS.

Run: `cargo clippy -p osvj-app-shell --all-targets -- -D warnings`
Expected: `Finished` sin avisos.

Verificación manual: `Ctrl+K`, buscar en carpeta y en equipo, flechas, `Enter`, `Esc`, arrastrar un resultado a una celda, cambio de espacio.

- [ ] **Step 5: Snapshot y ledger**

---

### Task 6: Panel Navegador opcional y responsivo

**Files:**
- Modify: `crates/app-shell/src/workspace.rs:147-230`, `:476-524`
- Modify: `crates/app-shell/src/ui/browser.rs:92-392`, `:457-480`
- Modify: `crates/app-shell/src/ui.rs:875-919`, `:921-1030` (eliminar `equipment_search`)
- Test: `crates/app-shell/src/workspace.rs`, `crates/app-shell/src/ui/browser.rs`

**Interfaces:**
- Consumes: `metrics::{card_columns, cell_text_chars}`, `theme::{card_frame, font, TextRole}`, `egui::Popup`.
- Produces:
  - `WorkspaceState.browser` con `#[serde(default)]` y `Default` en `false`.
  - `fn roots_button(app: &mut OsvjApp, ui: &mut Ui)`.
  - `fn entry_grid` con 1 o 2 columnas según `card_columns(ui.available_width())`.

- [ ] **Step 1: Escribir las pruebas de visibilidad**

```rust
#[test]
fn fresh_install_hides_the_browser_panel() {
    assert!(!WorkspaceState::default().browser);
    assert!(!WorkspacePrefs::default().active_state().browser);
}

#[test]
fn old_settings_keep_an_explicitly_open_browser() {
    let prefs: WorkspacePrefs = serde_json::from_str(
        r#"{"workspaces":{"classic":{"browser":true}}}"#,
    ).unwrap();
    assert!(prefs.state(Workspace::Classic).browser);
    let empty: WorkspacePrefs = serde_json::from_str("{}").unwrap();
    assert!(!empty.active_state().browser);
}
```

Actualizar `defaults_are_classic_and_visible`: cambiar `assert!(prefs.active_state().browser);` por `assert!(!prefs.active_state().browser);` y renombrar la prueba a `defaults_are_classic_and_hide_browser`.

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell fresh_install_hides_the_browser_panel`
Expected: FAIL porque `browser` sigue en `true`.

- [ ] **Step 3: Implementar**

- `WorkspaceState.browser`: `#[serde(default)]`, `Default` en `false`.
- `browser_panel`: rango `180.0..=420.0` en las dos comprobaciones; `exact_size(150.0)` cuando está plegado.
- `header`: si `ui.available_width() < 260.0`, sustituir las tres pestañas por un botón «⋯» que abre un `egui::Popup::menu` con «Equipo / Biblioteca / Generadores»; en ancho normal se conservan las pestañas.
- Sustituir `roots_row` por `roots_button`: un `egui::Button::new("Equipo ▾")` que abre `egui::Popup::menu(&response)` con las raíces; al pulsar una, `navigate_to`, cerrar el popup y `app.set_panel_open(Block::Browser, true)` si hiciera falta.
- Eliminar `equipment_search_section` de `browser.rs` y la función `equipment_search` de `ui.rs` (ya no tiene llamadores).
- `entry_grid`: `let cols = card_columns(ui.available_width()); let width = ((ui.available_width() - spacing * (cols as f32 - 1.0)) / cols as f32).max(80.0);` y `for row in entries.chunks(cols)`.
- `entry_card`: altura de miniatura `(width - 10.0) * 9.0 / 16.0` con mínimo 32; nombre con `cell_text_chars(width)`; la línea de tipo se oculta si `width < 100.0`.
- `target_card`: si `ui.available_width() < 240.0`, mostrar `C1·C3` en vez de «Capa 1 · Col 3» y un botón compacto «Usar».
- Mantener el filtro de carpeta y las migas.

- [ ] **Step 4: Verificar**

Run: `cargo test -p osvj-app-shell fresh_install_hides_the_browser_panel`
Expected: PASS.

Run: `cargo test -p osvj-app-shell old_settings_keep_an_explicitly_open_browser`
Expected: PASS.

Run: `cargo test -p osvj-app-shell`
Expected: PASS.

Verificación manual: panel a 180 px (1 columna), a 300 px (2 columnas), popup de unidades, navegación y doble clic.

- [ ] **Step 5: Snapshot y ledger**

---

### Task 7: Paneles, ventanas y pie responsivos

**Files:**
- Modify: `crates/app-shell/src/ui.rs:635-872` (recursos/pie), `:1285-1464` (tarjetas de capa), `:1875-2005` (monitores), `:2112-2200` (Ajustes/Ayuda)
- Modify: `crates/app-shell/src/ui/free.rs:15-160`
- Modify: `crates/app-shell/src/workspace.rs:420-426` (mínimo de Libre)
- Test: `crates/app-shell/src/ui/metrics.rs`, `crates/app-shell/src/ui/free.rs`

**Interfaces:**
- Consumes: `metrics::{compact_footer, layer_card_compact, FooterMode}`.
- Produces:
  - `FreeLayout`/`free::draw` con `min_size(vec2(200.0, 70.0))` y título elidido cuando el ancho guardado es menor a 240.
  - `footer_chip` no movable/interactable y con modo `Full`/`Compact`/`Minimal`.

- [ ] **Step 1: Escribir las pruebas de modo**

En `metrics.rs` ya están `compact_footer` y `layer_card_compact`. Añadir en `free.rs`:

```rust
#[test]
fn footer_mode_uses_the_screen_width() {
    assert_eq!(compact_footer(800.0), FooterMode::Full);
    assert_eq!(compact_footer(420.0), FooterMode::Compact);
    assert_eq!(compact_footer(300.0), FooterMode::Minimal);
}
```

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell footer_mode_uses_the_screen_width`
Expected: FAIL si `FooterMode` no está importado en `free.rs`.

- [ ] **Step 3: Implementar**

- `free.rs`: `min_size(vec2(200.0, 70.0))`; título `ellipsize(block.label(), 18)` si `stored.width() < 240.0`; `footer_chip` usa `.movable(false).interactable(false)` y elige `FooterMode` con `ui.ctx().screen_rect().width()`; en `Compact` muestra `CPU`, `RAM`, `FPS` abreviados; en `Minimal` solo los números.
- `layer_card`: si `layer_card_compact(width)`, altura 76, sin sliders de opacidad/mezcla/crossfade; conserva C#, nombre, Ver y Solo.
- `monitors`: si `ui.available_width() < 420.0`, los botones usan «Comp», «Prev», «Sal»; el `on_hover_text` conserva el nombre completo.
- `resources_content`: usar `ui.horizontal_wrapped` para CPU/RAM/FPS y el estado; nada de `ui.horizontal` rígido.
- `panel_header`: `ellipsize(title, ((ui.available_width() - 24.0) / 6.0).max(6.0) as usize)`.
- Ajustes/Ayuda: `default_width(520.0)`, `max_height(640.0)` y scroll interno si el contenido excede.
- Actualizar `minimum_size` de `FreeLayout` a `(200.0, 70.0)` para que el mosaico no imponga 160 de alto.

- [ ] **Step 4: Verificar**

Run: `cargo test -p osvj-app-shell footer_mode_uses_the_screen_width`
Expected: PASS.

Run: `cargo test -p osvj-app-shell`
Expected: PASS.

Verificación manual: ventana Libre a 200×70, panel de capas estrecho, monitores en ventana angosta, pie con ancho reducido.

- [ ] **Step 5: Snapshot y ledger**

---

### Task 8: Popups transitorios y consistencia visual

**Files:**
- Modify: `crates/app-shell/src/ui/browser.rs:398-428` (inspector)
- Modify: `crates/app-shell/src/ui.rs:556-633` (menús), `:2112-2200` (ventanas)
- Modify: `crates/app-shell/src/ui/grid.rs:281-299` (menú contextual)
- Test: `crates/app-shell/src/theme.rs`

**Interfaces:**
- Consumes: `theme::popup_frame`, `egui::Popup`, `PopupCloseBehavior`.
- Produces:
  - `fn inspector_button(app: &mut OsvjApp, ui: &mut Ui)` que abre el inspector en popup anclado.
  - `fn inspector_anchor(rects: &[((usize, usize), Rect)], selected: Option<(usize, usize)>) -> Option<Rect>`.
  - Menús Archivo/Paneles y contextuales con el mismo `popup_frame`.

- [ ] **Step 1: Escribir la prueba del ancla del inspector**

```rust
#[test]
fn inspector_anchor_finds_the_selected_cell() {
    let rects = vec![
        ((0, 0), Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0))),
        ((1, 2), Rect::from_min_size(pos2(20.0, 30.0), vec2(40.0, 50.0))),
    ];
    assert_eq!(
        inspector_anchor(&rects, Some((1, 2))),
        Some(Rect::from_min_size(pos2(20.0, 30.0), vec2(40.0, 50.0)))
    );
    assert_eq!(inspector_anchor(&rects, Some((9, 9))), None);
    assert_eq!(inspector_anchor(&rects, None), None);
}
```

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell inspector_anchor_finds_the_selected_cell`
Expected: FAIL porque `inspector_anchor` no existe.

- [ ] **Step 3: Implementar**

- En `browser.rs`, sustituir el `CollapsingHeader` «Clip de la celda seleccionada» por un `Button::new("Inspector")`; al pulsarlo, `egui::Popup::from_response(&response).id(...).width(360.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).frame(theme::popup_frame()).show(|ui| clip_inspector(app, ui))`.
- Implementar `inspector_anchor` y usarlo para colocar el popup del menú contextual de la rejilla sobre el rect de la celda seleccionada; si no hay ancla, no se abre.
- El popup se cierra con `Esc` (el `escape_action` de Task 5 ya lo gestiona) y con clic fuera.
- En `panels_menu`, el submenú «Bloques» sigue siendo popup; no convertirlo en sección inline.
- En `grid.rs`, el menú contextual existente se mantiene; añadir «Inspector…» solo si ya hay una celda seleccionada, abriendo el mismo popup mediante un `bool` de estado (`app.show_clip_inspector`) y un ancla al rect de la celda seleccionada.
- Pestañas activas con subrayado naranja: `workspace_selector` y `tab_button` pintan una línea de 2 px bajo la etiqueta activa en vez de depender solo del fondo.
- Revisar que ningún `CollapsingHeader` quede en el flujo del navegador; los que sean contenido estático (p. ej. ajustes) pueden quedarse.

- [ ] **Step 4: Verificar**

Run: `cargo test -p osvj-app-shell inspector_anchor_finds_the_selected_cell`
Expected: PASS.

Run: `cargo test -p osvj-app-shell`
Expected: PASS.

Verificación manual: abrir inspector, `Esc`, clic fuera, abrir menús Archivo/Paneles, comprobar que no desplazan el layout.

- [ ] **Step 5: Snapshot y ledger**

---

### Task 9: Versión 0.8.0, documentación y paquete

**Files:**
- Modify: `Cargo.toml:8`
- Modify: `README.md`, `docs/QUICKSTART.md`
- Create: `dist/NOVEDADES-v0.8.txt`
- Modify: `dist/Guia-rapida.md` (copia exacta de `docs/QUICKSTART.md`)
- Modify: `dist/LEEME - Como empezar.txt`
- Modify: `.superpowers/sdd/2026-12-13-ui-fresca-omnibox/progress.md`

**Interfaces:**
- Consumes: todo lo anterior.
- Produces: `OSVJ.exe` y `OSVJ-0.8-win64.zip` en `dist\` y en la raíz.

- [ ] **Step 1: Actualizar versión y textos**

`Cargo.toml`: `version = "0.8.0"`. `README.md`: mencionar omnibox, popups y responsividad. `docs/QUICKSTART.md`: sección de atajos (`Ctrl+K`/`Ctrl+F`, `Esc`), búsqueda por alcance, popups y redimensionado. `dist/NOVEDADES-v0.8.txt`: lista de novedades y correcciones. Copiar la guía a `dist/Guia-rapida.md`.

- [ ] **Step 2: Compilar release**

Run: `cargo build --release`
Expected: `Finished` sin errores.

- [ ] **Step 3: Copiar el ejecutable y ejecutar el autodiagnóstico**

Localizar el binario con `Get-ChildItem target\release\*.exe`; copiarlo a `dist\OSVJ.exe`. Ejecutar:

`Start-Process -FilePath "dist\OSVJ.exe" -ArgumentList "--selftest" -WorkingDirectory (Get-Location) -Wait -PassThru -WindowStyle Hidden`

Expected: `ExitCode 0` y `dist\selftest.txt` con `OpenSource VJ 0.8.0`.

- [ ] **Step 4: Empaquetar y verificar**

Run: `Compress-Archive -Path "dist\*" -DestinationPath "OSVJ-0.8-win64.zip" -Force`
Expected: ZIP creado sin carpeta `dist` envolvente.

Extraer a una carpeta temporal y repetir el `--selftest`; Expected: código 0.

Calcular tamaños y SHA256 de `dist\OSVJ.exe` y `OSVJ-0.8-win64.zip` y anotarlos en el ledger.

- [ ] **Step 5: Snapshot y ledger**

---

### Task 10: Verificación final y revisión de rama

**Files:**
- Modify: `docs/superpowers/specs/2026-12-13-ui-fresca-omnibox-design.md` solo si la revisión descubre una contradicción.
- Modify: `.superpowers/sdd/2026-12-13-ui-fresca-omnibox/progress.md`

**Interfaces:**
- Consumes: todo el trabajo.
- Produces: informe final con veredicto y paquete de revisión.

- [ ] **Step 1: Verificación automática completa**

Run: `cargo fmt --all -- --check`
Expected: sin diferencias.

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: `Finished` sin avisos.

Run: `cargo test --workspace`
Expected: todos los tests en verde (140 existentes + nuevos; 0 fallos).

- [ ] **Step 2: Verificación manual guiada**

Revisar y anotar: cuatro espacios; omnibox en carpeta y equipo; teclado; arrastre a celda; popups con `Esc`/clic fuera; panel a 180 px; rejilla baja; ventana Libre 200×70; ventana angosta; reproducción, preview y salida sin cambios.

- [ ] **Step 3: Paquete de revisión**

Generar `snapshots/final` y `final-review-package.diff` con `review-package.ps1`; revisar los diffs de todas las tareas. Corregir cualquier Critical/Important y dejar los menores en el ledger.

- [ ] **Step 4: Cierre**

Actualizar `progress.md` con estado final, hashes, verificación manual pendiente y menores diferidos. Escribir `task-10-report.md` con el veredicto «Ready to release».

- [ ] **Step 5: Snapshot final**

Guardar `snapshots/final-fix` si hubo correcciones.
