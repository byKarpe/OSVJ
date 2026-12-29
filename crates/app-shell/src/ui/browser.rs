//! Navegador lateral: pestañas Equipo, Biblioteca y Generadores.
//!
//! Solo dibuja: el estado (carpeta actual, selección y filtro) vive en
//! [`OsvjApp`] y el escaneo lo avanza `ui::draw` una vez por fotograma con
//! [`crate::fs_browser::FsBrowser::tick`]. Este módulo no llama a `tick`, de
//! modo que el navegador sigue escaneando aunque el panel esté plegado o la
//! disposición activa no lo muestre.

use super::{clip_inspector, ellipsize, equipment_search, generator_list, media_list, uv01};
use crate::app::{DndPayload, OsvjApp};
use crate::fs_browser::FsEntry;
use crate::i18n::t;
use crate::theme::{CARD, ORANGE, ORANGE_DIM, SUNKEN, TEXT, TEXT_FAINT, YELLOW};
use crate::workspace::BrowserTab;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    Sense, Stroke, Ui, vec2,
};
use project_model::MediaSource;
use std::path::PathBuf;

/// Dibuja el contenido del panel; el llamador aporta el `Panel` y el `tick`.
pub(super) fn content(app: &mut OsvjApp, ui: &mut Ui) {
    let mut tab = app.ui_prefs.active_state().browser_tab;
    header(app, ui, &mut tab);
    if tab != app.ui_prefs.active_state().browser_tab {
        app.ui_prefs.active_state_mut().browser_tab = tab;
    }

    match tab {
        BrowserTab::Equipment => equipment(app, ui),
        BrowserTab::Media => media(app, ui),
        BrowserTab::Generators => generators(app, ui),
    }
}

/// Cabecera: título, importación, pestañas y destino de «Usar aquí».
fn header(app: &mut OsvjApp, ui: &mut Ui, tab: &mut BrowserTab) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("NAVEGADOR")).size(10.5).color(TEXT_FAINT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button(t("Importar")).clicked() {
                app.import_dialog();
            }
            if ui.small_button(t("Carpeta")).clicked() {
                app.import_folder_dialog();
            }
        });
    });

    ui.horizontal(|ui| {
        ui.selectable_value(tab, BrowserTab::Equipment, t("Equipo"));
        ui.selectable_value(tab, BrowserTab::Media, t("Biblioteca"));
        ui.selectable_value(tab, BrowserTab::Generators, t("Generadores"));
    });

    target_card(app, ui);
}

/// Celda de destino y acción principal del navegador.
fn target_card(app: &mut OsvjApp, ui: &mut Ui) {
    crate::theme::glass_card(ui, Color32::TRANSPARENT, |ui| {
        ui.horizontal(|ui| {
            let target = match app.selected_cell {
                Some((layer, column)) => {
                    crate::trf!("Capa {} · Col {}", layer + 1, column + 1)
                }
                None => t("Ninguna celda").to_owned(),
            };
            ui.label(RichText::new(target).size(11.5).color(TEXT));
            let has_selection = app.selected_browser.is_some()
                || app.selected_media.is_some()
                || app.selected_generator.is_some();
            if ui
                .add_enabled(has_selection, egui::Button::new(t("Usar aquí")))
                .on_hover_text(t("Coloca la selección del navegador en la celda activa"))
                .clicked()
            {
                app.use_browser_selection();
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Equipo
// ---------------------------------------------------------------------------

fn equipment(app: &mut OsvjApp, ui: &mut Ui) {
    roots_row(app, ui);
    navigation(app, ui);
    filter_row(app, ui);
    equipment_search_section(app, ui);

    if !app.search.query.trim().is_empty() {
        // Con una búsqueda activa los resultados mandan: no se pinta la carpeta.
        ui.add_space(2.0);
        ui.label(
            RichText::new(t("Resultados del buscador en la sección de arriba."))
                .size(9.0)
                .color(TEXT_FAINT),
        );
        return;
    }

    ui.label(
        RichText::new(
            t("Un clic selecciona · doble clic abre carpetas o importa medios · arrastra a una celda para colocarlo."),
        )
            .size(8.5)
            .color(TEXT_FAINT),
    );
    egui::ScrollArea::vertical()
        .id_salt(t("carpeta-actual"))
        .auto_shrink([false, false])
        .show(ui, |ui| entry_grid(app, ui));
}

/// Accesos rápidos del perfil y unidades del sistema.
fn roots_row(app: &mut OsvjApp, ui: &mut Ui) {
    let roots = app.fs_browser.roots().to_vec();
    if roots.is_empty() {
        return;
    }
    let current = app.fs_browser.current().to_path_buf();
    ui.horizontal_wrapped(|ui| {
        for root in &roots {
            let selected = root.path == current;
            if ui
                .selectable_label(selected, RichText::new(root.label.clone()).size(9.5))
                .on_hover_text(root.path.display().to_string())
                .clicked()
                && !selected
            {
                navigate_to(app, root.path.clone());
            }
        }
    });
}

/// Historial y migas de pan de la carpeta actual.
fn navigation(app: &mut OsvjApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        if ui.small_button(t("◀")).on_hover_text(t("Atrás")).clicked() {
            let before = app.fs_browser.current().to_path_buf();
            app.fs_browser.go_back();
            if app.fs_browser.current() != before.as_path() {
                after_navigation(app);
            }
        }
        if ui
            .small_button(t("▶"))
            .on_hover_text(t("Adelante"))
            .clicked()
        {
            let before = app.fs_browser.current().to_path_buf();
            app.fs_browser.go_forward();
            if app.fs_browser.current() != before.as_path() {
                after_navigation(app);
            }
        }
        if ui
            .small_button(t("↑"))
            .on_hover_text(t("Subir a la carpeta padre"))
            .clicked()
        {
            let before = app.fs_browser.current().to_path_buf();
            app.fs_browser.go_up();
            if app.fs_browser.current() != before.as_path() {
                after_navigation(app);
            }
        }
    });

    let current = app.fs_browser.current().to_path_buf();
    let crumbs = app.fs_browser.crumb_for(&current);
    ui.horizontal_wrapped(|ui| {
        for (position, (label, path)) in crumbs.iter().enumerate() {
            if position > 0 {
                ui.label(RichText::new(t("›")).size(10.0).color(TEXT_FAINT));
            }
            if ui
                .add(egui::Button::new(RichText::new(ellipsize(label, 14)).size(9.5)).frame(false))
                .on_hover_text(path.display().to_string())
                .clicked()
            {
                navigate_to(app, path.clone());
            }
        }
    });
}

/// Filtro por nombre de la carpeta actual.
fn filter_row(app: &mut OsvjApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("FILTRO")).size(9.5).color(TEXT_FAINT));
        ui.add(
            egui::TextEdit::singleline(&mut app.fs_browser.filter)
                .hint_text(t("Filtrar carpeta…"))
                .desired_width(f32::INFINITY),
        );
    });
}

/// Buscador en todos los discos, plegable y forzado abierto al buscar.
fn equipment_search_section(app: &mut OsvjApp, ui: &mut Ui) {
    let searching = !app.search.query.trim().is_empty();
    egui::CollapsingHeader::new(RichText::new(t("Buscar en el equipo")).size(10.5))
        .id_salt(t("buscar-equipo"))
        .default_open(false)
        .open(if searching { Some(true) } else { None })
        .show(ui, |ui| equipment_search(app, ui));
}

/// Tarjetas de dos columnas con subcarpetas y medios reconocidos.
fn entry_grid(app: &mut OsvjApp, ui: &mut Ui) {
    let entries = app.fs_browser.visible_entries();
    let loading = app.fs_browser.is_loading();
    let error = app.fs_browser.error().map(str::to_owned);
    let truncated = app.fs_browser.truncated();

    if loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                RichText::new(t("Leyendo carpeta…"))
                    .size(10.0)
                    .color(TEXT_FAINT),
            );
        });
    }
    if let Some(error) = error {
        ui.label(RichText::new(ellipsize(&error, 64)).size(9.0).color(YELLOW));
    }
    if truncated {
        ui.label(
            RichText::new(crate::trf!(
                "Mostrando las primeras {} entradas.",
                entries.len()
            ))
            .size(9.0)
            .color(TEXT_FAINT),
        );
    }

    if entries.is_empty() {
        if !loading {
            ui.add_space(10.0);
            ui.label(
                RichText::new(t("Carpeta vacía o sin medios reconocidos."))
                    .size(10.5)
                    .color(TEXT_FAINT),
            );
        }
        return;
    }

    let spacing = ui.spacing().item_spacing.x;
    let width = ((ui.available_width() - spacing) / 2.0).max(80.0);
    for row in entries.chunks(2) {
        ui.horizontal(|ui| {
            for entry in row {
                entry_card(app, ui, entry, width);
            }
        });
    }
}

/// Tarjeta de una entrada: icono de carpeta o miniatura del medio.
fn entry_card(app: &mut OsvjApp, ui: &mut Ui, entry: &FsEntry, width: f32) {
    let selected = app.fs_browser.selected() == Some(entry.path.as_path());
    // `is_video` lo decide el origen reconocido, nunca la extensión.
    let is_video = matches!(entry.source, Some(MediaSource::Video(_)));
    let source = entry.source.clone();

    let card = ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        Frame::NONE
            .fill(if selected { ORANGE_DIM } else { CARD })
            .corner_radius(CornerRadius::same(5))
            .stroke(Stroke::new(
                1.0,
                if selected {
                    ORANGE
                } else {
                    Color32::TRANSPARENT
                },
            ))
            .inner_margin(Margin::same(4))
            .show(ui, |ui| {
                let thumb_w = (width - 10.0).max(30.0);
                let thumb_h = (thumb_w * 9.0 / 16.0).max(38.0);
                let (rect, _) = ui.allocate_exact_size(vec2(thumb_w, thumb_h), Sense::hover());
                ui.painter().rect_filled(rect, 3.0, SUNKEN);
                if entry.is_dir {
                    paint_folder(ui, rect);
                } else if let Some(id) = app.fs_browser.thumb(ui.ctx(), &entry.path, is_video) {
                    ui.painter().image(id, rect, uv01(), Color32::WHITE);
                } else {
                    // Mientras llega la miniatura (o si falló) dejamos una pista.
                    let glyph = if is_video { t("▶") } else { t("…") };
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        glyph,
                        FontId::proportional(16.0),
                        TEXT_FAINT,
                    );
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(ellipsize(&entry.name, 20))
                            .size(10.0)
                            .color(TEXT),
                    )
                    .selectable(false)
                    .truncate(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(entry_kind(entry, &source))
                            .size(8.5)
                            .color(TEXT_FAINT),
                    )
                    .selectable(false),
                );
            });
    });

    let response = ui.interact(
        card.response.rect,
        ui.make_persistent_id((t("fs-entry"), &entry.path)),
        Sense::click_and_drag(),
    );

    if response.drag_started()
        && let Some(drag_source) = &source
    {
        response.dnd_set_drag_payload(DndPayload::Browser(drag_source.clone()));
    }

    if response.clicked() {
        app.fs_browser.select(Some(entry.path.clone()));
        app.select_browser_source(source.clone());
    }
    if response.double_clicked() {
        if entry.is_dir {
            navigate_to(app, entry.path.clone());
        } else if let Some(source) = source.clone() {
            app.import_browser_source(source);
        }
    }
    response
        .on_hover_text(entry.path.display().to_string())
        .context_menu(|ui| {
            if entry.is_dir {
                if ui.button(t("Abrir carpeta")).clicked() {
                    navigate_to(app, entry.path.clone());
                    ui.close();
                }
            } else if let Some(source) = source.clone()
                && ui.button(t("Añadir a la biblioteca")).clicked()
            {
                app.import_browser_source(source);
                ui.close();
            }
        });
}

/// Etiqueta del tipo de entrada para la tarjeta.
fn entry_kind(entry: &FsEntry, source: &Option<MediaSource>) -> &'static str {
    if entry.is_dir {
        return t("carpeta");
    }
    match source {
        Some(MediaSource::Image(_)) => t("imagen"),
        Some(MediaSource::Animated(_)) => t("GIF"),
        Some(MediaSource::Sequence { .. }) => t("secuencia"),
        Some(MediaSource::Video(_)) => t("vídeo"),
        Some(MediaSource::Audio(_)) => t("audio"),
        Some(MediaSource::Builtin(_)) | None => t("medio"),
    }
}

/// Icono de carpeta pintado (sin depender de fuentes de emoji).
fn paint_folder(ui: &Ui, rect: Rect) {
    let w = (rect.width() * 0.42).clamp(18.0, 54.0);
    let h = (rect.height() * 0.34).clamp(12.0, 34.0);
    let body = Rect::from_center_size(rect.center() + vec2(0.0, h * 0.14), vec2(w, h));
    let tab = Rect::from_min_size(body.min - vec2(0.0, h * 0.26), vec2(w * 0.5, h * 0.3));
    ui.painter().rect_filled(tab, 2.0, ORANGE_DIM);
    ui.painter().rect_filled(body, 2.0, ORANGE_DIM);
}

// ---------------------------------------------------------------------------
// Biblioteca y generadores
// ---------------------------------------------------------------------------

fn media(app: &mut OsvjApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("BIBLIOTECA")).size(9.5).color(TEXT_FAINT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(crate::trf!("{} medio(s)", app.comp.media.len()))
                    .size(9.5)
                    .color(TEXT_FAINT),
            );
        });
    });
    ui.add(
        egui::TextEdit::singleline(&mut app.media_filter)
            .hint_text(t("Filtrar biblioteca…"))
            .desired_width(f32::INFINITY),
    );
    ui.label(
        RichText::new(t(
            "Doble clic para colocar en la celda activa · o arrastra a una celda.",
        ))
        .size(8.5)
        .color(TEXT_FAINT),
    );
    if app.selected_cell.is_some() {
        egui::CollapsingHeader::new(RichText::new(t("Clip de la celda seleccionada")).size(10.5))
            .default_open(false)
            .show(ui, |ui| clip_inspector(app, ui));
    }
    egui::ScrollArea::vertical()
        .id_salt(t("biblioteca"))
        .auto_shrink([false, false])
        .show(ui, |ui| media_list(app, ui));
}

fn generators(app: &mut OsvjApp, ui: &mut Ui) {
    let count = project_model::BuiltinVisual::all().len();
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("GENERADORES")).size(9.5).color(TEXT_FAINT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(crate::trf!("{count} visuales"))
                    .size(9.5)
                    .color(TEXT_FAINT),
            );
        });
    });
    ui.label(
        RichText::new(t(
            "Doble clic para colocar en la celda activa · o arrastra a una celda.",
        ))
        .size(8.5)
        .color(TEXT_FAINT),
    );
    egui::ScrollArea::vertical()
        .id_salt(t("generadores"))
        .auto_shrink([false, false])
        .show(ui, |ui| generator_list(app, ui));
}

// ---------------------------------------------------------------------------
// Navegación y persistencia
// ---------------------------------------------------------------------------

/// Navega a una carpeta, olvida la selección anterior y recuerda la ruta.
pub(super) fn navigate_to(app: &mut OsvjApp, path: PathBuf) {
    if app.fs_browser.current() == path.as_path() {
        return;
    }
    app.fs_browser.navigate(path);
    after_navigation(app);
}

/// Reacciona a un cambio de carpeta: la selección deja de estar a la vista.
fn after_navigation(app: &mut OsvjApp) {
    app.select_browser_source(None);
    remember_dir(app);
}

/// Guarda la carpeta actual como última abierta, una vez por navegación.
pub(super) fn remember_dir(app: &mut OsvjApp) {
    let dir = app.fs_browser.current().to_path_buf();
    if app.ui_prefs.browser_last_dir.as_ref() == Some(&dir) {
        return;
    }
    app.ui_prefs.browser_last_dir = Some(dir.clone());
    app.ui_prefs.push_recent(dir);
    app.save_settings();
}
