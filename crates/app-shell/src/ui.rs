//! Interfaz de usuario: paneles, navegador, capas, rejilla y previsualización.
//!
//! La UI lee el estado de la aplicación y emite cambios; nunca posee estado de
//! reproducción propio. Toda la interacción se resuelve en el hilo de UI.

use crate::i18n::t;
mod browser;
mod free;
mod grid;
mod live;
mod metrics;
mod omnibox;
mod output;

use crate::app::{APP_NAME, APP_SHORT, APP_VERSION, DndPayload, OsvjApp, Tab};
use crate::engine;
use crate::i18n::Language;
use crate::theme::{
    self, BG, CARD, GREEN, ORANGE, ORANGE_DIM, PANEL, STROKE, SUNKEN, TEXT, TEXT_DIM, TEXT_FAINT,
    YELLOW,
};
use crate::workspace::{Block, DockTab, Workspace};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub(crate) fn draw(app: &mut OsvjApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    theme::draw_seamless_background(ui.painter(), ui.max_rect());
    theme::handle_window_resize(ui);
    // Franja superior integrada (Mac Seamless): semáforos, título y arrastre.
    egui::Panel::top(t("franja-titulo"))
        .exact_size(theme::TITLEBAR_HEIGHT)
        .resizable(false)
        .frame(Frame::NONE)
        .show(ui, |ui| {
            theme::titlebar_drag_area(ui, t("OpenSource VJ"));
        });
    // El escaneo avanza aunque el navegador esté plegado o en otra disposición:
    // `browser::content` no lo toca y solo lo llama este punto por fotograma.
    app.fs_browser.tick(ui.ctx());
    app.search.tick();
    app.resources.tick();
    // El stream de preview solo vive con los monitores a la vista.
    let visible = app.tab != Tab::Output && block_open(app, Block::Monitors);
    app.sync_preview(visible);
    // Los rects de celda son por fotograma: la rejilla los rellena abajo y
    // así un arrastre externo nunca apunta a una celda ya oculta. Esta
    // limpieza va tras `handle_dropped_files` (corre antes de `draw`).
    app.cell_rects.clear();
    match app.ui_prefs.workspace {
        Workspace::Classic => layout_classic(app, ui),
        Workspace::Mixer => layout_mixer(app, ui),
        Workspace::Tabs => layout_tabs(app, ui),
        Workspace::Free => {
            top_bar(app, ui);
            sidebar_rail(app, ui);
            auxiliary_panels(app, ui);
            free::draw(app, ui);
        }
    }
    output::viewports(app, &ctx);
    live::viewports(app, &ctx);
}

/// Navegador a la izquierda, monitores al centro y rejilla/capas abajo.
fn layout_classic(app: &mut OsvjApp, ui: &mut Ui) {
    top_bar(app, ui);
    sidebar_rail(app, ui);
    auxiliary_panels(app, ui);
    if block_open(app, Block::Resources) {
        status_bar(app, ui);
        resource_bar(app, ui);
    }
    layers_panel(app, ui);
    clip_grid_panel(app, ui);
    browser_panel(app, ui);
    center(app, ui);
}

/// Capas en columna a la derecha; rejilla abajo y navegador a la izquierda.
fn layout_mixer(app: &mut OsvjApp, ui: &mut Ui) {
    top_bar(app, ui);
    sidebar_rail(app, ui);
    auxiliary_panels(app, ui);
    if block_open(app, Block::Resources) {
        status_bar(app, ui);
        resource_bar(app, ui);
    }
    layers_column_panel(app, ui);
    clip_grid_panel(app, ui);
    browser_panel(app, ui);
    center(app, ui);
}

/// Dock inferior con pestañas para rejilla, capas y recursos.
fn dock_panel(app: &mut OsvjApp, ui: &mut Ui) {
    let available: Vec<Block> = [Block::Grid, Block::Layers, Block::Resources]
        .into_iter()
        .filter(|block| block_open(app, *block))
        .collect();
    if available.is_empty() {
        return;
    }

    let mut current = app.ui_prefs.active_state().dock_tab;
    if !available.iter().any(|block| block_tab(*block) == current) {
        current = block_tab(available[0]);
        app.ui_prefs.active_state_mut().dock_tab = current;
        app.save_settings();
    }

    let state = app.ui_prefs.active_state();
    let response = egui::Panel::bottom((t("dock"), app.ui_prefs.workspace))
        .resizable(true)
        .default_size(state.dock_h)
        .size_range(170.0..=460.0)
        .frame(
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::symmetric(8, 6))
                .stroke(Stroke::new(1.0, STROKE)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for block in &available {
                    let tab = block_tab(*block);
                    let selected = current == tab;
                    if ui
                        .selectable_label(selected, RichText::new(dock_label(tab)).size(10.5))
                        .clicked()
                        && !selected
                    {
                        current = tab;
                    }
                }
            });
            if current != app.ui_prefs.active_state().dock_tab {
                app.ui_prefs.active_state_mut().dock_tab = current;
                app.save_settings();
            }
            ui.separator();
            match current {
                DockTab::Grid => grid::draw(app, ui),
                DockTab::Layers => layers_strip(app, ui),
                DockTab::Resources => resources_content(app, ui),
            }
        });
    let height = response.response.rect.height();
    let stored = app.ui_prefs.active_state().dock_h;
    if (170.0..=460.0).contains(&height)
        && (stored - height).abs() > 0.5
        && !ui.ctx().input(|i| i.pointer.primary_down())
    {
        app.ui_prefs.active_state_mut().dock_h = height;
        app.save_settings();
    }
}

fn block_tab(block: Block) -> DockTab {
    match block {
        Block::Grid | Block::Browser | Block::Monitors => DockTab::Grid,
        Block::Layers => DockTab::Layers,
        Block::Resources => DockTab::Resources,
    }
}

fn dock_label(tab: DockTab) -> &'static str {
    match tab {
        DockTab::Grid => t("Rejilla"),
        DockTab::Layers => t("Capas"),
        DockTab::Resources => t("Recursos"),
    }
}

/// Dock inferior con pestañas; sin rejilla ni capas sueltas.
fn layout_tabs(app: &mut OsvjApp, ui: &mut Ui) {
    top_bar(app, ui);
    sidebar_rail(app, ui);
    auxiliary_panels(app, ui);
    if block_open(app, Block::Resources) {
        // En Pestañas el detalle de recursos vive en el dock; el pie da estado.
        status_bar(app, ui);
    }
    dock_panel(app, ui);
    browser_panel(app, ui);
    center(app, ui);
}

// ---------------------------------------------------------------------------
// Utilidades de pintura
// ---------------------------------------------------------------------------

pub(super) fn uv01() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

/// Rectángulo centrado con la proporción indicada dentro de `outer`.
pub(super) fn fit_rect(outer: Rect, aspect: f32) -> Rect {
    let aspect = if aspect.is_finite() && aspect > 0.01 {
        aspect
    } else {
        16.0 / 9.0
    };
    let mut w = outer.width();
    let mut h = w / aspect;
    if h > outer.height() {
        h = outer.height();
        w = h * aspect;
    }
    Rect::from_center_size(outer.center(), vec2(w.max(1.0), h.max(1.0)))
}

/// Botón primario con degradado de acento y radio de tarjeta.
///
/// Se mide como un botón de egui y se pinta a mano: el degradado no cabe en un
/// `Button`, pero `Sense::click` conserva el foco y la activación con teclado.
pub(super) fn accent_button(ui: &mut Ui, text: &str) -> egui::Response {
    theme::primary_action_button(ui, text)
}

pub(super) fn chip(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::NONE
        .fill(bg)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 3))
        .stroke(Stroke::new(1.0, theme::GLASS_BORDER))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .size(theme::text_size(theme::TextRole::Label))
                    .color(fg),
            );
        });
}

pub(super) fn ellipsize(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Visibilidad de un bloque en el espacio activo.
///
/// En Libre manda el mosaico de bloques; en el resto, el estado por disposición.
fn block_open(app: &OsvjApp, block: Block) -> bool {
    if app.ui_prefs.workspace == Workspace::Free {
        app.ui_prefs.free.is_open(block)
    } else {
        app.ui_prefs.active_state().is_open(block)
    }
}

/// Cabecera plegable compartida por los paneles.
///
/// Devuelve si el panel debe seguir abierto. El llamador compara el valor con
/// el estado persistido y guarda los ajustes si cambió.
pub(super) fn panel_header(ui: &mut Ui, title: &str, open: &mut bool) -> bool {
    let mut visible = *open;
    ui.horizontal(|ui| {
        let (arrow, tip) = if visible {
            (t("▾"), t("Plegar panel"))
        } else {
            (t("▸"), t("Desplegar panel"))
        };
        if ui.small_button(arrow).on_hover_text(tip).clicked() {
            visible = !visible;
        }
        ui.label(RichText::new(title).size(10.5).strong().color(TEXT_DIM));
    });
    if visible != *open {
        *open = visible;
        ui.ctx().request_repaint();
    }
    visible
}

fn small_drag(
    ui: &mut Ui,
    value: &mut f32,
    speed: f32,
    range: std::ops::RangeInclusive<f32>,
    tip: &str,
) -> bool {
    ui.add(
        egui::DragValue::new(value)
            .speed(speed)
            .range(range)
            .max_decimals(2),
    )
    .on_hover_text(tip)
    .changed()
}

// ---------------------------------------------------------------------------
// Barra superior y transporte
// ---------------------------------------------------------------------------

fn language_selector(app: &mut OsvjApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
        for lang in [Language::Es, Language::En] {
            let active = app.language == lang;
            let text = RichText::new(lang.badge())
                .size(11.0)
                .strong()
                .color(if active { Color32::WHITE } else { TEXT_DIM });
            let button = egui::Button::new(text)
                .fill(if active {
                    ORANGE
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                })
                .corner_radius(12);
            if ui.add(button).on_hover_text("Idioma / Language").clicked() {
                app.set_language(lang);
            }
        }
    });
}

fn top_bar(app: &mut OsvjApp, ui: &mut Ui) {
    if app.ui_prefs.top_bar_collapsed {
        top_bar_collapsed(app, ui);
        return;
    }
    egui::Panel::top(t("barra-superior"))
        .exact_size(80.0)
        .frame(Frame::NONE.inner_margin(Margin::symmetric(12, 6)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(7.0, 5.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t("OpenSource"))
                        .size(20.0)
                        .strong()
                        .color(ORANGE),
                );
                ui.label(RichText::new(t("VJ")).size(20.0).color(TEXT));
                ui.add_space(4.0);
                chip(
                    ui,
                    &crate::trf!("{APP_SHORT} · v{APP_VERSION}"),
                    TEXT_FAINT,
                    Color32::from_rgb(28, 28, 32),
                );
                ui.add_space(8.0);

                workspace_selector(app, ui);
                ui.add_space(4.0);
                project_menu(app, ui);
                panels_menu(app, ui);
                ui.add_space(6.0);
                omnibox::bar(app, ui);

                ui.add_space(8.0);
                ui.label(RichText::new(t("Proyecto")).size(11.0).color(TEXT_FAINT));
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut app.comp.name)
                        .desired_width(150.0)
                        .font(egui::TextStyle::Body),
                );
                edit.on_hover_text(t("Nombre del proyecto"));
                if app.dirty {
                    chip(ui, t("SIN GUARDAR"), YELLOW, Color32::from_rgb(46, 38, 16));
                } else {
                    chip(ui, t("GUARDADO"), TEXT_FAINT, Color32::from_rgb(26, 26, 30));
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button(t("▴"))
                        .on_hover_text(t("Plegar barra superior"))
                        .clicked()
                    {
                        app.set_top_bar_collapsed(true);
                    }
                    if theme::pill_button(ui, t("Ajustes")).clicked() {
                        app.show_settings = true;
                    }
                    if theme::pill_button(ui, t("Ayuda")).clicked() {
                        app.show_help = true;
                    }
                    language_selector(app, ui);
                    let fps_text = crate::trf!("{:.0} FPS UI", app.fps);
                    chip(
                        ui,
                        &fps_text,
                        if app.fps >= 45.0 { GREEN } else { YELLOW },
                        Color32::from_rgb(24, 24, 28),
                    );
                });
            });

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let playing = app.transport.is_playing();
                let play_label = if playing { t("Pausa") } else { t("Reproducir") };
                if accent_button(ui, play_label).clicked() {
                    app.transport.toggle();
                }
                if ui.button(t("Detener reloj")).clicked() {
                    app.transport.stop();
                    app.mark_status(t("Reloj detenido en el compás 1"));
                }

                beat_lamp(ui, app);

                ui.separator();

                ui.label(RichText::new(t("BPM")).size(11.0).color(TEXT_FAINT));
                let dr = ui.add(
                    egui::DragValue::new(&mut app.comp.bpm)
                        .speed(0.5)
                        .range(40.0..=240.0)
                        .fixed_decimals(1),
                );
                dr.on_hover_text(t("Tempo del reloj musical"));
                if ui.button(t("TAP")).on_hover_text(t("Marca el tempo con clics")).clicked()
                    && let Some(bpm) = app.transport.tap(std::time::Instant::now())
                {
                    app.comp.bpm = bpm;
                }

                ui.label(RichText::new(t("Cuantizar")).size(11.0).color(TEXT_FAINT));
                egui::ComboBox::from_id_salt(t("cuantizar"))
                    .width(104.0)
                    .selected_text(t(app.comp.quantize.label()))
                    .show_ui(ui, |ui| {
                        for q in [
                            project_model::Quantize::Off,
                            project_model::Quantize::Beat,
                            project_model::Quantize::Bar,
                            project_model::Quantize::TwoBars,
                        ] {
                            ui.selectable_value(&mut app.comp.quantize, q, t(q.label()));
                        }
                    });

                let beat = app.transport.beat();
                let bar = (beat / 4.0).floor() as i64 + 1;
                let within = beat % 4.0 + 1.0;
                chip(
                    ui,
                    &crate::trf!("Compás {bar} · {within:.2}"),
                    TEXT,
                    Color32::from_rgb(24, 24, 28),
                );

                ui.separator();

                ui.label(RichText::new(t("Maestro")).size(11.0).color(TEXT_FAINT));
                ui.add(
                    egui::Slider::new(&mut app.comp.master_opacity, 0.0..=1.0)
                        .show_value(false)
                        .custom_formatter(|v, _| crate::trf!("{:.0}%", v * 100.0)),
                )
                .on_hover_text(t("Opacidad maestra de toda la composición"));

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if accent_button(ui, t("Salida externa")).on_hover_text(
                        t("Abre la salida seleccionada en una ventana aparte (F = pantalla completa)"),
                    ).clicked()
                    {
                        let index = app.comp.selected_output;
                        if index < app.comp.outputs.len() {
                            app.open_outputs.insert(index);
                            app.tab = Tab::Output;
                            app.needs_render = true;
                            ui.ctx().request_repaint();
                            app.mark_status(t("Ventana de salida abierta · arrastra cortes en la pestaña Salida"));
                        }
                    }
                    let recording = app.recorder.is_recording();
                    let record_label = if recording {
                        let elapsed = app.recorder.elapsed().as_secs();
                        crate::trf!("■ Detener {:02}:{:02}", elapsed / 60, elapsed % 60)
                    } else {
                        t("● Grabar").to_owned()
                    };
                    let record = ui.add(
                        egui::Button::new(
                            RichText::new(record_label)
                                .color(Color32::from_rgb(255, 236, 232))
                                .strong(),
                        )
                        .fill(if recording {
                            Color32::from_rgb(180, 42, 38)
                        } else {
                            Color32::from_rgb(92, 32, 30)
                        })
                        .corner_radius(CornerRadius::same(4)),
                    );
                    if record
                        .on_hover_text(
                            t("Graba la primera salida (o la composición) a MP4 con ffmpeg"),
                        )
                        .clicked()
                    {
                        app.toggle_recording();
                    }
                    ui.label(RichText::new(t("XF")).size(11.0).color(TEXT_FAINT));
                    ui.add(
                        egui::Slider::new(&mut app.comp.crossfader, 0.0..=1.0)
                            .show_value(false)
                            .custom_formatter(|v, _| {
                                if v < 0.5 {
                                    crate::trf!("A {:.0}%", (1.0 - v) * 100.0)
                                } else {
                                    crate::trf!("B {:.0}%", v * 100.0)
                                }
                            }),
                    )
                    .on_hover_text(t("Crossfader A/B: las capas marcadas A o B lo siguen"));
                    ui.label(RichText::new(t("B")).size(11.0).color(TEXT_DIM));
                    ui.label(RichText::new(t("A")).size(11.0).color(TEXT_DIM));
                });
            });
        });
}

fn top_bar_collapsed(app: &mut OsvjApp, ui: &mut Ui) {
    egui::Panel::top(t("barra-superior"))
        .exact_size(40.0)
        .frame(Frame::NONE.inner_margin(Margin::symmetric(12, 4)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(7.0, 4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t("OpenSource"))
                        .size(15.0)
                        .strong()
                        .color(ORANGE),
                );
                ui.label(RichText::new(t("VJ")).size(15.0).color(TEXT));
                chip(
                    ui,
                    &crate::trf!("v{APP_VERSION}"),
                    TEXT_FAINT,
                    Color32::from_rgb(28, 28, 32),
                );
                ui.add_space(6.0);

                let playing = app.transport.is_playing();
                let play_label = if playing { t("Pausa") } else { t("Reproducir") };
                if accent_button(ui, play_label).clicked() {
                    app.transport.toggle();
                }
                beat_lamp(ui, app);

                ui.add_space(6.0);
                workspace_selector(app, ui);
                ui.add_space(6.0);
                omnibox::bar(app, ui);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button(t("▾"))
                        .on_hover_text(t("Desplegar barra superior"))
                        .clicked()
                    {
                        app.set_top_bar_collapsed(false);
                    }
                    language_selector(app, ui);
                    let fps_text = crate::trf!("{:.0} FPS UI", app.fps);
                    chip(
                        ui,
                        &fps_text,
                        if app.fps >= 45.0 { GREEN } else { YELLOW },
                        Color32::from_rgb(24, 24, 28),
                    );
                });
            });
        });
}

/// Icono de la barra lateral integrada.
#[derive(Clone, Copy)]
enum RailIcon {
    Browser,
    Grid,
    Layers,
    Resources,
    Monitors,
    Settings,
}

/// Barra lateral transparente de 68 px con iconos y estado activo violeta.
fn sidebar_rail(app: &mut OsvjApp, ui: &mut Ui) {
    egui::Panel::left(t("barra-lateral"))
        .resizable(false)
        .exact_size(theme::SIDEBAR_WIDTH)
        .frame(Frame::NONE.inner_margin(Margin::symmetric(0, 10)))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                let browser = block_open(app, Block::Browser);
                if rail_item(ui, RailIcon::Browser, t("Navegador"), browser) {
                    app.set_panel_open(Block::Browser, !browser);
                }
                let grid = block_open(app, Block::Grid);
                if rail_item(ui, RailIcon::Grid, t("Rejilla"), grid) {
                    app.set_panel_open(Block::Grid, !grid);
                }
                let layers = block_open(app, Block::Layers);
                if rail_item(ui, RailIcon::Layers, t("Capas"), layers) {
                    app.set_panel_open(Block::Layers, !layers);
                }
                let resources = block_open(app, Block::Resources);
                if rail_item(ui, RailIcon::Resources, t("Recursos"), resources) {
                    app.set_panel_open(Block::Resources, !resources);
                }
                let monitors = block_open(app, Block::Monitors);
                if rail_item(ui, RailIcon::Monitors, t("Monitores"), monitors) {
                    app.set_monitors(!monitors);
                }
                ui.add_space(8.0);
                ui.painter().hline(
                    (ui.max_rect().left() + 18.0)..=(ui.max_rect().right() - 18.0),
                    ui.cursor().top(),
                    Stroke::new(1.0, theme::HAIRLINE),
                );
                ui.add_space(8.0);
                if rail_item(ui, RailIcon::Settings, t("Ajustes"), app.show_settings) {
                    app.show_settings = true;
                }
            });
        });
}

/// Dibuja un ítem de la barra lateral: contenedor redondeado de 14 px, icono
/// vectorial, etiqueta y glow/indicador `#C04BFF` cuando está activo.
fn rail_item(ui: &mut Ui, icon: RailIcon, label: &str, active: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(52.0, 54.0), Sense::click());
    let id = egui::Id::unique((t("rail-item"), label));
    let t = ui.ctx().animate_bool_with_time(id, response.hovered(), 0.2);
    let radius = CornerRadius::same(14);
    if active {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            radius,
            Stroke::new(5.0, Color32::from_rgba_unmultiplied(0xC0, 0x4B, 0xFF, 36)),
            StrokeKind::Outside,
        );
        ui.painter().rect(
            rect,
            radius,
            Color32::from_rgba_unmultiplied(0x7C, 0x2A, 0xE8, 120),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xC0, 0x4B, 0xFF, 170)),
            StrokeKind::Inside,
        );
        // Pequeño indicador lateral con glow.
        let bar = Rect::from_center_size(pos2(rect.left() + 2.0, rect.center().y), vec2(3.0, 18.0));
        ui.painter().rect_filled(
            bar.expand(2.0),
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(0xC0, 0x4B, 0xFF, 60),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(4), ORANGE);
    } else if t > 0.01 {
        ui.painter().rect(
            rect,
            radius,
            theme::GLASS_FILL.lerp_to_gamma(theme::GLASS_FILL_HOVER, t),
            Stroke::new(1.0, theme::HAIRLINE),
            StrokeKind::Inside,
        );
    }
    let fg = if active {
        Color32::WHITE
    } else if response.hovered() {
        TEXT
    } else {
        TEXT_DIM
    };
    let icon_center = pos2(rect.center().x, rect.top() + 21.0);
    paint_rail_icon(ui.painter(), icon_center, icon, fg);
    ui.painter().text(
        pos2(rect.center().x, rect.bottom() - 11.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(8.5),
        if active { TEXT } else { TEXT_FAINT },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    response.on_hover_text(label).clicked()
}

fn paint_rail_icon(painter: &egui::Painter, c: egui::Pos2, icon: RailIcon, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    match icon {
        RailIcon::Browser => {
            painter.rect_stroke(
                Rect::from_min_max(pos2(c.x - 8.0, c.y - 4.0), pos2(c.x + 8.0, c.y + 6.0)),
                CornerRadius::same(2),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment(
                [pos2(c.x - 8.0, c.y - 4.0), pos2(c.x - 3.0, c.y - 7.0)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - 3.0, c.y - 7.0), pos2(c.x + 1.0, c.y - 4.0)],
                stroke,
            );
        }
        RailIcon::Grid => {
            for (dx, dy) in [(-5.0, -5.0), (2.0, -5.0), (-5.0, 2.0), (2.0, 2.0)] {
                painter.rect_stroke(
                    Rect::from_min_size(pos2(c.x + dx, c.y + dy), vec2(5.0, 5.0)),
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Middle,
                );
            }
        }
        RailIcon::Layers => {
            for dy in [-5.0, 0.0, 5.0] {
                painter.line_segment(
                    [pos2(c.x - 7.0, c.y + dy), pos2(c.x + 7.0, c.y + dy)],
                    stroke,
                );
            }
        }
        RailIcon::Resources => {
            painter.circle_stroke(c, 7.0, stroke);
            painter.line_segment([c, pos2(c.x + 4.0, c.y - 3.0)], stroke);
            painter.circle_filled(c, 1.5, color);
        }
        RailIcon::Monitors => {
            painter.rect_stroke(
                Rect::from_min_max(pos2(c.x - 8.0, c.y - 7.0), pos2(c.x + 8.0, c.y + 3.0)),
                CornerRadius::same(1),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment(
                [pos2(c.x - 4.0, c.y + 6.0), pos2(c.x + 4.0, c.y + 6.0)],
                stroke,
            );
            painter.line_segment([pos2(c.x, c.y + 3.0), pos2(c.x, c.y + 6.0)], stroke);
        }
        RailIcon::Settings => {
            for (dy, knob) in [(-5.0, 3.0), (0.0, -3.0), (5.0, 1.0)] {
                painter.line_segment(
                    [pos2(c.x - 7.0, c.y + dy), pos2(c.x + 7.0, c.y + dy)],
                    stroke,
                );
                painter.circle_filled(pos2(c.x + knob, c.y + dy), 2.0, color);
            }
        }
    }
}

fn workspace_selector(app: &mut OsvjApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        for workspace in Workspace::ALL {
            let selected = app.ui_prefs.workspace == workspace;
            if ui
                .selectable_label(selected, RichText::new(t(workspace.label())).size(10.5))
                .clicked()
                && !selected
            {
                app.set_workspace(workspace);
            }
        }
    });
}

fn project_menu(app: &mut OsvjApp, ui: &mut Ui) {
    ui.menu_button(t("Archivo"), |ui| {
        if ui.button(t("Nuevo")).on_hover_text(t("Ctrl+N")).clicked() {
            app.new_demo();
            ui.close();
        }
        if ui.button(t("Abrir…")).on_hover_text(t("Ctrl+O")).clicked() {
            app.open_dialog();
            ui.close();
        }
        if ui.button(t("Guardar")).on_hover_text(t("Ctrl+S")).clicked() {
            app.save(false);
            ui.close();
        }
        if ui
            .button(t("Guardar como…"))
            .on_hover_text(t("Ctrl+Mayús+S"))
            .clicked()
        {
            app.save(true);
            ui.close();
        }
    });
}

fn panels_menu(app: &mut OsvjApp, ui: &mut Ui) {
    ui.menu_button(t("Paneles"), |ui| {
        for block in Block::ALL {
            let mut open = block_open(app, block);
            let label = if block == Block::Resources {
                t("Pie")
            } else {
                t(block.label())
            };
            if ui.checkbox(&mut open, label).changed() {
                if block == Block::Monitors {
                    app.set_monitors(open);
                } else {
                    app.set_panel_open(block, open);
                }
            }
        }

        if app.ui_prefs.workspace == Workspace::Free {
            ui.separator();
            ui.menu_button(t("Bloques"), |ui| {
                for block in Block::ALL {
                    let mut open = app.ui_prefs.free.is_open(block);
                    if ui.checkbox(&mut open, t(block.label())).changed() {
                        app.set_panel_open(block, open);
                    }
                }
                ui.separator();
                let area = if app.free_area.is_positive() {
                    app.free_area
                } else {
                    Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0))
                };
                if ui
                    .button(t("Mosaico"))
                    .on_hover_text(t("Recoloca los bloques sin reabrir los cerrados"))
                    .clicked()
                {
                    app.tile_free(area);
                    ui.close();
                }
                if ui
                    .button(t("Restablecer"))
                    .on_hover_text(t("Mosaico original con todos los bloques abiertos"))
                    .clicked()
                {
                    app.reset_free(area);
                    ui.close();
                }
            });
        }
    });
}

fn beat_lamp(ui: &mut Ui, app: &OsvjApp) {
    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
    let phase = app.transport.bar_phase();
    let pulse = (1.0 - phase).powi(3);
    let color = if app.transport.is_playing() {
        Color32::from_rgb(
            (60.0 + 195.0 * pulse) as u8,
            (60.0 + 100.0 * pulse) as u8,
            (60.0 + 20.0 * pulse) as u8,
        )
    } else {
        Color32::from_rgb(52, 52, 58)
    };
    ui.painter().circle_filled(rect.center(), 5.5, color);
    ui.painter()
        .circle_stroke(rect.center(), 5.5, Stroke::new(1.0, STROKE));
}

// ---------------------------------------------------------------------------
// Barra de estado
// ---------------------------------------------------------------------------

fn status_bar(app: &mut OsvjApp, ui: &mut Ui) {
    egui::Panel::bottom(t("estado"))
        .exact_size(24.0)
        .frame(Frame::NONE.inner_margin(Margin::symmetric(12, 3)))
        .show(ui, |ui| status_content(app, ui));
}

/// Contenido de la barra de estado, reutilizable fuera de su panel.
pub(super) fn status_content(app: &mut OsvjApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(&app.status).size(11.0).color(TEXT_DIM));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .small_button(t("Ajustes"))
                .on_hover_text(t("Resolución, FPS, control y rutas"))
                .clicked()
            {
                app.show_settings = true;
            }
            if app.recorder.is_recording() {
                chip(
                    ui,
                    t("REC"),
                    Color32::from_rgb(255, 214, 210),
                    Color32::from_rgb(120, 32, 28),
                );
            }
            if app.blackout {
                chip(
                    ui,
                    t("NEGRO"),
                    Color32::WHITE,
                    Color32::from_rgb(52, 52, 60),
                );
            }
            if app.gpu.is_some() {
                chip(ui, t("GPU"), GREEN, Color32::from_rgb(24, 40, 28));
            }
            if app.comp.autopilot.enabled {
                chip(ui, t("AUTO"), GREEN, Color32::from_rgb(24, 40, 28));
            }
            if app.midi_learn.is_some() {
                chip(ui, t("LEARN"), YELLOW, Color32::from_rgb(46, 38, 16));
            }
            if app.dmx_enabled {
                chip(ui, t("DMX"), GREEN, Color32::from_rgb(24, 40, 28));
            }
            if app.osc.running() {
                chip(
                    ui,
                    &crate::trf!("OSC {}", app.osc_port),
                    GREEN,
                    Color32::from_rgb(24, 40, 28),
                );
            }
            if app.midi_port.is_some() {
                chip(ui, t("MIDI"), GREEN, Color32::from_rgb(24, 40, 28));
            }
            let ffmpeg = if video_io::is_available() {
                t("vídeo listo")
            } else {
                t("sin ffmpeg")
            };
            ui.label(
                RichText::new(crate::trf!(
                    "{} · {}×{} · {} medios · {} clips · {} activa(s) · {} audio",
                    ffmpeg,
                    app.work_size.0,
                    app.work_size.1,
                    app.media_count(),
                    app.comp.clip_count(),
                    app.runtime.active.iter().filter(|a| a.is_some()).count(),
                    app.bank.audio_count()
                ))
                .size(10.5)
                .color(TEXT_FAINT),
            );
        });
    });
}

// ---------------------------------------------------------------------------
// Monitor de recursos (debajo)
// ---------------------------------------------------------------------------

fn resource_bar(app: &mut OsvjApp, ui: &mut Ui) {
    egui::Panel::bottom(t("recursos"))
        .exact_size(30.0)
        .frame(
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::symmetric(12, 3)),
        )
        .show(ui, |ui| resources_content(app, ui));
}

/// Contenido del monitor de recursos, reutilizable fuera de su panel.
pub(super) fn resources_content(app: &mut OsvjApp, ui: &mut Ui) {
    let usage = app.resources.usage();
    ui.horizontal_centered(|ui| {
        ui.label(RichText::new(t("RECURSOS")).size(9.0).color(TEXT_FAINT));
        ui.add_space(6.0);

        ui.label(RichText::new(t("CPU")).size(10.0).color(TEXT_DIM));
        ui.add(
            egui::ProgressBar::new(usage.cpu)
                .desired_width(72.0)
                .fill(resource_color(usage.cpu)),
        );
        ui.label(
            RichText::new(crate::trf!("{:.0}%", usage.cpu * 100.0))
                .size(9.5)
                .monospace()
                .color(TEXT_DIM),
        );

        ui.separator();
        ui.label(RichText::new(t("RAM")).size(10.0).color(TEXT_DIM));
        ui.add(
            egui::ProgressBar::new(usage.ram_fraction())
                .desired_width(88.0)
                .fill(resource_color(usage.ram_fraction())),
        );
        if usage.ram_total > 0 {
            let used = usage.ram_used as f64 / 1_073_741_824.0;
            let total = usage.ram_total as f64 / 1_073_741_824.0;
            ui.label(
                RichText::new(crate::trf!("{used:.1} / {total:.1} GB"))
                    .size(9.5)
                    .monospace()
                    .color(TEXT_DIM),
            );
        } else {
            ui.label(RichText::new(t("—")).size(9.5).color(TEXT_FAINT));
        }

        ui.separator();
        ui.label(
            RichText::new(crate::trf!("{:.0} FPS UI", app.fps))
                .size(9.5)
                .monospace()
                .color(if app.fps >= 45.0 { GREEN } else { YELLOW }),
        );
        ui.separator();
        let video_color = if app.video_fps >= 24.0 {
            GREEN
        } else if app.video_fps >= 1.0 {
            YELLOW
        } else {
            TEXT_FAINT
        };
        ui.label(
            RichText::new(crate::trf!("VÍDEO {:.0} FPS", app.video_fps))
                .size(9.5)
                .monospace()
                .color(video_color),
        )
        .on_hover_text(t(
            "Fotogramas de vídeo que llegan de verdad a la composición, no los \
                     repintados de la interfaz",
        ));
        if app.video_dropped > 0 {
            ui.label(
                RichText::new(crate::trf!("{} descartes", app.video_dropped))
                    .size(9.5)
                    .monospace()
                    .color(YELLOW),
            )
            .on_hover_text(t(
                "Fotogramas que el reproductor descartó porque la composición iba \
                         por detrás. Si sube, baja la resolución o el FPS objetivo",
            ));
        }

        if let Some(name) = &app.gpu_name {
            ui.separator();
            ui.label(
                RichText::new(crate::trf!("GPU · {}", ellipsize(name, 30)))
                    .size(9.5)
                    .color(TEXT_DIM),
            )
            .on_hover_text(name);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let active = app.runtime.active.iter().filter(|a| a.is_some()).count();
            let pending = app.runtime.pending.len();
            ui.label(
                RichText::new(crate::trf!("{active} activa(s) · {pending} en cola"))
                    .size(9.5)
                    .color(TEXT_FAINT),
            );
            ui.separator();
            ui.label(
                RichText::new(crate::trf!("{}×{}", app.work_size.0, app.work_size.1))
                    .size(9.5)
                    .monospace()
                    .color(TEXT_FAINT),
            );
        });
    });
}

fn resource_color(fraction: f32) -> Color32 {
    if fraction < 0.65 {
        GREEN
    } else if fraction < 0.88 {
        YELLOW
    } else {
        Color32::from_rgb(220, 80, 66)
    }
}

// ---------------------------------------------------------------------------
// Navegador de medios (izquierda)
// ---------------------------------------------------------------------------

fn browser_panel(app: &mut OsvjApp, ui: &mut Ui) {
    // Un id por disposición y estado: plegado y desplegado no comparten tamaño.
    let was_open = block_open(app, Block::Browser);
    let mut open = was_open;
    let state = app.ui_prefs.active_state();
    let mut panel = egui::Panel::left((t("navegador"), app.ui_prefs.workspace, was_open));
    panel = if was_open {
        panel
            .resizable(true)
            .default_size(state.browser_w)
            .size_range(230.0..=390.0)
    } else {
        panel.resizable(false).exact_size(150.0)
    };
    let response = panel
        .frame(
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::same(8))
                .stroke(Stroke::new(1.0, STROKE)),
        )
        .show(ui, |ui| {
            let still_open = panel_header(ui, t("Navegador"), &mut open);
            if still_open && was_open {
                browser::content(app, ui);
            }
        });
    if open != was_open {
        app.set_panel_open(Block::Browser, open);
    }

    // El ancho se guarda solo si el panel ya estaba abierto en este fotograma
    // y sigue abierto: el frame del clic aún mide el estado anterior.
    if was_open && open {
        let width = response.response.rect.width();
        let stored = app.ui_prefs.active_state().browser_w;
        if (230.0..=390.0).contains(&width)
            && (stored - width).abs() > 0.5
            && !ui.ctx().input(|i| i.pointer.primary_down())
        {
            app.ui_prefs.active_state_mut().browser_w = width;
            app.save_settings();
        }
    }
}

/// Buscador de medios en todos los discos, con resultados doble-clic.
fn equipment_search(app: &mut OsvjApp, ui: &mut Ui) {
    Frame::NONE
        .fill(SUNKEN)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t("BUSCAR EN EL EQUIPO"))
                        .size(9.5)
                        .color(TEXT_FAINT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if app.search.is_busy() {
                        ui.spinner();
                    }
                    if !app.search.query.is_empty() && ui.small_button(t("×")).clicked() {
                        app.search.query.clear();
                    }
                });
            });
            ui.add(
                egui::TextEdit::singleline(&mut app.search.query)
                    .hint_text(t("Nombre del archivo, p. ej. boda"))
                    .desired_width(f32::INFINITY),
            );

            if app.search.query.trim().is_empty() {
                ui.label(
                    RichText::new(t(
                        "Busca en el perfil y en todas las unidades, sin abrir carpetas.",
                    ))
                    .size(9.0)
                    .color(TEXT_FAINT),
                );
                return;
            }

            let busy = app.search.is_busy();
            let count = app.search.results().len();
            ui.label(
                RichText::new(if busy {
                    crate::trf!("Buscando… {count} encontrado(s)")
                } else {
                    crate::trf!("{count} resultado(s)")
                })
                .size(9.0)
                .color(TEXT_FAINT),
            );

            if count == 0 {
                return;
            }

            let results: Vec<std::path::PathBuf> =
                app.search.results().iter().take(48).cloned().collect();
            let mut import_now = None;
            egui::ScrollArea::vertical()
                .max_height(150.0)
                .id_salt(t("resultados-busqueda"))
                .show(ui, |ui| {
                    for path in results {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        let dir = path
                            .parent()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default();
                        ui.horizontal(|ui| {
                            let response = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(ellipsize(&name, 24)).size(10.5).color(TEXT),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_text(path.display().to_string());
                            if response.double_clicked() {
                                import_now = Some(path.clone());
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .small_button(t("＋"))
                                    .on_hover_text(t("Añadir a la biblioteca"))
                                    .clicked()
                                {
                                    import_now = Some(path.clone());
                                }
                            });
                        });
                        ui.label(
                            RichText::new(ellipsize(&dir, 40))
                                .size(8.5)
                                .color(TEXT_FAINT),
                        );
                    }
                });

            if let Some(path) = import_now
                && let Some(source) = media_library::classify_path(&path)
            {
                app.import_browser_source(source);
            }
        });
}

/// Editor compacto del clip de la celda seleccionada.
fn clip_inspector(app: &mut OsvjApp, ui: &mut Ui) {
    let Some((layer, column)) = app.selected_cell else {
        return;
    };
    let Some(clip) = app.comp.clip(layer, column) else {
        return;
    };
    let mut name = clip.name.clone();
    let mut speed = clip.speed;
    let mut looping = clip.loop_play;
    let mut changed = false;

    Frame::NONE
        .fill(SUNKEN)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t("CLIP EN CELDA"))
                        .size(9.5)
                        .color(TEXT_FAINT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(t("Disparar")).clicked() {
                        app.trigger_cell(layer, column);
                    }
                    if ui.small_button(t("Vaciar")).clicked() {
                        app.clear_cell(layer, column);
                    }
                });
            });
            changed |= ui
                .add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY))
                .changed();
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("Velocidad")).size(10.0).color(TEXT_FAINT));
                changed |= ui
                    .add(
                        egui::Slider::new(&mut speed, 0.1..=4.0)
                            .show_value(true)
                            .max_decimals(2),
                    )
                    .changed();
            });
            changed |= ui.checkbox(&mut looping, t("Repetir al acabar")).changed();
        });

    if changed {
        if let Some(clip) = app
            .comp
            .layers
            .get_mut(layer)
            .and_then(|l| l.clips.get_mut(column))
            .and_then(Option::as_mut)
        {
            clip.name = name;
            let speed_changed = (clip.speed - speed).abs() > 1e-6;
            let loop_changed = clip.loop_play != looping;
            let timed = matches!(
                clip.source,
                project_model::MediaSource::Video(_) | project_model::MediaSource::Audio(_)
            );
            clip.speed = speed.clamp(0.1, 4.0);
            clip.loop_play = looping;
            // Vídeo o audio en marcha: reiniciar para aplicar velocidad o bucle.
            if (speed_changed || loop_changed)
                && timed
                && app.runtime.active.get(layer).copied().flatten() == Some(column)
            {
                let _ = engine::activate(
                    &app.comp,
                    &mut app.runtime,
                    &mut app.bank,
                    layer,
                    column,
                    std::time::Instant::now(),
                );
            }
        }
        app.needs_render = true;
    }
}

fn media_list(app: &mut OsvjApp, ui: &mut Ui) {
    let needle = app.media_filter.trim().to_lowercase();
    let entries: Vec<(usize, String, project_model::MediaSource)> = app
        .comp
        .media
        .iter()
        .enumerate()
        .filter(|(_, m)| needle.is_empty() || m.name.to_lowercase().contains(&needle))
        .map(|(index, m)| (index, m.name.clone(), m.source.clone()))
        .collect();

    if app.comp.media.is_empty() {
        ui.add_space(14.0);
        ui.label(
            RichText::new(
                t("La biblioteca está vacía.\nImporta imágenes, GIF, vídeo o audio, usa un generador o busca en el equipo."),
            )
            .size(12.0)
            .color(TEXT_FAINT),
        );
        return;
    }

    if entries.is_empty() {
        ui.add_space(10.0);
        ui.label(
            RichText::new(t("Ningún medio coincide con el filtro."))
                .size(11.0)
                .color(TEXT_FAINT),
        );
        return;
    }

    for (index, name, source) in entries {
        let selected = app.selected_media == Some(index);
        let mut use_now = false;
        let frame = Frame::NONE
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
            .inner_margin(Margin::same(4));
        let card = frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                let (thumb_rect, _) = ui.allocate_exact_size(vec2(66.0, 37.0), Sense::hover());
                ui.painter().rect_filled(thumb_rect, 3.0, SUNKEN);
                if let Some(id) = app.thumb_id(ui.ctx(), &source) {
                    ui.painter().image(id, thumb_rect, uv01(), Color32::WHITE);
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(ellipsize(&name, 26)).size(11.5).color(TEXT));
                    let kind = match source {
                        project_model::MediaSource::Builtin(_) => t("generador"),
                        project_model::MediaSource::Image(_) => t("imagen"),
                        project_model::MediaSource::Animated(_) => t("GIF animado"),
                        project_model::MediaSource::Sequence { .. } => t("secuencia"),
                        project_model::MediaSource::Video(_) => t("vídeo"),
                        project_model::MediaSource::Audio(_) => t("audio"),
                    };
                    if app.bank.error(&source).is_some() {
                        ui.label(
                            RichText::new(t("no se pudo cargar"))
                                .size(9.5)
                                .color(YELLOW),
                        );
                    } else {
                        ui.label(RichText::new(kind).size(9.5).color(TEXT_FAINT));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button(t("Usar"))
                        .on_hover_text(t("Colocar en la celda activa"))
                        .clicked()
                    {
                        use_now = true;
                    }
                });
            });
        });

        let response = ui.interact(
            card.response.rect,
            ui.scope_id().with((t("medio"), index)),
            Sense::click_and_drag(),
        );
        if response.drag_started() {
            response.dnd_set_drag_payload(DndPayload::Browser(source.clone()));
        }
        if response.clicked() {
            app.select_browser_source(Some(source.clone()));
        }
        if response.double_clicked() || use_now {
            app.select_browser_source(Some(source.clone()));
            app.assign_source(source.clone());
        }
        response
            .on_hover_text(source.display_name())
            .context_menu(|ui| {
                if ui.button(t("Usar en la celda seleccionada")).clicked() {
                    let source = source.clone();
                    app.assign_source(source);
                    ui.close();
                }
                if let project_model::MediaSource::Video(path) = &source {
                    let label = if app.dxv_checked.get(path).copied().unwrap_or(false) {
                        t("Ya está en DXV3")
                    } else {
                        t("Convertir a DXV3")
                    };
                    if ui
                        .add_enabled(!app.pending_dxv.contains(path), egui::Button::new(label))
                        .clicked()
                    {
                        let path = path.clone();
                        ui.close();
                        app.enqueue_dxv_manual(&path);
                    }
                }
            });
    }
}

fn generator_list(app: &mut OsvjApp, ui: &mut Ui) {
    let kinds = project_model::BuiltinVisual::all();
    for (index, kind) in kinds.iter().enumerate() {
        let selected = app.selected_generator == Some(index) && app.selected_media.is_none();
        let frame = Frame::NONE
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
            .inner_margin(Margin::same(4));
        let source = project_model::MediaSource::Builtin(*kind);
        let card = frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                let (thumb_rect, _) = ui.allocate_exact_size(vec2(76.0, 43.0), Sense::hover());
                ui.painter().rect_filled(thumb_rect, 3.0, SUNKEN);
                if let Some(id) = app.thumb_id(ui.ctx(), &source) {
                    ui.painter().image(id, thumb_rect, uv01(), Color32::WHITE);
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(t(kind.label())).size(12.0).color(TEXT));
                    ui.label(
                        RichText::new(t("visual procedural · sin ficheros"))
                            .size(9.5)
                            .color(TEXT_FAINT),
                    );
                });
            });
        });

        let response = ui.interact(
            card.response.rect,
            ui.scope_id().with((t("generador"), index)),
            Sense::click_and_drag(),
        );

        if response.drag_started() {
            response.dnd_set_drag_payload(DndPayload::Browser(source.clone()));
        }
        if response.clicked() {
            app.select_browser_source(Some(source.clone()));
        }
        if response.double_clicked() {
            app.select_browser_source(Some(source.clone()));
            app.assign_source(source);
        }
        response.context_menu(|ui| {
            if ui.button(t("Usar en la celda seleccionada")).clicked() {
                app.assign_source(project_model::MediaSource::Builtin(*kind));
                ui.close();
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Panel de capas y efectos (ventana de detalles)
// ---------------------------------------------------------------------------

fn layer_card(app: &mut OsvjApp, ui: &mut Ui, index: usize, width: f32) {
    let selected = app.selected_layer == index;
    let solo = app.runtime.solo == Some(index);
    let name = app.comp.layers[index].name.clone();
    let mut visible = app.comp.layers[index].visible;
    let mut opacity = app.comp.layers[index].opacity;
    let mut blend = app.comp.layers[index].blend;
    let mut crossfade = app.comp.layers[index].crossfade;
    let active = app.runtime.active.get(index).copied().flatten();

    ui.allocate_ui_with_layout(vec2(width, 128.0), Layout::top_down(Align::Min), |ui| {
        Frame::NONE
            .fill(if selected {
                CARD
            } else {
                Color32::from_rgb(26, 26, 29)
            })
            .corner_radius(CornerRadius::same(6))
            .stroke(Stroke::new(1.0, if selected { ORANGE } else { STROKE }))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.set_width((width - 12.0).max(120.0));
                ui.horizontal(|ui| {
                    let tag = ui.selectable_label(
                        selected,
                        RichText::new(crate::trf!("C{}", index + 1)).strong(),
                    );
                    if tag.clicked() {
                        app.selected_layer = index;
                    }
                    let title = ui.add(
                        egui::Label::new(
                            RichText::new(ellipsize(&name, 16))
                                .size(12.5)
                                .color(if visible { TEXT } else { TEXT_FAINT }),
                        )
                        .sense(Sense::click()),
                    );
                    if title.clicked() {
                        app.selected_layer = index;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .selectable_label(solo, t("Solo"))
                            .on_hover_text(t("Escuchar solo esta capa"))
                            .clicked()
                        {
                            app.runtime.solo = if solo { None } else { Some(index) };
                            app.needs_render = true;
                        }
                        if ui
                            .selectable_label(visible, t("Ver"))
                            .on_hover_text(t("Mostrar u ocultar la capa"))
                            .clicked()
                        {
                            visible = !visible;
                        }
                    });
                });

                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("Opacidad")).size(10.5).color(TEXT_FAINT));
                    ui.add(
                        egui::Slider::new(&mut opacity, 0.0..=1.0)
                            .show_value(true)
                            .max_decimals(2),
                    );
                });

                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("Mezcla")).size(10.5).color(TEXT_FAINT));
                    egui::ComboBox::from_id_salt((t("mezcla"), index))
                        .width(86.0)
                        .selected_text(t(blend.label()))
                        .show_ui(ui, |ui| {
                            for mode in project_model::BlendMode::all() {
                                ui.selectable_value(&mut blend, mode, t(mode.label()));
                            }
                        });
                    ui.label(RichText::new(t("XF")).size(10.5).color(TEXT_FAINT));
                    egui::ComboBox::from_id_salt((t("xf"), index))
                        .width(58.0)
                        .selected_text(t(crossfade.label()))
                        .show_ui(ui, |ui| {
                            for side in [
                                project_model::CrossfaderSide::Off,
                                project_model::CrossfaderSide::A,
                                project_model::CrossfaderSide::B,
                            ] {
                                ui.selectable_value(&mut crossfade, side, t(side.label()));
                            }
                        });
                });

                ui.horizontal(|ui| {
                    let clip_name = active
                        .and_then(|c| app.comp.layers[index].clips.get(c))
                        .and_then(Option::as_ref)
                        .map_or_else(|| "—".to_owned(), |c| ellipsize(&c.name, 15));
                    let color = if active.is_some() { GREEN } else { TEXT_FAINT };
                    ui.label(
                        RichText::new(crate::trf!("Clip: {clip_name}"))
                            .size(10.5)
                            .color(color),
                    );
                    if let Some(backend) = app.bank.video_backend(index) {
                        let (text, tone) = if backend == t("DXV") {
                            (t("DXV·GPU"), GREEN)
                        } else {
                            (t("ffmpeg·CPU"), YELLOW)
                        };
                        chip(ui, text, tone, Color32::from_rgb(24, 24, 28));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button(t("Detener")).clicked() {
                            app.stop_layer(index);
                        }
                        if ui
                            .small_button(t("Detalles…"))
                            .on_hover_text(t("Transformación, transición, LFO, efectos y máscara"))
                            .clicked()
                        {
                            app.selected_layer = index;
                            app.show_layer_details = true;
                        }
                    });
                });
            });
    });

    let layer = &mut app.comp.layers[index];
    layer.visible = visible;
    layer.opacity = opacity;
    layer.blend = blend;
    layer.crossfade = crossfade;
}

fn layers_panel(app: &mut OsvjApp, ui: &mut Ui) {
    let was_open = block_open(app, Block::Layers);
    let mut open = was_open;
    let state = app.ui_prefs.active_state();
    let mut panel = egui::Panel::bottom((t("capas"), app.ui_prefs.workspace, was_open));
    panel = if was_open {
        panel
            .resizable(true)
            .default_size(state.layers_h.max(168.0))
            .size_range(168.0..=400.0)
    } else {
        panel.resizable(false).exact_size(38.0)
    };
    let response = panel
        .frame(
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::symmetric(8, 6))
                .stroke(Stroke::new(1.0, STROKE)),
        )
        .show(ui, |ui| {
            let still_open = panel_header(ui, t("Capas"), &mut open);
            if still_open && was_open {
                layers_strip(app, ui);
            }
        });
    if open != was_open {
        app.set_panel_open(Block::Layers, open);
    }
    if was_open && open {
        let height = response.response.rect.height();
        let stored = app.ui_prefs.active_state().layers_h;
        if (168.0..=400.0).contains(&height)
            && (stored - height).abs() > 0.5
            && !ui.ctx().input(|i| i.pointer.primary_down())
        {
            app.ui_prefs.active_state_mut().layers_h = height;
            app.save_settings();
        }
    }
}

fn layers_column_panel(app: &mut OsvjApp, ui: &mut Ui) {
    let was_open = block_open(app, Block::Layers);
    let mut open = was_open;
    let state = app.ui_prefs.active_state();
    let mut panel = egui::Panel::right((t("capas-derecha"), app.ui_prefs.workspace, was_open));
    panel = if was_open {
        panel
            .resizable(true)
            .default_size(state.layers_w)
            .size_range(280.0..=560.0)
    } else {
        panel.resizable(false).exact_size(170.0)
    };
    let response = panel
        .frame(
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::symmetric(8, 6))
                .stroke(Stroke::new(1.0, STROKE)),
        )
        .show(ui, |ui| {
            let still_open = panel_header(ui, t("Capas"), &mut open);
            if still_open && was_open {
                layers_column(app, ui);
            }
        });
    if open != was_open {
        app.set_panel_open(Block::Layers, open);
    }
    if was_open && open {
        let width = response.response.rect.width();
        let stored = app.ui_prefs.active_state().layers_w;
        if (280.0..=560.0).contains(&width)
            && (stored - width).abs() > 0.5
            && !ui.ctx().input(|i| i.pointer.primary_down())
        {
            app.ui_prefs.active_state_mut().layers_w = width;
            app.save_settings();
        }
    }
}

fn layers_column(app: &mut OsvjApp, ui: &mut Ui) {
    // Reserva el ancho de la barra de scroll para que la tarjeta no se recorte.
    let width = (ui.available_width() - 14.0).max(200.0);
    egui::ScrollArea::vertical()
        .id_salt(t("capas-columna"))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for index in 0..app.comp.layers.len() {
                layer_card(app, ui, index, width);
                ui.add_space(4.0);
            }
        });
}

pub(super) fn layers_strip(app: &mut OsvjApp, ui: &mut Ui) {
    let count = app.comp.layers.len().max(1);
    let spacing = 4.0;
    let width = ((ui.available_width() - spacing * (count as f32 - 1.0)) / count as f32).max(150.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = spacing;
        for index in 0..app.comp.layers.len() {
            layer_card(app, ui, index, width);
        }
    });
}

/// Contenido avanzado de la capa seleccionada, en su propia ventana.
fn layer_details(app: &mut OsvjApp, ui: &mut Ui) {
    let index = app
        .selected_layer
        .min(app.comp.layers.len().saturating_sub(1));
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Nombre")).size(10.0).color(TEXT_FAINT));
        ui.add(
            egui::TextEdit::singleline(&mut app.comp.layers[index].name)
                .desired_width(f32::INFINITY),
        );
    });
    ui.add_space(2.0);
    transform_editor(app, ui, index);
    ui.separator();
    transition_editor(app, ui, index);
    ui.separator();
    lfo_editor(app, ui, index);
    ui.separator();
    effects_editor(app, ui, index);
    ui.separator();
    mask_editor(app, ui, index);
}

fn transform_editor(app: &mut OsvjApp, ui: &mut Ui, index: usize) {
    ui.label(theme::section(t("Transformación")));
    let mut tr = app.comp.layers[index].transform;

    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Pos")).size(10.0).color(TEXT_FAINT));
        small_drag(
            ui,
            &mut tr.x,
            0.01,
            -1.0..=1.0,
            t("Desplazamiento horizontal (-1 a 1)"),
        );
        small_drag(
            ui,
            &mut tr.y,
            0.01,
            -1.0..=1.0,
            t("Desplazamiento vertical (-1 a 1)"),
        );
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Escala")).size(10.0).color(TEXT_FAINT));
        small_drag(
            ui,
            &mut tr.scale,
            0.01,
            0.05..=4.0,
            t("Escala del contenido"),
        );
        ui.label(RichText::new(t("Giro")).size(10.0).color(TEXT_FAINT));
        small_drag(
            ui,
            &mut tr.rotation,
            0.5,
            -180.0..=180.0,
            t("Rotación en grados"),
        );
        if ui.small_button(t("Restablecer")).clicked() {
            tr = project_model::TransformConfig::default();
        }
    });
    app.comp.layers[index].transform = tr;
}

fn transition_editor(app: &mut OsvjApp, ui: &mut Ui, index: usize) {
    ui.label(theme::section(t("Transición de clip")));
    let mut transition = app.comp.layers[index].transition;
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Duración")).size(10.0).color(TEXT_FAINT));
        small_drag(
            ui,
            &mut transition.duration,
            0.01,
            0.0..=10.0,
            t("Segundos de fundido al entrar un clip nuevo (0 = corte seco)"),
        );
        ui.label(RichText::new(t("s")).size(10.0).color(TEXT_FAINT));
        egui::ComboBox::from_id_salt((t("transicion-curva"), index))
            .width(86.0)
            .selected_text(t(transition.easing.label()))
            .show_ui(ui, |ui| {
                for easing in project_model::Easing::all() {
                    ui.selectable_value(&mut transition.easing, easing, t(easing.label()));
                }
            });
    });
    app.comp.layers[index].transition = transition;
}

fn lfo_editor(app: &mut OsvjApp, ui: &mut Ui, index: usize) {
    ui.label(theme::section(t("LFO sincronizado")));
    let mut lfo = app.comp.layers[index].lfo;
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Destino")).size(10.0).color(TEXT_FAINT));
        egui::ComboBox::from_id_salt((t("lfo-destino"), index))
            .width(116.0)
            .selected_text(t(lfo.target.label()))
            .show_ui(ui, |ui| {
                for target in project_model::LfoTarget::all() {
                    ui.selectable_value(&mut lfo.target, target, t(target.label()));
                }
            });
        if lfo.target != project_model::LfoTarget::Off {
            egui::ComboBox::from_id_salt((t("lfo-onda"), index))
                .width(96.0)
                .selected_text(t(lfo.wave.label()))
                .show_ui(ui, |ui| {
                    for wave in project_model::LfoWave::all() {
                        ui.selectable_value(&mut lfo.wave, wave, t(wave.label()));
                    }
                });
        }
    });
    if lfo.target != project_model::LfoTarget::Off {
        egui::Grid::new((t("lfo-valores"), index))
            .num_columns(2)
            .spacing([8.0, 3.0])
            .show(ui, |ui| {
                ui.label(RichText::new(t("Periodo")).size(10.0).color(TEXT_FAINT));
                ui.add(
                    egui::Slider::new(&mut lfo.rate_beats, 0.25..=32.0)
                        .suffix(t(" beats"))
                        .max_decimals(2),
                );
                ui.end_row();
                ui.label(RichText::new(t("Profundidad")).size(10.0).color(TEXT_FAINT));
                ui.add(egui::Slider::new(&mut lfo.depth, 0.0..=1.0).max_decimals(2));
                ui.end_row();
                ui.label(RichText::new(t("Desfase")).size(10.0).color(TEXT_FAINT));
                ui.add(egui::Slider::new(&mut lfo.phase, 0.0..=1.0).max_decimals(2));
                ui.end_row();
            });
    }
    app.comp.layers[index].lfo = lfo;
}

fn mask_editor(app: &mut OsvjApp, ui: &mut Ui, index: usize) {
    ui.label(theme::section(t("Máscara")));
    let mut mask = app.comp.layers[index].mask;
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Forma")).size(10.0).color(TEXT_FAINT));
        egui::ComboBox::from_id_salt((t("mascara"), index))
            .width(130.0)
            .selected_text(t(mask.shape.label()))
            .show_ui(ui, |ui| {
                for shape in [
                    project_model::MaskShape::Off,
                    project_model::MaskShape::Rect,
                    project_model::MaskShape::Ellipse,
                ] {
                    ui.selectable_value(&mut mask.shape, shape, t(shape.label()));
                }
            });
        ui.checkbox(&mut mask.invert, t("Invertir"));
    });
    if mask.shape != project_model::MaskShape::Off {
        egui::Grid::new((t("mascara-valores"), index))
            .num_columns(2)
            .spacing([8.0, 3.0])
            .show(ui, |ui| {
                ui.label(RichText::new(t("Tamaño")).size(10.0).color(TEXT_FAINT));
                ui.add(egui::Slider::new(&mut mask.size, 0.05..=1.5).max_decimals(2));
                ui.end_row();
                ui.label(RichText::new(t("Borde")).size(10.0).color(TEXT_FAINT));
                ui.add(egui::Slider::new(&mut mask.feather, 0.0..=0.9).max_decimals(2));
                ui.end_row();
                ui.label(RichText::new(t("Centro X")).size(10.0).color(TEXT_FAINT));
                ui.add(egui::Slider::new(&mut mask.x, 0.0..=1.0).max_decimals(2));
                ui.end_row();
                ui.label(RichText::new(t("Centro Y")).size(10.0).color(TEXT_FAINT));
                ui.add(egui::Slider::new(&mut mask.y, 0.0..=1.0).max_decimals(2));
                ui.end_row();
            });
    }
    app.comp.layers[index].mask = mask;
}

fn effects_editor(app: &mut OsvjApp, ui: &mut Ui, index: usize) {
    ui.label(theme::section(t("Efectos por capa")));
    for slot in 0..app.comp.layers[index].effects.len() {
        let effect = &mut app.comp.layers[index].effects[slot];
        Frame::NONE
            .fill(SUNKEN)
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::same(5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut effect.enabled, t(""));
                    let mut kind = effect.kind;
                    egui::ComboBox::from_id_salt((t("efecto"), index, slot))
                        .width(146.0)
                        .selected_text(t(effect.kind.label()))
                        .show_ui(ui, |ui| {
                            for candidate in project_model::EffectKind::all() {
                                ui.selectable_value(&mut kind, candidate, t(candidate.label()));
                            }
                        });
                    if kind != effect.kind {
                        effect.kind = kind;
                        effect.enabled = true;
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button(t("Quitar")).clicked() {
                            effect.enabled = false;
                        }
                    });
                });
                if effect.enabled {
                    let kind = effect.kind;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(kind.param1_label())
                                .size(10.0)
                                .color(TEXT_FAINT),
                        );
                        ui.add(
                            egui::Slider::new(&mut effect.amount, 0.0..=1.0)
                                .show_value(true)
                                .max_decimals(2),
                        );
                    });
                    if let Some(label) = kind.param2_label() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(label).size(10.0).color(TEXT_FAINT));
                            ui.add(
                                egui::Slider::new(&mut effect.amount2, 0.0..=1.0)
                                    .show_value(true)
                                    .max_decimals(2),
                            );
                        });
                    }
                    if kind == project_model::EffectKind::Plugin {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t("Preset")).size(10.0).color(TEXT_FAINT));
                            let mut name = effect.plugin.clone().unwrap_or_default();
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut name)
                                        .desired_width(140.0)
                                        .hint_text(t("mi-plugin")),
                                )
                                .changed()
                            {
                                let name = name.trim();
                                effect.plugin = if name.is_empty() {
                                    None
                                } else {
                                    Some(name.to_owned())
                                };
                            }
                        });
                        ui.label(
                            RichText::new(t(
                                "Crea plugins/<preset>.json en la carpeta de datos (exposure, \
                                 contrast, saturation, tint, mix).",
                            ))
                            .size(9.0)
                            .color(TEXT_FAINT),
                        );
                    }
                }
            });
    }
    ui.label(
        RichText::new(t(
            "Dos ranuras por capa. El LFO puede modular el parámetro principal de cada ranura.",
        ))
        .size(9.5)
        .color(TEXT_FAINT),
    );
}

// ---------------------------------------------------------------------------
// Rejilla de clips (abajo)
// ---------------------------------------------------------------------------

fn clip_grid_panel(app: &mut OsvjApp, ui: &mut Ui) {
    let was_open = block_open(app, Block::Grid);
    let mut open = was_open;
    let state = app.ui_prefs.active_state();
    let mut panel = egui::Panel::bottom((t("rejilla"), app.ui_prefs.workspace, was_open));
    panel = if was_open {
        panel
            .resizable(true)
            .default_size(state.grid_h)
            .size_range(170.0..=460.0)
    } else {
        panel.resizable(false).exact_size(38.0)
    };
    let response = panel
        .frame(
            Frame::NONE
                .fill(PANEL)
                .inner_margin(Margin::symmetric(8, 6))
                .stroke(Stroke::new(1.0, STROKE)),
        )
        .show(ui, |ui| {
            let still_open = panel_header(ui, t("Rejilla"), &mut open);
            if still_open && was_open {
                grid::draw(app, ui);
            }
        });
    if open != was_open {
        app.set_panel_open(Block::Grid, open);
    }
    if was_open && open {
        let height = response.response.rect.height();
        let stored = app.ui_prefs.active_state().grid_h;
        if (170.0..=460.0).contains(&height)
            && (stored - height).abs() > 0.5
            && !ui.ctx().input(|i| i.pointer.primary_down())
        {
            app.ui_prefs.active_state_mut().grid_h = height;
            app.save_settings();
        }
    }
}

// ---------------------------------------------------------------------------
// Zona central
// ---------------------------------------------------------------------------

fn center(app: &mut OsvjApp, ui: &mut Ui) {
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(BG).inner_margin(Margin::symmetric(10, 8)))
        .show(ui, |ui| {
            if block_open(app, Block::Monitors) {
                monitors(app, ui);
            } else {
                ui.centered_and_justified(|ui| {
                    if ui
                        .button(t("Mostrar monitores"))
                        .on_hover_text(t("Vuelve a mostrar la composición y el preview"))
                        .clicked()
                    {
                        app.set_monitors(true);
                    }
                });
            }
        });
}

/// Barra de acciones, pestañas y monitores, sin `CentralPanel`.
pub(super) fn monitors(app: &mut OsvjApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        tab_button(app, ui, Tab::Composition, t("Composición"));
        tab_button(app, ui, Tab::Preview, t("Preview / En vivo"));
        tab_button(app, ui, Tab::Output, t("Salida / Mapeo"));
        ui.separator();

        let blackout = app.blackout;
        if ui
            .selectable_label(blackout, t("Negro"))
            .on_hover_text(t("Apagón de salida sin detener clips (B)"))
            .clicked()
        {
            app.toggle_blackout();
        }

        let mut autopilot = app.comp.autopilot.enabled;
        if ui
            .selectable_label(autopilot, t("Auto"))
            .on_hover_text(t("Piloto automático de columnas (A)"))
            .clicked()
        {
            autopilot = !autopilot;
            app.comp.autopilot.enabled = autopilot;
            app.runtime.autopilot_next = None;
            app.mark_status(if autopilot {
                t("Piloto automático activado")
            } else {
                t("Piloto automático desactivado")
            });
        }
        if autopilot {
            egui::ComboBox::from_id_salt(t("auto-intervalo"))
                .width(76.0)
                .selected_text(crate::trf!(
                    "{:.0} beats",
                    app.comp.autopilot.interval_beats
                ))
                .show_ui(ui, |ui| {
                    for beats in [2.0_f64, 4.0, 8.0, 16.0, 32.0] {
                        if ui
                            .selectable_label(
                                (app.comp.autopilot.interval_beats - beats).abs() < 0.5,
                                crate::trf!("{beats:.0} beats"),
                            )
                            .clicked()
                        {
                            app.comp.autopilot.interval_beats = beats;
                            app.runtime.autopilot_next = None;
                        }
                    }
                });
            ui.label(RichText::new(t("Orden")).size(10.0).color(TEXT_FAINT));
            egui::ComboBox::from_id_salt(t("auto-orden"))
                .width(96.0)
                .selected_text(t(app.comp.autopilot.mode.label()))
                .show_ui(ui, |ui| {
                    for mode in [
                        project_model::AutopilotMode::Sequential,
                        project_model::AutopilotMode::Random,
                    ] {
                        ui.selectable_value(&mut app.comp.autopilot.mode, mode, t(mode.label()));
                    }
                });
        }

        ui.separator();
        let details = app.show_layer_details;
        if ui
            .selectable_label(
                details,
                crate::trf!("Capa {} · detalles", app.selected_layer + 1),
            )
            .on_hover_text(t("Transformación, transición, LFO, efectos y máscara"))
            .clicked()
        {
            app.show_layer_details = !details;
        }
        if ui
            .small_button(t("Parar todo"))
            .on_hover_text(t("Detiene todas las capas (Esc)"))
            .clicked()
        {
            app.stop_all();
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if matches!(app.tab, Tab::Composition | Tab::Preview) {
                if ui
                    .button(t("Pantalla completa (F11)"))
                    .on_hover_text(t("Proyecta la ventana principal completa"))
                    .clicked()
                {
                    app.toggle_fullscreen(ui.ctx());
                }
                chip(
                    ui,
                    &crate::trf!(
                        "{} capas · {} columnas",
                        app.comp.layers.len(),
                        project_model::COLUMNS
                    ),
                    TEXT_FAINT,
                    Color32::from_rgb(24, 24, 28),
                );
            }
        });
    });
    ui.separator();
    match app.tab {
        Tab::Composition => monitors_view(app, ui),
        Tab::Preview => live::tab(app, ui),
        Tab::Output => output::tab(app, ui),
    }
}

fn tab_button(app: &mut OsvjApp, ui: &mut Ui, tab: Tab, text: &str) {
    let selected = app.tab == tab;
    let button = egui::Button::new(RichText::new(text).size(12.5).color(if selected {
        Color32::from_rgb(16, 10, 4)
    } else {
        TEXT
    }))
    .fill(if selected { ORANGE } else { CARD })
    .corner_radius(CornerRadius::same(4));
    if ui.add(button).clicked() {
        app.tab = tab;
        app.needs_render = true;
    }
}

/// Tres monitores en paralelo: composición, preview del clip y salida en vivo.
fn monitors_view(app: &mut OsvjApp, ui: &mut Ui) {
    let avail = ui.available_size();
    let spacing = 8.0;
    let height = avail.y.max(160.0);
    let total_w = (avail.x - spacing * 2.0).max(320.0);
    let comp_w = (total_w * 0.48).max(200.0);
    let side_w = ((total_w - comp_w) * 0.5).max(140.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (comp_rect, _) = ui.allocate_exact_size(vec2(comp_w, height), Sense::hover());
        draw_composition(app, ui, comp_rect);
        ui.add_space(spacing);
        let (preview_rect, _) = ui.allocate_exact_size(vec2(side_w, height), Sense::hover());
        ui.add_space(spacing);
        let (live_rect, _) = ui.allocate_exact_size(vec2(side_w, height), Sense::hover());
        live::draw_pair(app, ui, preview_rect, live_rect);
    });
}

fn draw_composition(app: &mut OsvjApp, ui: &mut Ui, rect: Rect) {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::same(4), Color32::BLACK);

    let aspect = if app.frame.width == 0 {
        16.0 / 9.0
    } else {
        app.frame.width as f32 / app.frame.height as f32
    };
    let target = fit_rect(rect.shrink(2.0), aspect);
    painter.rect_filled(target, 0.0, Color32::BLACK);

    if let Some(texture) = app.frame_id() {
        painter.image(texture, target, uv01(), Color32::WHITE);
    }
    painter.rect_stroke(
        rect.shrink(1.0),
        CornerRadius::same(4),
        Stroke::new(1.0, STROKE),
        StrokeKind::Inside,
    );

    if !app.any_active() {
        painter.text(
            target.center() - vec2(0.0, 12.0),
            Align2::CENTER_CENTER,
            t("SIN SEÑAL"),
            FontId::proportional(22.0),
            Color32::from_rgb(70, 70, 78),
        );
        painter.text(
            target.center() + vec2(0.0, 14.0),
            Align2::CENTER_CENTER,
            t("Pulsa una celda de la rejilla o las teclas 1–8"),
            FontId::proportional(13.0),
            TEXT_FAINT,
        );
    }

    // Etiquetas de estado sobre la previsualización.
    painter.text(
        target.left_top() + vec2(8.0, 6.0),
        Align2::LEFT_TOP,
        crate::trf!("{} × {}", app.frame.width, app.frame.height),
        FontId::monospace(10.0),
        Color32::from_rgb(210, 210, 215),
    );
    let active_count = app.runtime.active.iter().filter(|a| a.is_some()).count();
    painter.text(
        target.left_top() + vec2(8.0, 20.0),
        Align2::LEFT_TOP,
        crate::trf!("{active_count} capa(s) activa(s)"),
        FontId::proportional(10.0),
        TEXT_DIM,
    );
    painter.text(
        target.right_top() + vec2(-8.0, 6.0),
        Align2::RIGHT_TOP,
        crate::trf!("{:.0} UI · {:.0} vídeo", app.fps, app.video_fps),
        FontId::monospace(10.0),
        if app.video_fps >= 24.0 || app.video_fps < 1.0 {
            GREEN
        } else {
            YELLOW
        },
    );
    if app.runtime.has_pending() {
        painter.text(
            target.right_top() + vec2(-8.0, 20.0),
            Align2::RIGHT_TOP,
            t("disparo en cola"),
            FontId::proportional(10.0),
            YELLOW,
        );
    }
    painter.text(
        target.right_bottom() + vec2(-8.0, -6.0),
        Align2::RIGHT_BOTTOM,
        APP_NAME,
        FontId::proportional(10.0),
        Color32::from_rgba_unmultiplied(255, 255, 255, 46),
    );
}

// ---------------------------------------------------------------------------
// Paneles auxiliares integrados (Ajustes, Ayuda, Detalles)
// ---------------------------------------------------------------------------

/// Muestra Ajustes, Ayuda y Detalles como paneles laterales de la propia app,
/// sin ventanas flotantes con barra de título independiente.
fn auxiliary_panels(app: &mut OsvjApp, ui: &mut Ui) {
    if app.show_settings {
        let mut open = true;
        drawer_panel(ui, t("ajustes"), t("Ajustes"), 460.0, &mut open, |ui| {
            settings_content(app, ui);
        });
        if !open {
            app.show_settings = false;
        }
    }
    if app.show_help {
        let mut open = true;
        drawer_panel(ui, t("ayuda"), t("Ayuda rápida"), 560.0, &mut open, |ui| {
            help_content(app, ui);
        });
        if !open {
            app.show_help = false;
        }
    }
    if app.show_layer_details {
        let mut open = true;
        let title = crate::trf!("Detalles · Capa {}", app.selected_layer + 1);
        drawer_panel(ui, t("detalles"), &title, 380.0, &mut open, |ui| {
            layer_details(app, ui);
        });
        if !open {
            app.show_layer_details = false;
        }
    }
}

/// Panel lateral de cristal integrado en el layout de la app.
fn drawer_panel(
    ui: &mut Ui,
    id: &str,
    title: &str,
    width: f32,
    open: &mut bool,
    add_contents: impl FnOnce(&mut Ui),
) {
    let max_width = (ui.ctx().viewport_rect().width() * 0.48).clamp(340.0, width);
    egui::Panel::right((t("panel-aux"), id))
        .resizable(false)
        .exact_size(max_width)
        .frame(
            theme::popup_frame()
                .fill(theme::SURFACE_2)
                .inner_margin(Margin::same(16)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(18.0).strong().color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::pill_button(ui, t("Cerrar")).clicked() {
                        *open = false;
                    }
                });
            });
            ui.add_space(4.0);
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt((t("panel-aux-scroll"), id))
                .auto_shrink([false, false])
                .show(ui, add_contents);
        });
}

fn help_content(app: &mut OsvjApp, ui: &mut Ui) {
    ui.label(
        RichText::new(t("OpenSource VJ · mezclador de vídeo en directo"))
            .strong()
            .size(15.0),
    );
    ui.label(
        RichText::new(t(
            "Cuatro capas, ocho columnas de clips, efectos en CPU y mapeo de salidas con cortes. \
             Está inspirado en el flujo de trabajo clásico de VJ, con identidad y motores propios.",
        ))
        .size(12.0)
        .color(TEXT_DIM),
    );
    ui.separator();

    ui.label(theme::section(t("Flujo de trabajo")));
    for line in [
        t(
            "1. Importa con «Importar», arrastra ficheros o escribe en «Buscar en el equipo» para encontrar medios sin abrir carpetas.",
        ),
        t(
            "2. La lista «Biblioteca» muestra los medios añadidos; doble clic para colocarlos en la celda activa.",
        ),
        t(
            "3. Las capas están en la franja sobre la rejilla: volumen, mezcla, crossfader y «Detalles…» para lo avanzado.",
        ),
        t(
            "4. El thumbnail de una celda lanza el clip; la franja del nombre solo lo selecciona para Preview.",
        ),
        t(
            "5. Las teclas 1–8 disparan columnas completas; el reloj arranca con Espacio (nada suena solo).",
        ),
        t(
            "6. La pestaña «Composición» muestra composición, preview y en vivo en paralelo; la barra inferior indica CPU, RAM, FPS y GPU.",
        ),
        t("7. Activa Transición y LFO en la capa seleccionada para fundidos y modulación al BPM."),
        t("8. «Auto» dispara columnas solo cada N beats; «Negro» hace un apagón instantáneo."),
        t(
            "9. En «Preview / En vivo» abre la composición en otro monitor con su selector de pantalla.",
        ),
        t(
            "10. En «Salida / Mapeo» crea cortes (rectángulo, elipse o esquinas redondeadas) y abre la salida.",
        ),
        t(
            "11. Los vídeos que no son DXV3 se usan tal cual; conviértelos a DXV3 desde el clic derecho del medio o en Ajustes → Convertidor DXV3.",
        ),
    ] {
        ui.label(RichText::new(line).size(12.0));
    }

    ui.add_space(4.0);
    ui.label(theme::section(t("Atajos")));
    egui::Grid::new(t("tabla-atajos"))
        .num_columns(2)
        .spacing([18.0, 3.0])
        .striped(true)
        .show(ui, |ui| {
            for (key, action) in [
                (t("Espacio"), t("Reproducir / pausar el reloj musical")),
                (t("1 – 8"), t("Disparar la columna completa")),
                (t("A"), t("Activar / desactivar el piloto automático")),
                (t("B"), t("Apagón de salida sin detener clips")),
                (t("Esc"), t("Cerrar ventanas y detener todas las capas")),
                (t("Ctrl+S"), t("Guardar proyecto")),
                (t("Ctrl+Mayús+S"), t("Guardar como…")),
                (t("Ctrl+O"), t("Abrir proyecto")),
                (t("Ctrl+N"), t("Nueva demo")),
                (t("R"), t("Empezar / terminar la grabación a MP4")),
                (t("H o F1"), t("Abrir la ayuda rápida")),
                (
                    t("F2"),
                    t("Ajustes y control (convertidor DXV3, MIDI, OSC, DMX, grabación)"),
                ),
                (
                    t("F3"),
                    t("Alternar Composición / Preview / Salida y mapeo"),
                ),
                (t("F11"), t("Pantalla completa de la ventana principal")),
                (
                    t("F (ventana de salida)"),
                    t("Pantalla completa de la salida"),
                ),
                (
                    t("Esc (ventana de salida)"),
                    t("Salir de pantalla completa"),
                ),
            ] {
                ui.label(RichText::new(key).monospace().size(11.0).color(ORANGE));
                ui.label(RichText::new(action).size(11.0));
                ui.end_row();
            }
        });

    ui.add_space(4.0);
    ui.label(theme::section(t("Vídeo y formatos")));
    ui.label(
        RichText::new(crate::trf!(
            "Vídeo: {}. Los DXV3 se reproducen en la GPU sin ffmpeg; el resto usa ffmpeg en \
             streaming (y puede convertirse a DXV3 manualmente). Audio: MP3, WAV, FLAC, OGG y M4A. \
             Imágenes: PNG, JPEG, WebP, BMP. Animaciones: GIF. Secuencias: carpeta de imágenes numeradas.",
            if video_io::is_available() {
                t("disponible")
            } else {
                t("no encontrado (instala ffmpeg o define OSVJ_FFMPEG)")
            }
        ))
        .size(11.5)
        .color(TEXT_DIM),
    );

    ui.add_space(4.0);
    ui.label(theme::section(t("Alcance de esta versión")));
    ui.label(
        RichText::new(
            t("Incluye audio real con análisis de espectro, MIDI con learn, OSC, salida DMX por \
             Art-Net, grabación a MP4 con ffmpeg, corrección de perspectiva y formas de corte para \
             pantallas LED, selector de monitor por salida, pestaña Preview / En vivo, reproductor y \
             convertidor DXV3 con texturas comprimidas en GPU, máscaras de capa, transiciones con curva, \
             LFO sincronizado al BPM, piloto automático, 13 modos de mezcla y plugins declarativos. La \
             composición usa todos los núcleos y la presentación va por GPU; los DXV3 se decodifican en \
             la GPU y el resto con ffmpeg. NDI y los plugins con código nativo quedan fuera por licencia \
             y seguridad."),
        )
        .size(11.0)
        .color(TEXT_FAINT),
    );

    ui.separator();
    ui.horizontal(|ui| {
        if accent_button(ui, t("Cargar demo")).clicked() {
            app.new_demo();
        }
        if ui.button(t("Proyecto vacío")).clicked() {
            app.new_empty();
        }
        if ui.button(t("Abrir proyecto…")).clicked() {
            app.open_dialog();
        }
        if ui.button(t("Carpeta de datos")).clicked() {
            let dir = crate::app::data_dir();
            let _ = std::process::Command::new(t("explorer")).arg(dir).spawn();
        }
    });
}

fn settings_content(app: &mut OsvjApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(theme::section("Idioma / Language"));
        language_selector(app, ui);
    });
    ui.separator();
    ui.label(theme::section(t("Rendimiento")));
    ui.horizontal(|ui| {
        ui.label(t("Resolución de trabajo"));
        let current = app.work_size;
        egui::ComboBox::from_id_salt(t("resolucion"))
            .selected_text(crate::trf!("{}×{}", current.0, current.1))
            .show_ui(ui, |ui| {
                for size in [(640, 360), (960, 540), (1280, 720), (1600, 900)] {
                    let label = crate::trf!("{}×{}", size.0, size.1);
                    if ui.selectable_label(app.work_size == size, label).clicked() {
                        app.set_work_size(size);
                        app.needs_render = true;
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label(t("Fotogramas objetivo"));
        for fps in [30.0_f32, 60.0, 90.0] {
            let selected = (app.target_fps - fps).abs() < 0.5;
            if ui
                .selectable_label(selected, crate::trf!("{fps:.0}"))
                .clicked()
            {
                app.set_target_fps(fps);
            }
        }
    });
    ui.label(
        RichText::new(t("Baja la resolución si usas muchas capas con desenfoque."))
            .size(10.5)
            .color(TEXT_FAINT),
    );

    ui.separator();
    ui.label(theme::section(t("Convertidor DXV3")));
    ui.label(
        RichText::new(t(
            "Convierte MP4, MOV, ProRes, H.264… a DXV3 (.mov). DXV3 es el códec de VJ por \
             excelencia: se decodifica mucho mejor y libera CPU para la composición.",
        ))
        .size(10.5)
        .color(TEXT_FAINT),
    );
    if ui
        .checkbox(
            &mut app.auto_dxv,
            t("Convertir automáticamente los vídeos importados"),
        )
        .changed()
        && app.auto_dxv
    {
        app.next_dxv_sweep = std::time::Instant::now();
    }
    ui.label(
        RichText::new(t(
            "La conversión se pausa mientras el reloj está en marcha o se graba, y sigue \
             sola al parar. Así no roba CPU al directo.",
        ))
        .size(10.0)
        .color(TEXT_FAINT),
    );
    ui.horizontal(|ui| {
        ui.label(t("Altura objetivo"));
        ui.add(
            egui::DragValue::new(&mut app.converter.max_height)
                .range(0..=2160)
                .speed(10.0)
                .custom_formatter(|value, _| {
                    if value <= 0.0 {
                        t("original").to_owned()
                    } else {
                        crate::trf!("{} px", value as u32)
                    }
                }),
        );
        ui.label(
            RichText::new(t("(720 recomendado · 0 = original)"))
                .size(10.0)
                .color(TEXT_FAINT),
        );
    });
    ui.horizontal(|ui| {
        let selected_video = app
            .selected_media
            .and_then(|index| app.comp.media.get(index))
            .is_some_and(|entry| matches!(entry.source, project_model::MediaSource::Video(_)));
        if ui
            .add_enabled(
                selected_video,
                egui::Button::new(t("Optimizar el seleccionado")),
            )
            .on_hover_text(t(
                "Convierte ahora a DXV3 el vídeo elegido en la biblioteca",
            ))
            .clicked()
        {
            app.optimize_selected();
        }
        if !app.dxv_failed.is_empty() && ui.button(t("Reintentar fallidos")).clicked() {
            app.dxv_failed.clear();
            app.dxv_checked.clear();
            app.next_dxv_sweep = std::time::Instant::now();
            app.mark_status(t(
                "Se reintentará la optimización de los vídeos que fallaron",
            ));
        }
    });
    if !app.dxv_failed.is_empty() {
        ui.label(
            RichText::new(crate::trf!(
                "{} vídeo(s) no se pudieron convertir. Revisa el log y reintenta.",
                app.dxv_failed.len()
            ))
            .size(10.5)
            .color(YELLOW),
        );
    }
    if app.converter.queued() > 0 {
        ui.label(
            RichText::new(crate::trf!(
                "{} conversión(es) en cola",
                app.converter.queued()
            ))
            .size(10.5)
            .color(YELLOW),
        );
    }
    ui.horizontal(|ui| {
        ui.label(t("FPS"));
        ui.add(
            egui::DragValue::new(&mut app.converter.fps)
                .range(1.0..=240.0)
                .speed(1.0),
        );
        ui.checkbox(&mut app.converter.dxt5, t("Conservar alfa (DXT5)"));
        if app.converter.running {
            let frames = app
                .converter
                .progress
                .load(std::sync::atomic::Ordering::Relaxed);
            ui.label(
                RichText::new(crate::trf!(
                    "Convirtiendo… {frames} fotogramas · {:.0} s",
                    app.converter.elapsed()
                ))
                .size(10.5)
                .color(YELLOW),
            );
            if ui.button(t("Cancelar")).clicked() {
                app.converter.cancel();
            }
        } else if ui.button(t("Elegir vídeo…")).clicked() {
            if let Some(input) = rfd::FileDialog::new()
                .add_filter(
                    t("Vídeo"),
                    &[
                        t("mp4"),
                        t("mov"),
                        t("mkv"),
                        t("avi"),
                        t("webm"),
                        t("m4v"),
                        t("wmv"),
                        t("mxf"),
                        t("mts"),
                    ],
                )
                .pick_file()
            {
                let output = dxv::suggested_output(&input);
                match app.converter.start(input, output.clone()) {
                    Ok(()) => {
                        app.mark_status(crate::trf!("Convirtiendo a DXV3: {}", output.display()))
                    }
                    Err(err) => app.mark_status(crate::trf!("DXV3: {err}")),
                }
            }
        }
    });
    if let Some(output) = app.converter.output.clone()
        && app.converter.running
    {
        ui.label(
            RichText::new(crate::trf!("Destino: {}", output.display()))
                .size(10.0)
                .color(TEXT_FAINT),
        );
    }

    ui.separator();
    ui.label(theme::section(t("Control en directo")));
    ui.horizontal(|ui| {
        ui.label(t("MIDI"));
        let selected = app
            .midi_port
            .clone()
            .unwrap_or_else(|| crate::trf!("Sin MIDI"));
        egui::ComboBox::from_id_salt(t("puerto-midi"))
            .width(190.0)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(app.midi_port.is_none(), t("Sin MIDI"))
                    .clicked()
                {
                    app.select_midi_port(None);
                }
                let ports = app.midi_ports.clone();
                for (index, name) in ports.iter().enumerate() {
                    let active = app.midi_port.as_deref() == Some(name.as_str());
                    if ui.selectable_label(active, name).clicked() {
                        app.select_midi_port(Some(index));
                    }
                }
            });
        if ui.small_button(t("Actualizar")).clicked() {
            app.refresh_midi_ports();
        }
    });
    if let Some(last) = app.midi.last_message() {
        ui.label(
            RichText::new(crate::trf!("Último MIDI: {last}"))
                .size(10.0)
                .color(TEXT_FAINT),
        );
    }

    ui.label(theme::section(t("MIDI learn")));
    if let Some(target) = app.midi_learn {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(crate::trf!("Esperando CC para «{}»…", t(target.label())))
                    .size(10.5)
                    .color(YELLOW),
            );
            if ui.small_button(t("Cancelar")).clicked() {
                app.cancel_midi_learn();
            }
        });
    } else {
        egui::Grid::new(t("midi-learn-objetivos"))
            .num_columns(3)
            .spacing([6.0, 2.0])
            .show(ui, |ui| {
                for target in crate::app::MidiTarget::all() {
                    if ui
                        .small_button(crate::trf!("Aprender {}", t(target.label())))
                        .clicked()
                    {
                        app.start_midi_learn(target);
                    }
                    ui.end_row();
                }
            });
    }
    if !app.midi_bindings.is_empty() {
        let bindings = app.midi_bindings.clone();
        for binding in bindings {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::trf!(
                        "CC{:<3} → {}",
                        binding.controller,
                        t(binding.target.label())
                    ))
                    .size(10.5)
                    .color(TEXT_DIM),
                );
                if ui.small_button(t("Quitar")).clicked() {
                    app.remove_midi_binding(binding.controller);
                }
            });
        }
        if ui
            .small_button(t("Borrar todas las asociaciones"))
            .clicked()
        {
            app.clear_midi_bindings();
        }
    } else {
        ui.label(
            RichText::new(t("Aún no hay asociaciones aprendidas."))
                .size(10.0)
                .color(TEXT_FAINT),
        );
    }

    ui.horizontal(|ui| {
        ui.label(t("OSC"));
        let mut port = app.osc_port;
        let response = ui.add(
            egui::DragValue::new(&mut port)
                .range(1024..=65_535)
                .speed(1.0),
        );
        if response.drag_stopped() || response.lost_focus() {
            app.set_osc_port(port);
        }
        let label = if app.osc.running() {
            t("Detener OSC")
        } else {
            t("Iniciar OSC")
        };
        if ui.button(label).clicked() {
            app.toggle_osc();
        }
        ui.label(
            RichText::new(t("UDP · /osvj/column/1 … /osvj/master"))
                .size(9.5)
                .color(TEXT_FAINT),
        );
    });
    if let Some(last) = app.osc.last_message() {
        ui.label(
            RichText::new(crate::trf!("Último OSC: {last}"))
                .size(10.0)
                .color(TEXT_FAINT),
        );
    }

    ui.horizontal(|ui| {
        let mut enabled = app.dmx_enabled;
        if ui.checkbox(&mut enabled, t("Art-Net")).changed() {
            app.set_dmx_enabled(enabled);
        }
        let mut target = app.dmx_target.clone();
        let response = ui.add(
            egui::TextEdit::singleline(&mut target)
                .desired_width(130.0)
                .hint_text(t("IP o IP:puerto")),
        );
        if response.lost_focus() {
            let universe = app.dmx_universe;
            app.set_dmx_target(target, universe);
        }
        ui.label(t("Universo"));
        let mut universe = app.dmx_universe;
        let response = ui.add(egui::DragValue::new(&mut universe).range(0..=32_767));
        if response.drag_stopped() || response.lost_focus() {
            let target = app.dmx_target.clone();
            app.set_dmx_target(target, universe);
        }
    });
    if app.dmx_enabled {
        ui.label(
            RichText::new(crate::trf!(
                "Art-Net activo · {} paquete(s) · universo {}",
                app.dmx.sent(),
                app.dmx.universe()
            ))
            .size(10.0)
            .color(TEXT_FAINT),
        );
    }
    ui.label(
        RichText::new(t(
            "MIDI: notas 36–43 disparan columnas, CC1 crossfader, CC7 maestro, \
             CC10–13 opacidad de capas, CC64 play/pausa.",
        ))
        .size(9.5)
        .color(TEXT_FAINT),
    );

    ui.separator();
    ui.label(theme::section(t("Grabación")));
    ui.label(
        RichText::new(crate::trf!("Carpeta: {}", app.recording_dir().display()))
            .size(10.0)
            .color(TEXT_DIM),
    );
    ui.horizontal(|ui| {
        let label = if app.recorder.is_recording() {
            t("Detener grabación")
        } else {
            t("Grabar salida")
        };
        if accent_button(ui, label).clicked() {
            app.toggle_recording();
        }
        if ui.button(t("Carpeta…")).clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            app.set_recording_dir(dir.display().to_string());
        }
        if ui.button(t("Abrir carpeta")).clicked() {
            let _ = std::process::Command::new(t("explorer"))
                .arg(app.recording_dir())
                .spawn();
        }
    });
    if app.recorder.is_recording() {
        ui.label(
            RichText::new(crate::trf!(
                "Grabando {:.0} fps · {} frames · {:.1} s",
                app.recorder.fps(),
                app.recorder.frames(),
                app.recorder.elapsed().as_secs_f32()
            ))
            .size(10.0)
            .color(YELLOW),
        );
    } else if let Some(path) = &app.last_recording {
        ui.label(
            RichText::new(crate::trf!("Última: {}", path.display()))
                .size(10.0)
                .color(TEXT_FAINT),
        );
    }

    ui.separator();
    ui.label(theme::section(t("Rutas y diagnóstico")));
    ui.label(
        RichText::new(crate::trf!(
            "Log: {}\nAutosave: {}\nffmpeg: {}",
            diagnostics::log_path().display(),
            diagnostics::autosave_path().display(),
            video_io::ffmpeg_path()
                .map_or_else(|| crate::trf!("no encontrado"), |p| p.display().to_string())
        ))
        .size(10.5)
        .color(TEXT_DIM),
    );
    ui.horizontal(|ui| {
        if ui.button(t("Abrir carpeta de datos")).clicked() {
            let _ = std::process::Command::new(t("explorer"))
                .arg(crate::app::data_dir())
                .spawn();
        }
        if ui.button(t("Guardar ahora")).clicked() {
            app.save(false);
        }
    });

    ui.separator();
    ui.label(theme::section(t("Estado del motor")));
    ui.label(
        RichText::new(crate::trf!(
            "{} medios cargados · {:.1} MB · {} capa(s) activa(s)",
            app.bank.decoded_count(),
            app.bank.decoded_bytes() as f64 / 1_048_576.0,
            app.runtime.active.iter().filter(|a| a.is_some()).count()
        ))
        .size(11.0)
        .color(TEXT_DIM),
    );
    if ui.button(t("Detener todos los vídeos y clips")).clicked() {
        app.stop_all();
    }
}
