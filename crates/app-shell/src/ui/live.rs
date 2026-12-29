//! Pestaña de preview y ventana de salida en vivo.
//!
//! La pestaña muestra a la izquierda el clip seleccionado (click en el nombre
//! de una celda) y a la derecha la composición que está en vivo. Desde aquí se
//! abre una ventana independiente a pantalla completa en cualquier monitor.

use super::{fit_rect, uv01};
use crate::app::OsvjApp;
use crate::i18n::t;
use crate::theme::{CARD, ORANGE, PANEL, STROKE, TEXT_DIM, TEXT_FAINT};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    vec2,
};

pub(super) fn tab(app: &mut OsvjApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        let monitors = crate::monitors::count().max(1);
        ui.label(
            RichText::new(t("Monitor en vivo"))
                .size(10.0)
                .color(TEXT_FAINT),
        );
        let mut monitor = app.live_monitor;
        let label = match monitor {
            None => t("Ventana normal").to_owned(),
            Some(index) => crate::trf!("Pantalla {}", index + 1),
        };
        egui::ComboBox::from_id_salt(t("monitor-vivo"))
            .width(160.0)
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut monitor, None, t("Ventana normal"));
                for index in 0..monitors {
                    ui.selectable_value(
                        &mut monitor,
                        Some(index),
                        crate::trf!("Pantalla {} (completa)", index + 1),
                    );
                }
            });
        if monitor != app.live_monitor {
            app.live_monitor = monitor;
            // Reabrir para aplicar el monitor elegido.
            app.live_open = false;
            ui.ctx().request_repaint();
        }

        let open = app.live_open;
        let button = egui::Button::new(if open {
            t("Cerrar ventana en vivo")
        } else {
            t("Abrir ventana en vivo")
        })
        .fill(if open { CARD } else { ORANGE });
        if ui.add(button).clicked() {
            app.live_open = !app.live_open;
            ui.ctx().request_repaint();
        }
        ui.label(
            RichText::new(t("F: pantalla completa · Esc: salir"))
                .size(10.0)
                .color(TEXT_FAINT),
        );
    });

    ui.add_space(4.0);
    let available = ui.available_size();
    let half = ((available.x - 8.0).max(120.0) * 0.5).max(120.0);
    ui.horizontal(|ui| {
        let height = ui.available_height().max(160.0);
        let (preview_rect, _) = ui.allocate_exact_size(vec2(half, height), Sense::hover());
        let (live_rect, _) = ui.allocate_exact_size(vec2(half, height), Sense::hover());
        draw_pair(app, ui, preview_rect, live_rect);
    });
}

/// Dibuja el preview del clip seleccionado y la composición en vivo.
pub(super) fn draw_pair(app: &mut OsvjApp, ui: &mut Ui, preview_rect: Rect, live_rect: Rect) {
    // Preview del origen apuntado por la última selección (celda o navegador):
    // textura viva si hay fotograma, miniatura en caso contrario.
    let source = app.preview_source();
    let name = source.as_ref().map(|source| source.display_name());
    let preview_tex = match &source {
        Some(source) => app
            .preview_id(ui.ctx())
            .or_else(|| app.thumb_id(ui.ctx(), source)),
        None => None,
    };
    let label = app.preview_label();
    draw_monitor(
        ui,
        preview_rect,
        t("PREVIEW"),
        preview_tex,
        16.0 / 9.0,
        name,
        source.is_none(),
    );
    if let Some(label) = label {
        ui.painter().with_clip_rect(preview_rect).text(
            preview_rect.right_bottom() + vec2(-8.0, -5.0),
            Align2::RIGHT_BOTTOM,
            label,
            FontId::monospace(10.0),
            TEXT_FAINT,
        );
    }

    // Composición en vivo.
    let live_tex = app.frame_id();
    let aspect = if app.frame.width == 0 {
        16.0 / 9.0
    } else {
        app.frame.width as f32 / app.frame.height as f32
    };
    draw_monitor(
        ui,
        live_rect,
        t("EN VIVO"),
        live_tex,
        aspect,
        None,
        !app.any_active() && !app.blackout,
    );
}

fn draw_monitor(
    ui: &mut Ui,
    rect: Rect,
    title: &str,
    texture: Option<egui::TextureId>,
    aspect: f32,
    name: Option<String>,
    empty: bool,
) {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::same(6), PANEL);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, STROKE),
        StrokeKind::Inside,
    );
    let image_rect = rect.shrink2(vec2(4.0, 22.0));
    let target = fit_rect(image_rect, aspect);
    painter.rect_filled(target, 0.0, Color32::BLACK);
    if let Some(texture) = texture {
        painter.image(texture, target, uv01(), Color32::WHITE);
    } else {
        painter.text(
            target.center(),
            Align2::CENTER_CENTER,
            if empty {
                t("SIN SEÑAL")
            } else {
                t("CARGANDO…")
            },
            FontId::proportional(16.0),
            Color32::from_rgb(70, 70, 78),
        );
    }
    painter.text(
        rect.left_top() + vec2(8.0, 5.0),
        Align2::LEFT_TOP,
        title,
        FontId::monospace(10.5),
        ORANGE,
    );
    if let Some(name) = name {
        painter.text(
            rect.right_top() + vec2(-8.0, 5.0),
            Align2::RIGHT_TOP,
            super::ellipsize(&name, 28),
            FontId::proportional(10.0),
            TEXT_DIM,
        );
    }
}

/// Ventana independiente que muestra la composición en vivo.
pub(super) fn viewports(app: &mut OsvjApp, ctx: &egui::Context) {
    if !app.live_open {
        return;
    }
    let texture = app.frame_id();
    let aspect = if app.frame.width == 0 {
        16.0 / 9.0
    } else {
        app.frame.width as f32 / app.frame.height as f32
    };
    let viewport_id = egui::ViewportId::from_hash_of(t("osvj-vivo"));
    let builder = egui::ViewportBuilder::default()
        .with_title(t("Vista en vivo — OSVJ"))
        .with_inner_size([960.0, 540.0])
        .with_min_inner_size([320.0, 180.0]);
    let builder = if let Some(monitor) = app.live_monitor {
        builder.with_monitor(monitor).with_fullscreen(true)
    } else {
        builder
    };
    let mut close = false;
    let mut want_fullscreen = None;

    ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
        if ui.ctx().input(|i| i.viewport().close_requested()) {
            close = true;
            return;
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::F)) {
            want_fullscreen = Some(true);
        }

        let rect = ui.ctx().viewport_rect();
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
        match texture {
            Some(texture) => {
                let target = fit_rect(rect, aspect);
                painter.image(texture, target, uv01(), Color32::WHITE);
            }
            None => {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    t("SIN SEÑAL"),
                    FontId::proportional(20.0),
                    Color32::from_rgb(80, 80, 88),
                );
            }
        }
    });

    if let Some(fullscreen) = want_fullscreen {
        ctx.send_viewport_cmd_to(viewport_id, egui::ViewportCommand::Fullscreen(fullscreen));
    }
    if close {
        app.live_open = false;
    }
}
