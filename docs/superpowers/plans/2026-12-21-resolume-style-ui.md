# Interfaz tipo Resolume Arena Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (ejecución nativa) o superpowers:subagent-driven-development. Los pasos usan casillas (`- [ ]`) para seguimiento.

**Goal:** Dejar OSVJ 0.9.0 con la disposición de trabajo de Resolume Arena (capas como filas, columnas como disparadores, previa y en vivo, inspector, navegador a la izquierda), textos claros en español y todo funcional y verificado en ventana nativa.

**Architecture:** La interfaz es una capa sobre el motor, que no cambia. Se reorganiza `ui.rs` en disposiciones: el 0.8 ya aporta tokens (`theme.rs`), métricas (`ui/metrics.rs`), rejilla responsiva (`ui/grid.rs`) y omnibox (`ui/omnibox.rs`); este plan los conserva y completa lo que el 0.8 dejó pendiente.

**Tech Stack:** Rust, eframe/egui 0.38 (`eframe::egui`), serde, el motor existente sin cambios.

**Spec:** `docs/superpowers/specs/2026-12-21-resolume-style-ui-design.md`. Sustituye al plan `docs/superpowers/plans/2026-12-13-ui-fresca-omnibox.md`: sus tareas 6, 7, 8 y 9 se integran aquí y sus tareas 1 a 5 se conservan como base.

## Global Constraints

- Marca `OpenSource VJ` / `OSVJ`, extensión `.osvj`, interfaz y documentación en español.
- Windows x64, doble clic, sin instalación; `ffmpeg` dentro de `dist\ffmpeg`; sin ventanas de consola.
- Nada se reproduce al arrancar.
- Sin dependencias nuevas; `osvj-app-shell` usa `eframe::egui`.
- No se tocan el motor de vídeo, la conversión DXV, la grabación ni las salidas.
- `settings.json` de 0.7 se lee sin migración manual: todo campo nuevo lleva `#[serde(default)]`.
- Atajos de 0.7 se conservan: `1`–`8` disparan columnas, `Espacio` reloj, `B` negro, `A` piloto, `Esc` por niveles.
- No se afirma compatibilidad con Resolume en la interfaz ni en la documentación (SPEC §120).
- Sin commits (el repositorio no tiene HEAD ni identidad). Sin `git clean` ni `git reset`.
- Versión final `0.9.0`; `dist\` y ZIP solo se generan en la tarea 10.

## Review Focus

1. Ventana por debajo del mínimo (`1280×700`): la disposición no se rompe ni se solapan controles.
2. Carpeta vacía o sin medios: la rejilla, el navegador y el omnibox muestran estado vacío, no pánico.
3. Cambio de espacio con el inspector o el omnibox abiertos: se cierran sin dejar foco ni popup flotando.
4. `settings.json` de 0.7 o con valores desconocidos: se carga con valores por defecto sin error.
5. `ffmpeg` ausente: la interfaz avisa y sigue funcionando sin vídeo convertido.

Cada línea tiene su prueba en la tarea que posee el código (ver tareas 2, 4, 6, 8 y 9).

---

### Task 1: Línea base y verificación inicial

**Files:**
- Test: `crates/app-shell/src/workspace.rs` (ya existente)

**Interfaces:**
- Consumes: estado actual de 0.8 (tareas 1–5 del plan anterior).
- Produces: snapshot `snapshots/0.8-base`, lista de fallos conocidos.

- [ ] **Step 1: Tomar snapshot del árbol actual**

Run: `powershell -NoProfile -ExecutionPolicy Bypass -File ".superpowers\sdd\2026-12-13-ui-fresca-omnibox\snapshot.ps1" ".superpowers\sdd\2026-12-21-resolume\snapshots\0.8-base"`
Expected: `snapshot: ...\snapshots\0.8-base`

- [ ] **Step 2: Verificar que el árbol compila y pasa las pruebas**

Run: `cargo test -p osvj-app-shell`
Expected: `88 passed; 0 failed`

Run: `cargo clippy -p osvj-app-shell --all-targets -- -D warnings`
Expected: `Finished` sin avisos.

- [ ] **Step 3: Registrar en el ledger lo que queda de 0.8**

Anotar en `.superpowers/sdd/2026-12-21-resolume/progress.md`: tareas 1–4 aprobadas; tarea 5 con prueba manual pendiente; tareas 6–9 del plan anterior integradas en las tareas 5–9 de este plan.

### Task 2: Modelo de la rejilla y el disparo

**Files:**
- Read: `crates/app-shell/src/ui/grid.rs`, `crates/app-shell/src/engine.rs`, `crates/project-model/src/lib.rs`
- Test: `crates/app-shell/src/ui/grid.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Consumes: `Composition` y sus capas/celdas existentes.
- Produces: `fn cell_position(layer: usize, column: usize) -> CellPos` y el par inverso `fn cell_at_position(pos: CellPos) -> Option<(usize, usize)>`, con `pub(super) struct CellPos { pub layer: usize, pub column: usize }`.

- [ ] **Step 1: Escribir la prueba de posición**

```rust
#[test]
fn cell_position_round_trips_layer_and_column() {
    for layer in 0..4 {
        for column in 0..8 {
            let pos = cell_position(layer, column);
            assert_eq!(cell_at_position(pos), Some((layer, column)));
        }
    }
    assert_eq!(cell_at_position(CellPos { layer: 9, column: 0 }), None);
}
```

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell cell_position_round_trips_layer_and_column`
Expected: FAIL, `cell_position` no existe.

- [ ] **Step 3: Implementar las funciones**

Las capas son filas y las columnas son disparadores, igual que en la rejilla actual de 8 columnas. Implementar en `grid.rs` con las dimensiones de `Composition` (4 capas, 8 columnas) como constantes ya usadas.

- [ ] **Step 4: Ejecutar y ver el paso**

Run: `cargo test -p osvj-app-shell cell_position_round_trips_layer_and_column`
Expected: PASS.

### Task 3: Disposición Resolume (matriz, previa y en vivo, inspector)

**Files:**
- Modify: `crates/app-shell/src/ui.rs` (funciones `layout_classic`, `layout_mixer`, `layout_tabs`, `center`, `clip_grid_panel`, `layers_panel`, `dock_panel`)
- Test: `crates/app-shell/src/workspace.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Consumes: `grid::draw`, `layers_strip`, `monitors`, `browser_panel`, `WorkspacePrefs`.
- Produces: `fn layout_resolume(app: &mut OsvjApp, ui: &mut Ui)` que reemplaza `layout_classic` como disposición por defecto; `Workspace::Classic` mantiene su nombre en `settings.json`.

- [ ] **Step 1: Escribir la prueba de disposición por defecto**

```rust
#[test]
fn default_layout_is_the_resolume_matrix() {
    let prefs = WorkspacePrefs::default();
    assert_eq!(prefs.active_state().block_layout(), BlockLayout::Matrix);
}
```

- [ ] **Step 2: Ejecutar y ver el fallo**

Run: `cargo test -p osvj-app-shell default_layout_is_the_resolume_matrix`
Expected: FAIL, `BlockLayout` no existe.

- [ ] **Step 3: Implementar**

`layout_resolume` coloca: barra superior de transporte (reloj, BPM, reproducir, negro, piloto); navegador a la izquierda; previa y en vivo en el centro; matriz de clips (capas en filas, columnas en la cuadrícula) abajo; inspector a la derecha como popup anclado a la celda seleccionada. Las pestañas de dock solo sobreviven en Pestañas.

- [ ] **Step 4: Verificar**

Run: `cargo test -p osvj-app-shell`
Expected: todas pasan.

Verificación manual en ventana: la disposición por defecto muestra matriz, previa y en vivo, y navegador. Registrar la captura en el ledger.

### Task 4: Textos y etiquetas claras en español

**Files:**
- Modify: `crates/app-shell/src/ui.rs`, `crates/app-shell/src/ui/browser.rs`, `crates/app-shell/src/ui/grid.rs`, `crates/app-shell/src/ui/free.rs`
- Create: `crates/app-shell/src/ui/labels.rs`
- Test: `crates/app-shell/src/ui/labels.rs`

**Interfaces:**
- Consumes: tokens de `theme.rs`.
- Produces: `pub(crate) const` con las etiquetas visibles (`LABEL_CLIP_MATRIX`, `LABEL_LAYERS`, `LABEL_PREVIEW`, `LABEL_LIVE`, `LABEL_INSPECTOR`, `LABEL_BROWSER`, `LABEL_TRANSPORT`) y `pub(crate) fn no_english_labels() -> Vec<&'static str>`.

- [ ] **Step 1: Escribir la prueba de glosario**

```rust
#[test]
fn visible_labels_are_spanish() {
    let labels = [LABEL_CLIP_MATRIX, LABEL_LAYERS, LABEL_PREVIEW, LABEL_LIVE, LABEL_INSPECTOR, LABEL_BROWSER, LABEL_TRANSPORT];
    for label in labels {
        assert!(!label.is_empty());
        assert!(!["Layer", "Clip", "Preview", "Browser", "Live"].contains(&label));
    }
}
```

- [ ] **Step 2: Ejecutar y ver el fallo**
- [ ] **Step 3: Implementar** las constantes y reemplazar los textos correspondientes en la interfaz; revisar tooltips de la barra superior y del navegador.
- [ ] **Step 4: Verificar** con `cargo test -p osvj-app-shell visible_labels_are_spanish` (PASS) y revisión visual de la barra superior.

### Task 5: Cerrar el omnibox (tarea 5 del plan anterior)

**Files:**
- Modify: `crates/app-shell/src/ui/omnibox.rs`
- Test: `crates/app-shell/src/ui/omnibox.rs` (existentes)

**Interfaces:**
- Consumes: `OmniboxState`, `take_omnibox_shortcut`, `capture_popup_keys`.
- Produces: sin API nueva.

- [ ] **Step 1: Ejecutar las pruebas del omnibox**

Run: `cargo test -p osvj-app-shell --lib omnibox`
Expected: `9 passed`.

- [ ] **Step 2: Verificar en ventana nativa**

Con `target\debug\OSVJ.exe` (ya compilado): `fuego` → `Ctrl+K` → `x` debe dejar `x`. Repetir con `Ctrl+K` triple, flechas con el ratón quieto, `Enter`, `Esc` por niveles, cambio de espacio y clic fuera. Registrar cada resultado en el ledger. Este paso es bloqueante.

### Task 6: Navegador opcional y responsivo (tarea 6 del plan anterior)

**Files:**
- Modify: `crates/app-shell/src/workspace.rs` (`WorkspaceState.browser`, default `false`), `crates/app-shell/src/ui/browser.rs`, `crates/app-shell/src/ui.rs` (`roots_button`, `equipment_search` eliminado)
- Test: `crates/app-shell/src/workspace.rs`, `crates/app-shell/src/ui/browser.rs`

**Interfaces:**
- Consumes: `metrics::{card_columns, cell_text_chars}`, `theme::{card_frame, font, TextRole}`, `egui::Popup`.
- Produces: `fn roots_button(app: &mut OsvjApp, ui: &mut Ui)`, `fn entry_grid` con 1 o 2 columnas.

- [ ] **Step 1: Escribir las pruebas de visibilidad**

```rust
#[test]
fn fresh_install_hides_the_browser_panel() {
    assert!(!WorkspaceState::default().browser);
    assert!(!WorkspacePrefs::default().active_state().browser);
}

#[test]
fn old_settings_keep_an_explicitly_open_browser() {
    let prefs: WorkspacePrefs = serde_json::from_str(r#"{"workspaces":{"classic":{"browser":true}}}"#).unwrap();
    assert!(prefs.state(Workspace::Classic).browser);
    let empty: WorkspacePrefs = serde_json::from_str("{}").unwrap();
    assert!(!empty.active_state().browser);
}
```

- [ ] **Step 2: Ejecutar y ver el fallo** (`cargo test -p osvj-app-shell fresh_install_hides_the_browser_panel` → FAIL)
- [ ] **Step 3: Implementar** según la tarea 6 del plan anterior; actualizar `defaults_are_classic_and_visible` a `defaults_are_classic_and_hide_browser`.
- [ ] **Step 4: Verificar** las dos pruebas (PASS) y `cargo test -p osvj-app-shell`.

### Task 7: Paneles, ventanas y pie responsivos (tarea 7 del plan anterior)

**Files:**
- Modify: `crates/app-shell/src/ui/free.rs`, `crates/app-shell/src/ui.rs` (`status_content`, pie), `crates/app-shell/src/workspace.rs`
- Test: `crates/app-shell/src/ui/metrics.rs` (existentes), `crates/app-shell/src/ui/free.rs`

**Interfaces:**
- Consumes: `metrics::{layer_card_compact, compact_footer, FooterMode}`.
- Produces: sin API nueva; mínimo de ventana Libre `(200,70)` salvo Recursos `(240,80)`, según la decisión registrada en el ledger.

- [ ] **Step 1: Escribir la prueba de mínimos** (`free_windows_respect_minimums`: ventana Libre no baja de `(200,70)`, Recursos de `(240,80)`).
- [ ] **Step 2: Ejecutar y ver el fallo.**
- [ ] **Step 3: Implementar** el pie compacto y el chip de Libre.
- [ ] **Step 4: Verificar** con `cargo test -p osvj-app-shell` y en ventana a 1280×700.

### Task 8: Popups transitorios e inspector (tarea 8 del plan anterior)

**Files:**
- Modify: `crates/app-shell/src/ui.rs` (`clip_inspector`, menús), `crates/app-shell/src/ui/grid.rs`
- Test: `crates/app-shell/src/ui/grid.rs` (`inspector_anchor`)

**Interfaces:**
- Consumes: `theme::popup_frame`, `theme::TextRole`, `egui::Popup`.
- Produces: `fn inspector_anchor(rects: &[Rect], selected: usize) -> Option<Rect>`.

- [ ] **Step 1: Escribir la prueba de ancla** (`inspector_anchor_uses_last_matching_cell`: con dos coincidencias devuelve la última; sin coincidencia devuelve `None`).
- [ ] **Step 2: Ejecutar y ver el fallo.**
- [ ] **Step 3: Implementar** los menús y el inspector como popup anclado (`egui::Popup::from_response`).
- [ ] **Step 4: Verificar** la prueba (PASS) y en ventana: el inspector no empuja el layout.

### Task 9: Versión 0.9.0, documentación y paquete

**Files:**
- Modify: `Cargo.toml` (`version = "0.9.0"`), `docs/QUICKSTART.md`, `docs/CONTROL.md`, `README.md`
- Create: `dist/NOVEDADES-v0.9.txt`, `dist/Guia-rapida.md` (copia de `docs/QUICKSTART.md`)
- Test: `crates/app-shell/src/selftest.rs` (informa `0.9.0`)

**Interfaces:**
- Consumes: `APP_VERSION`.
- Produces: `--selftest` que escribe `OpenSource VJ 0.9.0`.

- [ ] **Step 1: Escribir la prueba de versión** (`selftest_reports_the_current_version`: el texto contiene `0.9.0`).
- [ ] **Step 2: Ejecutar y ver el fallo.**
- [ ] **Step 3: Subir la versión y actualizar la documentación en español.**
- [ ] **Step 4: Verificar** con `cargo test --workspace`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`.

### Task 10: Verificación final y entrega

**Files:**
- Read: todo lo anterior.
- Create: `dist/OSVJ.exe`, `OSVJ-0.9-win64.zip`.

**Interfaces:**
- Produces: artefactos con hashes registrados en el ledger.

- [ ] **Step 1: Suite completa**

Run: `cargo test --workspace`
Expected: 0 fallos.

- [ ] **Step 2: Autodiagnóstico**

Run: `dist\OSVJ.exe --selftest`
Expected: `OpenSource VJ 0.9.0 — autodiagnóstico` sin errores.

- [ ] **Step 3: Pasada manual completa en ventana nativa**

Checklist: `Ctrl+K` (triple y sostenido), búsqueda en ambos alcances, flechas con ratón quieto y fuera, `Enter`/`Ctrl+Enter` con y sin resultados, `Esc` por niveles, arrastre a celda, cambio de espacio, clic fuera, ventana de 1280×700 y barra plegada. Cada punto con captura o resultado en el ledger. Si alguno falla, se corrige y se repite.

- [ ] **Step 4: Empaquetar y registrar hashes**

Run: `Compress-Archive -Path "dist\*" -DestinationPath "OSVJ-0.9-win64.zip"`
Expected: ZIP creado; hashes SHA-256 de `OSVJ.exe` y del ZIP en el ledger.

---

## Self-Review

1. **Cobertura del spec:** cada objetivo tiene tarea: matriz y flujo (2, 3), textos (4), omnibox (5), navegador (6), responsivo (7), popups (8), versión y paquete (9, 10). Anti-objetivos (copia exacta, cambio de atajos) se respetan en Global Constraints.
2. **Pasos:** las tareas 2 y 3 son las que más decisiones dejan abiertas; el ledger debe registrar cómo se resolvió la disposición de cada bloque antes de programar la tarea 3.
3. **Tipos:** `CellPos`, `cell_position`, `cell_at_position`, `BlockLayout`, `layout_resolume` se usan igual en todas las tareas donde aparecen.
4. **Review Focus:** cada línea tiene prueba o verificación manual en la tarea que la posee.
5. **Proporción:** plan más corto que el código que describe; las decisiones de disposición quedan en la tarea 3.
