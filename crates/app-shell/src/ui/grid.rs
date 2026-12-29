//! Rejilla de clips: filas por capa, columnas musicales y disparo directo.

use super::metrics::{CellMode, cell_mode, cell_text_chars, grid_metrics};
use super::{ellipsize, fit_rect, uv01};
use crate::app::{DndPayload, OsvjApp, PreviewTarget};
use crate::i18n::t;
use crate::theme::{CARD, ORANGE, PANEL, STROKE, TEXT, TEXT_DIM, TEXT_FAINT, YELLOW, card_frame};
use eframe::egui::{
    Align2, Area, Color32, CornerRadius, DragAndDrop, FontId, Frame, Id, Margin, Order, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use project_model::{COLUMNS, MediaSource};
use std::path::PathBuf;

/// Alto de la franja de nombre según el nivel de detalle de la celda.
fn strip_height(mode: CellMode) -> f32 {
    match mode {
        CellMode::Full | CellMode::Compact => 14.0,
        CellMode::Minimal => 11.0,
        CellMode::ThumbOnly => 0.0,
    }
}

pub(super) fn draw(app: &mut OsvjApp, ui: &mut Ui) {
    let layers = app.comp.layers.len();
    let spacing = 4.0;
    ui.spacing_mut().item_spacing = vec2(spacing, spacing);

    let metrics = grid_metrics(ui.available_size(), COLUMNS);
    let label_w = metrics.label_w;
    let cell_w = metrics.cell_w;
    let cell_h = metrics.cell_h;
    let mode = cell_mode(metrics.cell_w);

    let clips: Vec<Vec<Option<(String, MediaSource)>>> = app
        .comp
        .layers
        .iter()
        .map(|layer| {
            layer
                .clips
                .iter()
                .map(|clip| clip.as_ref().map(|c| (c.name.clone(), c.source.clone())))
                .collect()
        })
        .collect();
    let visible: Vec<bool> = app.comp.layers.iter().map(|l| l.visible).collect();
    let active = app.runtime.active.clone();
    let pending: Vec<(usize, usize)> = app
        .runtime
        .pending
        .iter()
        .map(|p| (p.layer, p.column))
        .collect();
    // Vídeos en conversión a DXV (no la cola de disparo de `runtime.pending`).
    let pending_dxv: Vec<PathBuf> = app.pending_dxv.iter().cloned().collect();
    let selected = app.selected_cell;
    let selected_layer = app.selected_layer;
    let max_chars = cell_text_chars(metrics.cell_w);

    // Cabecera con los números de columna (se pueden pulsar).
    ui.horizontal(|ui| {
        let (header_rect, _) = ui.allocate_exact_size(vec2(label_w, 18.0), Sense::hover());
        if metrics.show_header {
            ui.painter().text(
                header_rect.left_center() + vec2(4.0, 0.0),
                Align2::LEFT_CENTER,
                t("COLUMNAS"),
                FontId::proportional(9.0),
                TEXT_FAINT,
            );
        }
        for column in 0..COLUMNS {
            let (rect, response) = ui.allocate_exact_size(vec2(cell_w, 18.0), Sense::click());
            let hot = active.contains(&Some(column));
            let queued = pending.iter().any(|(_, c)| *c == column);
            let painter = ui.painter();
            painter.rect_filled(
                rect,
                CornerRadius::same(3),
                if response.hovered() { CARD } else { PANEL },
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                crate::trf!("{}", column + 1),
                FontId::proportional(10.5),
                if hot { ORANGE } else { TEXT_DIM },
            );
            if queued {
                painter.circle_filled(rect.right_center() + vec2(-5.0, 0.0), 2.0, YELLOW);
            }
            if response.clicked() {
                app.trigger_column(column);
            }
            response.on_hover_text(crate::trf!(
                "Disparar la columna {} completa (tecla {})",
                column + 1,
                column + 1
            ));
        }
    });

    // Filas: la capa superior del dibujo se muestra arriba, como en un mezclador.
    // La cabecera de columnas queda fija fuera del scroll.
    ScrollArea::vertical()
        .id_salt(t("rejilla-clips"))
        .max_height((ui.available_height() - 24.0).max(80.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(spacing, spacing);
            for display_row in 0..layers {
                let layer_index = layers - 1 - display_row;
                ui.horizontal(|ui| {
                    let (label_rect, label_resp) =
                        ui.allocate_exact_size(vec2(label_w, cell_h), Sense::click());
                    let selected_layer_now = selected_layer == layer_index;
                    let painter = ui.painter();
                    painter.rect_filled(
                        label_rect,
                        CornerRadius::same(4),
                        if selected_layer_now { CARD } else { PANEL },
                    );
                    painter.rect_stroke(
                        label_rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0, if selected_layer_now { ORANGE } else { STROKE }),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        label_rect.left_top() + vec2(6.0, 4.0),
                        Align2::LEFT_TOP,
                        crate::trf!("C{}", layer_index + 1),
                        FontId::proportional(13.0),
                        if visible[layer_index] {
                            TEXT
                        } else {
                            TEXT_FAINT
                        },
                    );
                    painter.text(
                        label_rect.left_bottom() + vec2(6.0, -4.0),
                        Align2::LEFT_BOTTOM,
                        ellipsize(&app.comp.layers[layer_index].name, 12),
                        FontId::proportional(9.0),
                        if visible[layer_index] {
                            TEXT_DIM
                        } else {
                            TEXT_FAINT
                        },
                    );
                    if !visible[layer_index] {
                        painter.text(
                            label_rect.right_top() + vec2(-4.0, 4.0),
                            Align2::RIGHT_TOP,
                            t("oculta"),
                            FontId::proportional(8.0),
                            TEXT_FAINT,
                        );
                    }
                    if label_resp.clicked() {
                        app.selected_layer = layer_index;
                    }
                    label_resp.on_hover_text(t("Seleccionar capa para transformar y aplicar efectos"));

                    for (column, slot) in clips[layer_index].iter().enumerate() {
                        let (rect, mut response) =
                            ui.allocate_exact_size(vec2(cell_w, cell_h), Sense::click_and_drag());
                        // Registra solo la celda visible para el arrastre externo: el
                        // siguiente fotograma consulta estos rects antes de dibujar.
                        if rect.intersects(ui.clip_rect()) {
                            app.cell_rects.push(((layer_index, column), rect));
                        }
                        let clip = slot.as_ref();
                        let is_active = active.get(layer_index).copied().flatten() == Some(column);
                        let is_selected = selected == Some((layer_index, column));
                        let is_pending = pending
                            .iter()
                            .any(|(l, c)| *l == layer_index && *c == column);
                        let is_converting = clip.is_some_and(|(_, source)| {
                            source.path().is_some_and(|path| {
                                pending_dxv.iter().any(|pending| pending == path)
                            })
                        });
                        let drop_hot = DragAndDrop::has_payload_of_type::<DndPayload>(ui.ctx())
                            && response.contains_pointer();

                        let painter = ui.painter();
                        // La superficie de la tarjeta aporta relleno y radio; el borde
                        // de estado se sigue pintando debajo según la interacción.
                        let surface = card_frame(is_selected);
                        painter.rect_filled(
                            rect,
                            surface.corner_radius,
                            if clip.is_some() {
                                surface.fill
                            } else {
                                Color32::from_rgb(22, 22, 25)
                            },
                        );

                        if let Some((name, source)) = clip {
                            if let Some(id) = app.thumb_id(ui.ctx(), source) {
                                let target = fit_rect(rect.shrink(1.0), 16.0 / 9.0);
                                painter.image(
                                    id,
                                    target,
                                    uv01(),
                                    Color32::from_white_alpha(if is_active { 255 } else { 200 }),
                                );
                            }
                            if strip_height(mode) > 0.0 {
                                let strip = Rect::from_min_max(
                                    pos2(rect.left() + 1.0, rect.bottom() - strip_height(mode)),
                                    pos2(rect.right() - 1.0, rect.bottom() - 1.0),
                                );
                                painter.rect_filled(
                                    strip,
                                    CornerRadius::same(3),
                                    Color32::from_rgba_unmultiplied(0, 0, 0, 190),
                                );
                                painter.text(
                                    strip.left_center() + vec2(4.0, 0.0),
                                    Align2::LEFT_CENTER,
                                    ellipsize(name, max_chars),
                                    FontId::proportional(9.0),
                                    if is_active { Color32::WHITE } else { TEXT },
                                );
                            }
                        } else {
                            painter.text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                t("+"),
                                FontId::proportional(if mode == CellMode::ThumbOnly {
                                    12.0
                                } else {
                                    17.0
                                }),
                                Color32::from_rgb(62, 62, 70),
                            );
                        }

                        let (border, width) = if is_active || drop_hot {
                            (ORANGE, 2.0)
                        } else if is_selected {
                            (Color32::WHITE, 1.5)
                        } else if response.hovered() {
                            (ORANGE, 1.0)
                        } else {
                            (STROKE, 1.0)
                        };
                        painter.rect_stroke(
                            rect,
                            surface.corner_radius,
                            Stroke::new(width, border),
                            StrokeKind::Inside,
                        );

                        if metrics.cell_w >= 52.0 && is_active {
                            painter.text(
                                rect.right_top() + vec2(-4.0, 3.0),
                                Align2::RIGHT_TOP,
                                t(">"),
                                FontId::monospace(9.0),
                                ORANGE,
                            );
                        }
                        if metrics.cell_w >= 52.0 && is_pending {
                            painter.circle_filled(rect.left_top() + vec2(6.0, 6.0), 3.0, YELLOW);
                        }
                        if is_converting {
                            painter.text(
                                rect.center() + vec2(0.0, -6.0),
                                Align2::CENTER_CENTER,
                                t("convirtiendo…"),
                                FontId::proportional(9.0),
                                YELLOW,
                            );
                        }

                        if clip.is_some() && response.drag_started() {
                            response.dnd_set_drag_payload(DndPayload::GridClip {
                                layer: layer_index,
                                column,
                            });
                        }
                        let mut dropped = false;
                        if let Some(payload) = response.dnd_release_payload::<DndPayload>() {
                            app.apply_drop_to_cell((*payload).clone(), (layer_index, column));
                            dropped = true;
                        }

                        if response.clicked() && !dropped {
                            app.selected_cell = Some((layer_index, column));
                            app.preview_target = PreviewTarget::Cell;
                            app.selected_layer = layer_index;
                            // Como en Resolume: el thumbnail lanza el clip; la franja del
                            // nombre solo lo selecciona para previsualizarlo/editar.
                            let on_name = response
                                .interact_pointer_pos()
                                .is_some_and(|pos| pos.y >= rect.bottom() - strip_height(mode));
                            if clip.is_some() && !on_name {
                                app.trigger_cell(layer_index, column);
                            } else if clip.is_some() {
                                app.mark_status(crate::trf!(
                                    "Seleccionado para preview: {} (pulsa el thumbnail para lanzar)",
                                    clip.map_or(t(""), |(name, _)| name.as_str())
                                ));
                            }
                        }
                        // Sin franja, el nombre del clip queda en el tooltip.
                        if mode == CellMode::ThumbOnly
                            && let Some((name, _)) = clip
                        {
                            response = response.on_hover_text(name.as_str());
                        }
                        response.context_menu(|ui| {
                            if clip.is_some() && ui.button(t("Disparar clip")).clicked() {
                                app.trigger_cell(layer_index, column);
                                ui.close();
                            }
                            if ui.button(t("Asignar medio seleccionado")).clicked() {
                                app.assign_selected_media();
                                ui.close();
                            }
                            if clip.is_some() && ui.button(t("Quitar clip")).clicked() {
                                app.clear_cell(layer_index, column);
                                ui.close();
                            }
                            ui.separator();
                            if ui.button(t("Detener esta capa")).clicked() {
                                app.stop_layer(layer_index);
                                ui.close();
                            }
                        });
                    }
                });
            }
        });

    // Nombre del elemento arrastrado junto al puntero mientras dura el arrastre.
    if let Some(payload) = DragAndDrop::payload::<DndPayload>(ui.ctx())
        && let Some(pointer) = ui.ctx().pointer_hover_pos()
    {
        let name = payload.display_name(&app.comp);
        Area::new(Id::unique(t("arrastre-etiqueta")))
            .order(Order::Foreground)
            .fixed_pos(pointer + vec2(12.0, 12.0))
            .show(ui.ctx(), |ui| {
                Frame::NONE
                    .fill(PANEL)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(6, 3))
                    .stroke(Stroke::new(1.0, STROKE))
                    .show(ui, |ui| {
                        ui.label(RichText::new(ellipsize(&name, 40)).size(10.0).color(TEXT));
                    });
            });
    }

    ui.add_space(2.0);
    ui.label(
        RichText::new(
            t("Clic en el thumbnail: disparar · clic en el nombre: preview · clic derecho: opciones · teclas 1–8: columna · Esc: parar todo · arrastra a otra celda para intercambiar"),
        )
        .size(9.5)
        .color(TEXT_FAINT),
    );
}

#[cfg(test)]
mod tests {
    use super::super::metrics::CellMode;
    use super::*;

    #[test]
    fn strip_height_matches_the_cell_mode() {
        assert_eq!(strip_height(CellMode::Full), 14.0);
        assert_eq!(strip_height(CellMode::Compact), 14.0);
        assert_eq!(strip_height(CellMode::Minimal), 11.0);
        assert_eq!(strip_height(CellMode::ThumbOnly), 0.0);
    }
}
