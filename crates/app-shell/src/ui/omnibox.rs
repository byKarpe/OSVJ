//! Omnibox de la barra superior: caja de búsqueda y popup de salto rápido.
//!
//! Solo dibuja y activa objetivos sobre [`OsvjApp`]; la búsqueda en segundo
//! plano la avanza `ui::draw` una vez por fotograma y esta caja reutiliza el
//! mismo `MediaSearch` y el navegador de carpetas ya existentes. El arrastre
//! de un medio usa el mismo `DndPayload::Browser` que el navegador lateral.

use super::browser;
use super::{ellipsize, uv01};
use crate::app::{DndPayload, OsvjApp};
use crate::fs_browser::FsEntry;
use crate::i18n::t;
use crate::search::rank_match;
use crate::theme::{self, ORANGE_DIM, SUNKEN, TEXT, TEXT_FAINT, YELLOW};
use crate::workspace::{Block, SearchScope};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Id, Key, Layout, Modifiers, RichText, Sense, Stroke, Ui,
    vec2,
};
use project_model::MediaSource;
use std::path::PathBuf;

/// Destino de una fila del popup: una carpeta o un medio importable.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum OmniboxTarget {
    /// Carpeta a la que navegar en el navegador.
    Folder(PathBuf),
    /// Medio a importar en la biblioteca.
    Media(MediaSource),
}

/// Objetivo de una entrada: carpeta si lo es, medio si fue reconocido y
/// `None` en cualquier otro caso (fichero no reconocido).
fn target_for_entry(entry: &FsEntry) -> Option<OmniboxTarget> {
    if entry.is_dir {
        Some(OmniboxTarget::Folder(entry.path.clone()))
    } else {
        entry.source.clone().map(OmniboxTarget::Media)
    }
}

/// Activa un objetivo y cierra el popup: una carpeta navega y abre el panel
/// Navegador; un medio se importa y, con `assign`, se coloca en la celda
/// activa si la hay.
fn activate(app: &mut OsvjApp, target: OmniboxTarget, assign: bool) {
    match target {
        OmniboxTarget::Folder(path) => {
            browser::navigate_to(app, path.clone());
            app.set_panel_open(Block::Browser, true);
            // Aunque `navigate_to` no haga nada si ya estamos en esa carpeta
            // (p. ej. tras vaciar recientes), la carpeta queda registrada.
            app.ui_prefs.push_recent(path);
            app.save_settings();
        }
        OmniboxTarget::Media(source) => {
            app.import_browser_source(source);
            if assign && app.selected_cell.is_some() {
                app.use_browser_selection();
            }
        }
    }
    app.close_omnibox();
}

/// Fila ya resuelta del popup, con el texto listo para pintar.
struct OmniboxRow {
    target: OmniboxTarget,
    name: String,
    kind: &'static str,
    parent: String,
    path: PathBuf,
    is_video: bool,
    is_dir: bool,
}

/// Fila a partir de una entrada del navegador o de la búsqueda en equipo.
fn row_for_entry(entry: &FsEntry) -> Option<OmniboxRow> {
    let target = target_for_entry(entry)?;
    let parent = entry
        .path
        .parent()
        .map(|p| p.display().to_string())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| entry.path.display().to_string());
    Some(OmniboxRow {
        target,
        name: entry.name.clone(),
        kind: if entry.is_dir {
            t("carpeta")
        } else {
            source_kind(entry.source.as_ref())
        },
        parent,
        path: entry.path.clone(),
        is_video: matches!(entry.source, Some(MediaSource::Video(_))),
        is_dir: entry.is_dir,
    })
}

/// Etiqueta del tipo de medio, igual que en las tarjetas del navegador.
fn source_kind(source: Option<&MediaSource>) -> &'static str {
    match source {
        Some(MediaSource::Image(_)) => t("imagen"),
        Some(MediaSource::Animated(_)) => t("GIF animado"),
        Some(MediaSource::Sequence { .. }) => t("secuencia"),
        Some(MediaSource::Video(_)) => t("vídeo"),
        Some(MediaSource::Audio(_)) => t("audio"),
        Some(MediaSource::Builtin(_)) | None => t("medio"),
    }
}

fn scope_label(scope: SearchScope) -> &'static str {
    match scope {
        SearchScope::Folder => t("Esta carpeta"),
        SearchScope::Equipment => t("Todo el equipo"),
    }
}

/// Teclas del popup ya consumidas antes de mostrar la caja.
///
/// El `TextEdit` lee los eventos filtrados sin consumirlos, así que si el
/// popup los consumiera después (como hace `CompletionPopup` al revés),
/// la caja ya habría actuado: movido el cursor con las flechas, entregado
/// el foco con `Enter` o borrado con `Ctrl+K`. Consumirlas antes, al
/// abrir, deja la caja al margen y el popup es su único dueño.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct PopupKeys {
    down: bool,
    up: bool,
    tab: bool,
    escape: bool,
    /// `Some(true)` para `Ctrl+Enter` (asignar), `Some(false)` para `Enter`.
    enter_assign: Option<bool>,
}

/// Consume las teclas del popup del estado de entrada de este fotograma.
fn capture_popup_keys(ui: &mut Ui) -> PopupKeys {
    ui.input_mut(|i| {
        // `Ctrl+Enter` antes que `Enter`: `Modifiers::NONE` también casa
        // con Ctrl al comparar lógicamente.
        let enter_assign = if i.consume_key(Modifiers::COMMAND, Key::Enter) {
            Some(true)
        } else if i.consume_key(Modifiers::NONE, Key::Enter) {
            Some(false)
        } else {
            None
        };
        PopupKeys {
            down: i.consume_key(Modifiers::NONE, Key::ArrowDown),
            up: i.consume_key(Modifiers::NONE, Key::ArrowUp),
            tab: i.consume_key(Modifiers::NONE, Key::Tab),
            escape: i.consume_key(Modifiers::NONE, Key::Escape),
            enter_assign,
        }
    })
}

/// Resaltado tras las flechas, acotado a `rows_len` (0 si no hay filas).
fn moved_highlight(highlight: usize, rows_len: usize, down: bool, up: bool) -> usize {
    if rows_len == 0 {
        return 0;
    }
    let bounded = highlight.min(rows_len - 1);
    if down {
        bounded.saturating_add(1).min(rows_len - 1)
    } else if up {
        bounded.saturating_sub(1)
    } else {
        bounded
    }
}

/// Resaltado tras pasar el ratón sobre una fila: solo manda si el puntero
/// se movió este fotograma; un puntero quieto no pisa las flechas.
fn hover_highlight(current: usize, index: usize, hovered: bool, pointer_moved: bool) -> usize {
    if hovered && pointer_moved {
        index
    } else {
        current
    }
}

/// Filas del popup y cuántas forman la sección «Equipo» (sin consulta).
///
/// Sin consulta: raíces del sistema y carpetas recientes. Con consulta y
/// alcance `Folder`: coincidencias de la carpeta actual; con alcance
/// `Equipment`: resultados en segundo plano ordenados por [`rank_match`].
fn build_rows(app: &OsvjApp) -> (Vec<OmniboxRow>, usize) {
    let query = app.search.query.trim();
    if query.is_empty() {
        let mut rows: Vec<OmniboxRow> = app
            .fs_browser
            .roots()
            .iter()
            .filter_map(|root| {
                row_for_entry(&FsEntry {
                    path: root.path.clone(),
                    name: root.label.clone(),
                    is_dir: true,
                    source: None,
                    size: 0,
                })
            })
            .collect();
        for row in &mut rows {
            row.kind = t("equipo");
        }
        let equipment = rows.len();
        rows.extend(app.ui_prefs.browser_recent.iter().filter_map(|path| {
            row_for_entry(&FsEntry {
                path: path.clone(),
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string()),
                is_dir: true,
                source: None,
                size: 0,
            })
        }));
        return (rows, equipment);
    }

    if app.ui_prefs.search_scope == SearchScope::Folder {
        let rows: Vec<OmniboxRow> = app
            .fs_browser
            .matching(query)
            .iter()
            .filter_map(row_for_entry)
            .collect();
        let len = rows.len();
        return (rows, len);
    }

    let mut ranked: Vec<(u32, String, PathBuf)> = app
        .search
        .results()
        .iter()
        .filter_map(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            let rank = rank_match(query, &name, &path.to_string_lossy())?;
            Some((rank, name.to_lowercase(), path.clone()))
        })
        .collect();
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let rows: Vec<OmniboxRow> = ranked
        .into_iter()
        .filter_map(|(_, _, path)| {
            let source = media_library::classify_path(&path)?;
            row_for_entry(&FsEntry {
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string()),
                path,
                is_dir: false,
                source: Some(source),
                size: 0,
            })
        })
        .collect();
    let len = rows.len();
    (rows, len)
}

/// Caja del omnibox con su popup, para la barra superior (normal o plegada).
pub(super) fn bar(app: &mut OsvjApp, ui: &mut Ui) {
    let screen_w = ui.ctx().viewport_rect().width();
    let compact = screen_w < 780.0;
    let max_w = if app.ui_prefs.top_bar_collapsed {
        280.0
    } else {
        520.0
    };
    let width = if compact {
        180.0
    } else {
        ui.available_width().clamp(220.0, max_w)
    };

    // Con el popup abierto (o recién pedido, p. ej. por Ctrl+K), sus teclas
    // se consumen antes de que la caja las vea; ver `capture_popup_keys`.
    let keys = if app.omnibox.open || app.omnibox.focus_requested {
        capture_popup_keys(ui)
    } else {
        PopupKeys::default()
    };

    // Id estable para la caja: con el automático, el widget enfocado y el
    // estado persistido pueden no coincidir entre fotogramas, y la
    // selección de Ctrl+K repetido se perdería en silencio.
    let text_id = Id::unique(t("omnibox-text"));
    if app.omnibox.focus_requested {
        app.omnibox.focus_requested = false;
        // Si ya estaba enfocado, Ctrl+K selecciona el texto sin tocar el
        // resaltado. Debe quedar guardado antes de mostrar la caja: si el
        // texto tecleado llega en el mismo pase que el atajo (lote de
        // SendKeys), la caja inserta al mostrarse y reemplazaría sobre un
        // cursor al final si la selección se aplicara después.
        let already_focused =
            ui.ctx().input(|i| i.focused) && ui.memory(|mem| mem.has_focus(text_id));
        if already_focused && !app.search.query.is_empty() {
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), text_id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::select_all_str(
                        &app.search.query,
                    )));
                egui::TextEdit::store_state(ui.ctx(), text_id, state);
            }
        }
        ui.ctx().memory_mut(|mem| mem.request_focus(text_id));
    }

    let response = ui
        .allocate_ui_with_layout(
            vec2(width, 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                // Lupa pintada a mano, sin depender de fuentes de emoji.
                let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                let painter = ui.painter();
                let center = icon.center() - vec2(1.5, 1.5);
                painter.circle_stroke(center, 5.0, Stroke::new(1.6, TEXT_FAINT));
                painter.line_segment(
                    [center + vec2(3.6, 3.6), center + vec2(7.0, 7.0)],
                    Stroke::new(1.6, TEXT_FAINT),
                );

                let chip_w = if compact { 0.0 } else { 104.0 };
                let hint_w = if !compact && width >= 360.0 {
                    52.0
                } else {
                    0.0
                };
                let text_w = (width - 22.0 - chip_w - hint_w - 12.0).max(56.0);
                // `tab` y `escape` capturados: sin filtrarlos, egui movería el
                // foco (Tab) o lo entregaría (Escape) antes de que el popup
                // pudiera actuar sobre esas teclas.
                let response = ui.add(
                    egui::TextEdit::singleline(&mut app.search.query)
                        .id(text_id)
                        .hint_text(t("Buscar medios o escribir una carpeta…"))
                        .font(theme::font(theme::TextRole::Body))
                        .desired_width(text_w)
                        .event_filter(egui::EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            tab: true,
                            escape: true,
                        }),
                );

                if !compact {
                    let scope = app.ui_prefs.search_scope;
                    let other = match scope {
                        SearchScope::Folder => SearchScope::Equipment,
                        SearchScope::Equipment => SearchScope::Folder,
                    };
                    if ui
                        .selectable_value(&mut app.ui_prefs.search_scope, other, scope_label(scope))
                        .on_hover_text(t("Alterna el alcance: esta carpeta o todo el equipo \
                         (Tab en el popup también lo alterna)"))
                        .clicked()
                    {
                        app.save_settings();
                    }
                    if width >= 360.0 {
                        ui.label(
                            RichText::new(t("Ctrl+K"))
                                .size(theme::text_size(theme::TextRole::Caption))
                                .color(TEXT_FAINT),
                        );
                    }
                }
                response
            },
        )
        .inner;

    if response.changed() {
        app.omnibox.highlight = 0;
    }
    let mut open = response.clicked() || response.gained_focus() || app.omnibox.open;
    let popup_width = 520.0_f32.min((screen_w - 16.0).max(200.0));
    let popup_id = Id::unique(t("omnibox-popup"));
    let mut pending: Option<(OmniboxTarget, bool)> = None;
    let mut close_after = false;
    // `open_bool` mantiene el espejo local: el Popup pone el bool a `false`
    // al cerrar por clic fuera o Escape, y de ahí se sincroniza el estado.
    // (`open` a secas no registra en memoria y `is_id_open` sería siempre
    // falso; `open_memory` reabriría en cada fotograma y nunca cerraría.)
    let shown = egui::Popup::from_response(&response)
        .id(popup_id)
        .open_bool(&mut open)
        .width(popup_width)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(theme::popup_frame())
        .show(|ui| popup_content(app, ui, &mut pending, &mut close_after, keys));

    if let Some((target, assign)) = pending {
        activate(app, target, assign);
        ui.ctx().memory_mut(|mem| mem.surrender_focus(text_id));
    } else if close_after {
        app.close_omnibox();
        ui.ctx().memory_mut(|mem| mem.surrender_focus(text_id));
    } else if shown.is_some() {
        if open {
            app.omnibox.open = true;
        } else {
            app.close_omnibox();
        }
    } else {
        app.omnibox.open = false;
    }
}

/// Contenido del popup: cabecera de alcance, filas y pie de ayuda.
///
/// `keys` llega ya consumido por `bar` antes de la caja; aquí solo se
/// aplica, en este orden: `Tab` reconstruye, las flechas mueven el
/// resaltado y `Enter`/`Escape` cierran o activan.
fn popup_content(
    app: &mut OsvjApp,
    ui: &mut Ui,
    pending: &mut Option<(OmniboxTarget, bool)>,
    close_after: &mut bool,
    keys: PopupKeys,
) {
    let (mut rows, mut equipment_count) = build_rows(app);
    let searching_empty = app.search.query.trim().is_empty();
    let pointer_moved = ui.input(|i| i.pointer.is_moving());

    // Tab alterna el alcance y reconstruye las filas al momento.
    if keys.tab {
        app.ui_prefs.search_scope = match app.ui_prefs.search_scope {
            SearchScope::Folder => SearchScope::Equipment,
            SearchScope::Equipment => SearchScope::Folder,
        };
        app.save_settings();
        app.omnibox.highlight = 0;
        let rebuilt = build_rows(app);
        rows = rebuilt.0;
        equipment_count = equipment_count.min(rows.len());
    }

    // Resaltado acotado siempre: la lista cambia con la consulta y el alcance.
    app.omnibox.highlight = moved_highlight(app.omnibox.highlight, rows.len(), keys.down, keys.up);
    if keys.escape {
        *close_after = true;
    }
    if let Some(assign) = keys.enter_assign
        && let Some(row) = rows.get(app.omnibox.highlight)
    {
        *pending = Some((row.target.clone(), assign));
    }

    // Cabecera de alcance: dos pastillas.
    let scope_before = app.ui_prefs.search_scope;
    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut app.ui_prefs.search_scope,
            SearchScope::Folder,
            t("Esta carpeta"),
        );
        ui.selectable_value(
            &mut app.ui_prefs.search_scope,
            SearchScope::Equipment,
            t("Todo el equipo"),
        );
    });
    if app.ui_prefs.search_scope != scope_before {
        app.omnibox.highlight = 0;
        app.save_settings();
    }

    let busy = !searching_empty
        && app.ui_prefs.search_scope == SearchScope::Equipment
        && app.search.is_busy();
    let folder_loading = !searching_empty
        && app.ui_prefs.search_scope == SearchScope::Folder
        && app.fs_browser.is_loading();
    if busy || folder_loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                RichText::new(if busy {
                    t("Buscando…")
                } else {
                    t("Leyendo carpeta…")
                })
                .size(theme::text_size(theme::TextRole::Caption))
                .color(TEXT_FAINT),
            );
        });
    }
    if let Some(error) = app.fs_browser.error().map(str::to_owned) {
        ui.label(
            RichText::new(ellipsize(&error, 72))
                .size(theme::text_size(theme::TextRole::Caption))
                .color(YELLOW),
        );
    }
    if !searching_empty && app.ui_prefs.search_scope == SearchScope::Folder {
        ui.label(
            RichText::new(crate::trf!(
                "Resultados en {}",
                ellipsize(&app.fs_browser.current().display().to_string(), 56)
            ))
            .size(theme::text_size(theme::TextRole::Caption))
            .color(TEXT_FAINT),
        );
    }

    let recent_count = rows.len() - equipment_count.min(rows.len());
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .id_salt(t("omnibox-resultados"))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if searching_empty {
                if equipment_count > 0 {
                    ui.label(theme::section(t("Equipo")));
                    for (index, row) in rows[..equipment_count].iter().enumerate() {
                        row_widget(app, ui, row, index, pending, pointer_moved);
                    }
                }
                if recent_count > 0 {
                    ui.label(theme::section(t("Recientes")));
                    for (offset, row) in rows[equipment_count..].iter().enumerate() {
                        row_widget(
                            app,
                            ui,
                            row,
                            equipment_count + offset,
                            pending,
                            pointer_moved,
                        );
                    }
                    if ui.small_button(t("Vaciar recientes")).clicked() {
                        app.ui_prefs.browser_recent.clear();
                        app.save_settings();
                    }
                }
                if rows.is_empty() {
                    ui.label(
                        RichText::new(t("Cargando equipo…"))
                            .size(theme::text_size(theme::TextRole::Caption))
                            .color(TEXT_FAINT),
                    );
                }
            } else if rows.is_empty() {
                if !busy && !folder_loading {
                    let scope = match app.ui_prefs.search_scope {
                        SearchScope::Folder => t("esta carpeta"),
                        SearchScope::Equipment => t("todo el equipo"),
                    };
                    ui.label(
                        RichText::new(crate::trf!("Sin resultados en {scope}"))
                            .size(theme::text_size(theme::TextRole::Body))
                            .color(TEXT),
                    );
                }
            } else {
                for (index, row) in rows.iter().enumerate() {
                    row_widget(app, ui, row, index, pending, pointer_moved);
                }
            }
        });

    ui.separator();
    ui.label(
        RichText::new(t("Enter abre o importa · Ctrl+Enter coloca en la celda activa · arrastra a una celda · Esc cierra"))
            .size(theme::text_size(theme::TextRole::Caption))
            .color(TEXT_FAINT),
    );
}

/// Fila del popup: miniatura 56×32, nombre, tipo y ruta padre.
fn row_widget(
    app: &mut OsvjApp,
    ui: &mut Ui,
    row: &OmniboxRow,
    index: usize,
    pending: &mut Option<(OmniboxTarget, bool)>,
    pointer_moved: bool,
) {
    let highlighted = app.omnibox.highlight == index;
    let card = theme::card_frame(highlighted).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(56.0, 32.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(3), SUNKEN);
            if row.is_dir {
                paint_folder_icon(ui.painter(), rect);
            } else if let Some(id) = app.fs_browser.thumb(ui.ctx(), &row.path, row.is_video) {
                ui.painter().image(id, rect, uv01(), Color32::WHITE);
            } else {
                let glyph = if row.is_video { t("▶") } else { t("…") };
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    theme::font(theme::TextRole::Body),
                    TEXT_FAINT,
                );
            }
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(ellipsize(&row.name, 48))
                        .size(theme::text_size(theme::TextRole::Body))
                        .color(TEXT),
                );
                ui.label(
                    RichText::new(ellipsize(&crate::trf!("{} · {}", row.kind, row.parent), 60))
                        .size(theme::text_size(theme::TextRole::Caption))
                        .color(TEXT_FAINT),
                );
            });
        });
    });

    let response = ui.interact(
        card.response.rect,
        ui.scope_id().with((t("omnibox-fila"), index)),
        Sense::click_and_drag(),
    );
    // Un puntero quieto sobre la lista no pisa la navegación con flechas
    // de este fotograma: solo el movimiento real resalta la fila.
    app.omnibox.highlight = hover_highlight(
        app.omnibox.highlight,
        index,
        response.hovered(),
        pointer_moved,
    );
    if response.drag_started()
        && let OmniboxTarget::Media(source) = &row.target
    {
        response.dnd_set_drag_payload(DndPayload::Browser(source.clone()));
    }
    if response.clicked() {
        *pending = Some((row.target.clone(), false));
    }
    response.on_hover_text(row.path.display().to_string());
}

/// Icono de carpeta pintado para el hueco de miniatura.
fn paint_folder_icon(painter: &egui::Painter, rect: egui::Rect) {
    let w = (rect.width() * 0.5).clamp(18.0, 34.0);
    let h = (rect.height() * 0.42).clamp(10.0, 18.0);
    let body = egui::Rect::from_center_size(rect.center() + vec2(0.0, h * 0.14), vec2(w, h));
    let tab = egui::Rect::from_min_size(body.min - vec2(0.0, h * 0.26), vec2(w * 0.5, h * 0.3));
    painter.rect_filled(tab, CornerRadius::same(2), ORANGE_DIM);
    painter.rect_filled(body, CornerRadius::same(2), ORANGE_DIM);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_and_media_entries_produce_the_right_target() {
        let folder = FsEntry {
            path: PathBuf::from(t("C:\\VJ\\Clips")),
            name: t("Clips").into(),
            is_dir: true,
            source: None,
            size: 0,
        };
        assert!(matches!(
            target_for_entry(&folder),
            Some(OmniboxTarget::Folder(_))
        ));

        let media = FsEntry {
            path: PathBuf::from(t("C:\\VJ\\fuego.mp4")),
            name: t("fuego.mp4").into(),
            is_dir: false,
            source: Some(MediaSource::Video(PathBuf::from(t("C:\\VJ\\fuego.mp4")))),
            size: 1,
        };
        assert!(matches!(
            target_for_entry(&media),
            Some(OmniboxTarget::Media(_))
        ));

        let broken = FsEntry {
            path: PathBuf::from(t("C:\\VJ\\nota.txt")),
            name: t("nota.txt").into(),
            is_dir: false,
            source: None,
            size: 1,
        };
        assert_eq!(target_for_entry(&broken), None);
    }

    /// Entrada mínima de `egui` para conducir `bar` fotograma a fotograma.
    fn raw(events: Vec<egui::Event>, time: f64) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                vec2(1200.0, 800.0),
            )),
            events,
            time: Some(time),
            ..Default::default()
        }
    }

    fn key_event(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn run_bar(ctx: &egui::Context, app: &mut OsvjApp, events: Vec<egui::Event>, time: f64) {
        let mut output = ctx.run_ui(raw(events, time), |ui| bar(app, ui));
        output.textures_delta.clear();
    }

    /// Aplicación de prueba con tres coincidencias en carpeta para «fuego».
    fn app_con_fuego() -> OsvjApp {
        use crate::fs_browser::{FsBrowser, entry};
        let mut app = OsvjApp::for_test();
        app.search.query = t("fuego").to_owned();
        app.fs_browser = FsBrowser::for_test(vec![
            entry(t("fuego-a.mp4"), false),
            entry(t("fuego-b.mp4"), false),
            entry(t("fuego-c.mp4"), false),
        ]);
        app
    }

    #[test]
    fn arrows_move_highlight_within_bounds() {
        assert_eq!(moved_highlight(0, 3, true, false), 1);
        assert_eq!(moved_highlight(2, 3, true, false), 2);
        assert_eq!(moved_highlight(2, 3, false, true), 1);
        assert_eq!(moved_highlight(0, 3, false, true), 0);
        assert_eq!(moved_highlight(9, 3, false, false), 2);
        assert_eq!(moved_highlight(4, 0, true, false), 0);
    }

    #[test]
    fn stationary_pointer_does_not_override_keyboard_highlight() {
        // La secuencia real de un fotograma: primero mandan las flechas y
        // después se pintan las filas, con el puntero sobre otra fila.
        let after_keys = moved_highlight(0, 4, true, false);
        assert_eq!(after_keys, 1);
        assert_eq!(hover_highlight(after_keys, 0, true, false), 1);
        assert_eq!(hover_highlight(after_keys, 3, true, false), 1);
        // Y con el puntero en movimiento real, el hover sí resalta.
        assert_eq!(hover_highlight(after_keys, 3, true, true), 3);
        assert_eq!(hover_highlight(after_keys, 3, false, true), 1);
    }

    #[test]
    fn repeated_ctrl_k_does_not_delete_or_unhighlight_the_query() {
        use crate::app::take_omnibox_shortcut;
        let ctx = egui::Context::default();
        let mut app = app_con_fuego();
        app.open_omnibox();
        app.omnibox.highlight = 2;
        // Primer fotograma: la caja recibe el foco y el popup se abre.
        run_bar(&ctx, &mut app, Vec::new(), 0.0);
        assert_eq!(app.omnibox.highlight, 2);

        let ctrl_k = || {
            let modifiers = Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            };
            vec![
                egui::Event::ModifiersChanged(modifiers),
                key_event(Key::K, modifiers),
            ]
        };
        for step in 1..=3 {
            let mut output = ctx.run_ui(raw(ctrl_k(), f64::from(step) * 0.1), |ui| {
                // Igual que `handle_shortcuts`: consumir y abrir, antes de
                // dibujar; la caja nunca ve el Ctrl+K.
                assert!(take_omnibox_shortcut(ui.ctx()), "paso {step}");
                app.open_omnibox();
                bar(&mut app, ui);
            });
            output.textures_delta.clear();
            assert_eq!(app.search.query, "fuego", "Ctrl+K repetido, paso {step}");
            assert_eq!(app.omnibox.highlight, 2, "paso {step}");
        }
    }

    #[test]
    fn ctrl_k_leaves_the_whole_query_selected() {
        use crate::app::take_omnibox_shortcut;
        let ctx = egui::Context::default();
        let mut app = app_con_fuego();
        app.open_omnibox();
        run_bar(&ctx, &mut app, Vec::new(), 0.0);

        let ctrl = Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        let ctrl_k_frame = |ctx: &egui::Context, app: &mut OsvjApp, events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(raw(events, 0.1), |ui| {
                assert!(take_omnibox_shortcut(ui.ctx()));
                app.open_omnibox();
                bar(app, ui);
            });
            output.textures_delta.clear();
        };

        // Ctrl+K en su propio fotograma: el estado persistido de la caja
        // debe quedar con el rango completo seleccionado.
        ctrl_k_frame(
            &ctx,
            &mut app,
            vec![egui::Event::ModifiersChanged(ctrl), key_event(Key::K, ctrl)],
        );
        assert_eq!(app.search.query, "fuego");
        let focused = ctx
            .memory(|mem| mem.focused())
            .expect("la caja debe tener el foco");
        let state =
            egui::TextEdit::load_state(&ctx, focused).expect("estado persistido de la caja");
        let range = state
            .cursor
            .char_range()
            .expect("Ctrl+K debe dejar una selección");
        let sorted = range.as_sorted_char_range();
        assert_eq!(sorted.start.0, 0);
        assert_eq!(sorted.end.0, 5);

        // Ctrl+K y texto en el mismo pase, sin selección previa guardada
        // (es el lote que entrega SendKeys en la ventana nativa): la
        // selección debe aplicarse antes de que la caja inserte.
        let ctx = egui::Context::default();
        let mut app = app_con_fuego();
        app.open_omnibox();
        run_bar(&ctx, &mut app, Vec::new(), 0.0);
        ctrl_k_frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::ModifiersChanged(ctrl),
                key_event(Key::K, ctrl),
                egui::Event::Text(t("x").to_owned()),
            ],
        );
        assert_eq!(app.search.query, "x");
    }

    #[test]
    fn arrows_owned_by_the_popup_do_not_move_the_text_cursor() {
        let ctx = egui::Context::default();
        let mut app = app_con_fuego();
        app.open_omnibox();
        run_bar(&ctx, &mut app, Vec::new(), 0.0);

        run_bar(
            &ctx,
            &mut app,
            vec![key_event(Key::ArrowDown, Modifiers::NONE)],
            0.1,
        );
        assert_eq!(app.omnibox.highlight, 1);
        run_bar(
            &ctx,
            &mut app,
            vec![key_event(Key::ArrowUp, Modifiers::NONE)],
            0.2,
        );
        assert_eq!(app.omnibox.highlight, 0);

        // Si la caja hubiera recibido ArrowUp, el cursor estaría al inicio
        // y la X se antepondría; consumidas por el popup, se añade al final.
        run_bar(
            &ctx,
            &mut app,
            vec![egui::Event::Text(t("X").to_owned())],
            0.3,
        );
        assert_eq!(app.search.query, "fuegoX");
    }

    #[test]
    fn enter_without_results_keeps_the_text_focus() {
        let ctx = egui::Context::default();
        let mut app = app_con_fuego();
        app.search.query = t("zzz").to_owned();
        app.open_omnibox();
        run_bar(&ctx, &mut app, Vec::new(), 0.0);

        // Sin filas no hay nada que activar: el Enter no debe entregar el
        // foco (el `TextEdit` de una línea lo haría si lo recibiera).
        run_bar(
            &ctx,
            &mut app,
            vec![key_event(Key::Enter, Modifiers::NONE)],
            0.1,
        );
        assert_eq!(app.search.query, "zzz");
        assert!(app.omnibox.open);

        run_bar(
            &ctx,
            &mut app,
            vec![egui::Event::Text(t("!").to_owned())],
            0.2,
        );
        assert_eq!(app.search.query, "zzz!");
    }
}
