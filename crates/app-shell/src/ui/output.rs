//! Editor de salidas: lienzos, cortes (slices) arrastrables y ventanas externas.

use super::{accent_button, ellipsize, fit_rect, small_drag, uv01};
use crate::app::{APP_NAME, DragMode, DragState, OsvjApp};
use crate::i18n::t;
use crate::theme::{CARD, ORANGE, PANEL, STROKE, TEXT_DIM, TEXT_FAINT, YELLOW};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use project_model::{OutputConfig, SliceConfig};

pub(super) fn tab(app: &mut OsvjApp, ui: &mut Ui) {
    if app.comp.outputs.is_empty() {
        app.comp
            .outputs
            .push(OutputConfig::full_frame(t("Salida 1"), 1280, 720));
        app.comp.selected_output = 0;
    }
    let count = app.comp.outputs.len();
    if app.comp.selected_output >= count {
        app.comp.selected_output = 0;
    }
    let oi = app.comp.selected_output;

    let names: Vec<String> = app.comp.outputs.iter().map(|o| o.name.clone()).collect();
    let mut remove_output = None;

    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Salida")).size(10.5).color(TEXT_FAINT));
        egui::ComboBox::from_id_salt(t("salida-editor"))
            .width(136.0)
            .selected_text(ellipsize(&names[oi], 18))
            .show_ui(ui, |ui| {
                for (index, name) in names.iter().enumerate() {
                    ui.selectable_value(&mut app.comp.selected_output, index, ellipsize(name, 22));
                }
            });
        if ui
            .button(t("Añadir"))
            .on_hover_text(t("Nueva salida"))
            .clicked()
        {
            let number = app.comp.outputs.len() + 1;
            app.comp.outputs.push(OutputConfig::full_frame(
                &crate::trf!("Salida {number}"),
                1280,
                720,
            ));
            app.comp.selected_output = app.comp.outputs.len() - 1;
            app.selected_slice = 0;
            app.needs_render = true;
            app.mark_status(crate::trf!("Salida {number} creada"));
        }
        if ui
            .add_enabled(count > 1, egui::Button::new(t("Quitar")))
            .on_hover_text(t("Eliminar la salida seleccionada"))
            .clicked()
        {
            remove_output = Some(oi);
        }

        ui.separator();
        ui.label(RichText::new(t("Nombre")).size(10.0).color(TEXT_FAINT));
        ui.add(egui::TextEdit::singleline(&mut app.comp.outputs[oi].name).desired_width(104.0));

        let mut width = app.comp.outputs[oi].width;
        let mut height = app.comp.outputs[oi].height;
        ui.label(RichText::new(t("Tamaño")).size(10.0).color(TEXT_FAINT));
        let width_changed = ui
            .add(egui::DragValue::new(&mut width).range(64..=7680).speed(1.0))
            .on_hover_text(t("Ancho del lienzo en píxeles"))
            .changed();
        ui.label(t("×"));
        let height_changed = ui
            .add(
                egui::DragValue::new(&mut height)
                    .range(64..=7680)
                    .speed(1.0),
            )
            .on_hover_text(t("Alto del lienzo en píxeles"))
            .changed();
        if width_changed {
            app.comp.outputs[oi].width = width;
            app.needs_render = true;
        }
        if height_changed {
            app.comp.outputs[oi].height = height;
            app.needs_render = true;
        }
    });

    if let Some(index) = remove_output {
        app.comp.outputs.remove(index);
        app.open_outputs.remove(&index);
        app.open_outputs = app
            .open_outputs
            .iter()
            .map(|open| if *open > index { *open - 1 } else { *open })
            .collect();
        if index < app.canvases.len() {
            app.canvases.remove(index);
        }
        if index < app.out_tex.len() {
            app.out_tex.remove(index);
        }
        app.comp.selected_output = app.comp.selected_output.min(app.comp.outputs.len() - 1);
        app.selected_slice = 0;
        app.needs_render = true;
        app.mark_status(t("Salida eliminada"));
    }

    ui.horizontal(|ui| {
        let mut test = app.comp.outputs[oi].test_pattern;
        if ui.checkbox(&mut test, t("Patrón de prueba")).changed() {
            app.comp.outputs[oi].test_pattern = test;
            app.needs_render = true;
        }

        ui.separator();
        let monitors = crate::monitors::count().max(1);
        let mut monitor = app.comp.outputs[oi].monitor;
        let label = match monitor {
            None => t("Ventana normal").to_owned(),
            Some(index) => crate::trf!("Pantalla {}", index + 1),
        };
        ui.label(RichText::new(t("Monitor")).size(10.0).color(TEXT_FAINT));
        let previous = monitor;
        egui::ComboBox::from_id_salt((t("monitor-salida"), oi))
            .width(148.0)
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
        if monitor != previous {
            app.comp.outputs[oi].monitor = monitor;
            // Reabrir en el monitor elegido.
            app.open_outputs.remove(&oi);
            app.open_outputs.insert(oi);
            app.needs_render = true;
            ui.ctx().request_repaint();
            app.mark_status(match monitor {
                Some(index) => crate::trf!("Salida en pantalla {} a pantalla completa", index + 1),
                None => t("Salida en ventana normal").to_owned(),
            });
        }

        let open = app.open_outputs.contains(&oi);
        if open {
            if ui.button(t("Cerrar ventana")).clicked() {
                app.open_outputs.remove(&oi);
            }
            if ui
                .button(t("Pantalla completa"))
                .on_hover_text(t("Proyecta esta salida a pantalla completa (Esc para salir)"))
                .clicked()
            {
                let id = egui::ViewportId::from_hash_of((t("osvj-salida"), oi));
                ui.ctx()
                    .send_viewport_cmd_to(id, egui::ViewportCommand::Fullscreen(true));
            }
        } else {
            if accent_button(ui, t("Abrir ventana")).clicked() {
                app.open_outputs.insert(oi);
                app.needs_render = true;
                ui.ctx().request_repaint();
                app.mark_status(
                    t("Ventana de salida abierta · F para pantalla completa · Esc para salir"),
                );
            }
            ui.label(
                RichText::new(t("La ventana de salida se puede poner a pantalla completa o mover a otro monitor."))
                    .size(10.0)
                    .color(TEXT_FAINT),
            );
        }

        if app.comp.outputs[oi].slices.iter().all(|s| !s.enabled) {
            ui.label(RichText::new(t("Todos los cortes están desactivados")).size(10.0).color(YELLOW));
        }
    });

    ui.add_space(3.0);
    let mut effect = app.comp.outputs[oi].effect.clone();
    ui.horizontal(|ui| {
        let mut active = effect.is_some();
        if ui
            .checkbox(&mut active, t("Efecto de salida"))
            .on_hover_text(t(
                "Se aplica a todo el lienzo después de componer los cortes",
            ))
            .changed()
        {
            effect = if active {
                let mut config =
                    project_model::EffectConfig::new(project_model::EffectKind::BrightnessContrast);
                config.enabled = true;
                Some(config)
            } else {
                None
            };
        }
        if let Some(fx) = effect.as_mut() {
            ui.checkbox(&mut fx.enabled, t("Activo"));
            egui::ComboBox::from_id_salt((t("efecto-salida"), oi))
                .width(142.0)
                .selected_text(t(fx.kind.label()))
                .show_ui(ui, |ui| {
                    for kind in project_model::EffectKind::all() {
                        ui.selectable_value(&mut fx.kind, kind, t(kind.label()));
                    }
                });
            ui.label(
                RichText::new(fx.kind.param1_label())
                    .size(10.0)
                    .color(TEXT_FAINT),
            );
            ui.add(
                egui::Slider::new(&mut fx.amount, 0.0..=1.0)
                    .show_value(true)
                    .max_decimals(2),
            );
            if let Some(label) = fx.kind.param2_label() {
                ui.label(RichText::new(label).size(10.0).color(TEXT_FAINT));
                ui.add(
                    egui::Slider::new(&mut fx.amount2, 0.0..=1.0)
                        .show_value(true)
                        .max_decimals(2),
                );
            }
        } else {
            ui.label(
                RichText::new(t(
                    "Aplica un efecto a todo el lienzo después de los cortes.",
                ))
                .size(10.0)
                .color(TEXT_FAINT),
            );
        }
    });
    if effect != app.comp.outputs[oi].effect {
        app.comp.outputs[oi].effect = effect;
        app.needs_render = true;
    }

    ui.add_space(3.0);
    ui.horizontal(|ui| {
        if ui
            .button(t("Añadir corte"))
            .on_hover_text(t("Añade un corte nuevo centrado"))
            .clicked()
        {
            let slices = &mut app.comp.outputs[oi];
            let number = slices.slices.len() + 1;
            let width = slices.width as f32;
            let height = slices.height as f32;
            slices.slices.push(SliceConfig {
                name: crate::trf!("Corte {number}"),
                enabled: true,
                src: [0.0, 0.0, 1.0, 1.0],
                dst: [width * 0.18, height * 0.18, width * 0.64, height * 0.64],
                opacity: 1.0,
                softness: 0.0,
                warp: [0.0; 8],
                shape: project_model::SliceShape::Rect,
                corner: 0.0,
            });
            app.selected_slice = slices.slices.len() - 1;
            app.needs_render = true;
        }
        if ui
            .button(t("Corte a pantalla completa"))
            .on_hover_text(t("Crea un corte que ocupa todo el lienzo"))
            .clicked()
        {
            let slices = &mut app.comp.outputs[oi];
            let number = slices.slices.len() + 1;
            let width = slices.width as f32;
            let height = slices.height as f32;
            slices.slices.push(SliceConfig {
                name: crate::trf!("Pantalla {number}"),
                enabled: true,
                src: [0.0, 0.0, 1.0, 1.0],
                dst: [0.0, 0.0, width, height],
                opacity: 1.0,
                softness: 0.0,
                warp: [0.0; 8],
                shape: project_model::SliceShape::Rect,
                corner: 0.0,
            });
            app.selected_slice = slices.slices.len() - 1;
            app.needs_render = true;
        }
        ui.label(
            RichText::new(crate::trf!(
                "{} corte(s) · {}×{} px",
                app.comp.outputs[oi].slices.len(),
                app.comp.outputs[oi].width,
                app.comp.outputs[oi].height
            ))
            .size(10.0)
            .color(TEXT_FAINT),
        );
    });

    ui.separator();
    let available = ui.available_size();
    ui.horizontal_top(|ui| {
        egui::ScrollArea::vertical()
            .id_salt((t("salida-controles"), oi))
            .auto_shrink([false, false])
            .max_height(available.y.max(120.0))
            .max_width(332.0)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(330.0);
                    slice_list(app, ui, oi);
                });
            });
        ui.separator();
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), available.y.max(120.0)),
            Layout::top_down(Align::Min),
            |ui| {
                preview(app, ui, oi);
            },
        );
    });
}

fn slice_list(app: &mut OsvjApp, ui: &mut Ui, oi: usize) {
    ui.label(RichText::new(t("CORTES")).size(10.5).color(TEXT_FAINT));

    let snapshot: Vec<(String, bool)> = app.comp.outputs[oi]
        .slices
        .iter()
        .map(|s| (s.name.clone(), s.enabled))
        .collect();
    let mut delete = None;
    for (index, (name, enabled)) in snapshot.iter().enumerate() {
        let selected = app.selected_slice == index;
        let frame = egui::Frame::NONE
            .fill(if selected { CARD } else { PANEL })
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(5, 2));
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut checked = *enabled;
                if ui
                    .checkbox(&mut checked, t(""))
                    .on_hover_text(t("Activar o silenciar este corte"))
                    .changed()
                {
                    app.comp.outputs[oi].slices[index].enabled = checked;
                    app.needs_render = true;
                }
                if ui
                    .selectable_label(
                        selected,
                        RichText::new(crate::trf!("{}. {}", index + 1, ellipsize(name, 17)))
                            .size(11.0),
                    )
                    .clicked()
                {
                    app.selected_slice = index;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if snapshot.len() > 1 && ui.small_button(t("×")).clicked() {
                        delete = Some(index);
                    }
                });
            });
        });
    }

    if let Some(index) = delete {
        app.comp.outputs[oi].slices.remove(index);
        app.selected_slice = app
            .selected_slice
            .min(app.comp.outputs[oi].slices.len().saturating_sub(1));
        app.needs_render = true;
    }

    let total = app.comp.outputs[oi].slices.len();
    if total == 0 {
        return;
    }
    if app.selected_slice >= total {
        app.selected_slice = total - 1;
    }
    let selected = app.selected_slice;
    let canvas = (
        app.comp.outputs[oi].width as f32,
        app.comp.outputs[oi].height as f32,
    );

    ui.add_space(2.0);
    ui.label(
        RichText::new(crate::trf!("CORTE {} DE {}", selected + 1, total))
            .size(10.5)
            .color(TEXT_FAINT),
    );

    let slice = &mut app.comp.outputs[oi].slices[selected];
    ui.horizontal(|ui| {
        ui.checkbox(&mut slice.enabled, t("Activo"));
        ui.add(egui::TextEdit::singleline(&mut slice.name).desired_width(180.0));
    });

    ui.label(RichText::new(t("Origen (0–1)")).size(9.5).color(TEXT_FAINT));
    ui.horizontal(|ui| {
        ui.label(t("X"));
        small_drag(
            ui,
            &mut slice.src[0],
            0.005,
            0.0..=1.0,
            t("Recorte horizontal de origen"),
        );
        ui.label(t("Y"));
        small_drag(
            ui,
            &mut slice.src[1],
            0.005,
            0.0..=1.0,
            t("Recorte vertical de origen"),
        );
        ui.label(t("An"));
        small_drag(
            ui,
            &mut slice.src[2],
            0.005,
            0.01..=1.0,
            t("Ancho del recorte"),
        );
        ui.label(t("Al"));
        small_drag(
            ui,
            &mut slice.src[3],
            0.005,
            0.01..=1.0,
            t("Alto del recorte"),
        );
    });

    ui.label(
        RichText::new(t("Destino (píxeles)"))
            .size(9.5)
            .color(TEXT_FAINT),
    );
    ui.horizontal(|ui| {
        ui.label(t("X"));
        small_drag(
            ui,
            &mut slice.dst[0],
            1.0,
            -8192.0..=8192.0,
            t("Posición X en el lienzo"),
        );
        ui.label(t("Y"));
        small_drag(
            ui,
            &mut slice.dst[1],
            1.0,
            -8192.0..=8192.0,
            t("Posición Y en el lienzo"),
        );
    });
    ui.horizontal(|ui| {
        ui.label(t("An"));
        small_drag(
            ui,
            &mut slice.dst[2],
            1.0,
            8.0..=8192.0,
            t("Ancho en el lienzo"),
        );
        ui.label(t("Al"));
        small_drag(
            ui,
            &mut slice.dst[3],
            1.0,
            8.0..=8192.0,
            t("Alto en el lienzo"),
        );
    });

    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Opacidad")).size(10.0).color(TEXT_FAINT));
        ui.add(
            egui::Slider::new(&mut slice.opacity, 0.0..=1.0)
                .show_value(true)
                .max_decimals(2),
        );
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Suavizado")).size(10.0).color(TEXT_FAINT));
        ui.add(
            egui::Slider::new(&mut slice.softness, 0.0..=0.5)
                .show_value(true)
                .max_decimals(2),
        );
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Forma")).size(10.0).color(TEXT_FAINT));
        egui::ComboBox::from_id_salt(t("forma-corte"))
            .width(110.0)
            .selected_text(match slice.shape {
                project_model::SliceShape::Rect => t("Rectángulo"),
                project_model::SliceShape::Ellipse => t("Elipse"),
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut slice.shape,
                    project_model::SliceShape::Rect,
                    t("Rectángulo"),
                );
                ui.selectable_value(
                    &mut slice.shape,
                    project_model::SliceShape::Ellipse,
                    t("Elipse"),
                );
            });
        if slice.shape == project_model::SliceShape::Rect {
            ui.label(RichText::new(t("Redondeo")).size(10.0).color(TEXT_FAINT));
            ui.add(
                egui::Slider::new(&mut slice.corner, 0.0..=0.5)
                    .show_value(true)
                    .max_decimals(2),
            )
            .on_hover_text(t("Redondea las esquinas del corte (0 = esquinas rectas)"));
        }
    });

    ui.label(
        RichText::new(t("Perspectiva (esquinas)"))
            .size(9.5)
            .color(TEXT_FAINT),
    );
    egui::Grid::new(t("warp-esquinas"))
        .num_columns(3)
        .spacing([6.0, 3.0])
        .show(ui, |ui| {
            for (corner, label) in [
                t("Sup. izq."),
                t("Sup. der."),
                t("Inf. der."),
                t("Inf. izq."),
            ]
            .into_iter()
            .enumerate()
            {
                ui.label(RichText::new(label).size(9.0).color(TEXT_FAINT));
                small_drag(
                    ui,
                    &mut slice.warp[corner * 2],
                    0.002,
                    -0.5..=0.5,
                    t("Desplazamiento X de la esquina"),
                );
                small_drag(
                    ui,
                    &mut slice.warp[corner * 2 + 1],
                    0.002,
                    -0.5..=0.5,
                    t("Desplazamiento Y de la esquina"),
                );
                ui.end_row();
            }
        });
    if ui.small_button(t("Reiniciar esquinas")).clicked() {
        slice.warp = [0.0; 8];
    }

    ui.horizontal(|ui| {
        if ui.small_button(t("Llenar lienzo")).clicked() {
            slice.src = [0.0, 0.0, 1.0, 1.0];
            slice.dst = [0.0, 0.0, canvas.0, canvas.1];
        }
        if ui.small_button(t("Centrar")).clicked() {
            slice.dst[0] = (canvas.0 - slice.dst[2]) * 0.5;
            slice.dst[1] = (canvas.1 - slice.dst[3]) * 0.5;
        }
        if ui.small_button(t("Cuadrar 16:9")).clicked() {
            let target = (canvas.0 / 16.0 * 9.0).min(canvas.1);
            let width = target * 16.0 / 9.0;
            slice.dst[2] = width;
            slice.dst[3] = target;
            slice.dst[0] = (canvas.0 - width) * 0.5;
            slice.dst[1] = (canvas.1 - target) * 0.5;
        }
    });
    ui.label(
        RichText::new(t(
            "Consejo: añade un corte por proyector o pantalla y colócalos en el lienzo.",
        ))
        .size(9.5)
        .color(TEXT_FAINT),
    );
}

fn preview(app: &mut OsvjApp, ui: &mut Ui, oi: usize) {
    let canvas_w = app.comp.outputs[oi].width.max(1) as f32;
    let canvas_h = app.comp.outputs[oi].height.max(1) as f32;
    let aspect = canvas_w / canvas_h;

    let available = ui.available_size();
    let (rect, response) = ui.allocate_exact_size(
        vec2(available.x.max(120.0), available.y.max(120.0)),
        Sense::click_and_drag(),
    );
    let target = fit_rect(rect.shrink(6.0), aspect);
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(9, 9, 11));

    if target.width() > 2.0 {
        painter.rect_filled(target, 0.0, Color32::BLACK);
        if let Some(texture) = app.out_tex.get(oi).and_then(|t| t.as_ref()) {
            painter.image(texture.id(), target, uv01(), Color32::WHITE);
        }
        for step in 1..10 {
            let x = target.left() + target.width() * step as f32 / 10.0;
            let y = target.top() + target.height() * step as f32 / 10.0;
            let line = Color32::from_white_alpha(if step == 5 { 26 } else { 12 });
            painter.line_segment(
                [pos2(x, target.top()), pos2(x, target.bottom())],
                Stroke::new(1.0, line),
            );
            painter.line_segment(
                [pos2(target.left(), y), pos2(target.right(), y)],
                Stroke::new(1.0, line),
            );
        }
        painter.rect_stroke(
            target,
            CornerRadius::ZERO,
            Stroke::new(1.0, STROKE),
            StrokeKind::Inside,
        );
    }

    let scale_x = target.width() / canvas_w;
    let scale_y = target.height() / canvas_h;
    let to_screen = |dst: [f32; 4]| {
        Rect::from_min_size(
            pos2(
                target.left() + dst[0] * scale_x,
                target.top() + dst[1] * scale_y,
            ),
            vec2(dst[2] * scale_x, dst[3] * scale_y),
        )
    };

    let slices: Vec<(usize, String, bool, [f32; 4])> = app.comp.outputs[oi]
        .slices
        .iter()
        .enumerate()
        .map(|(index, s)| (index, s.name.clone(), s.enabled, s.dst))
        .collect();

    for (index, name, enabled, dst) in &slices {
        if !enabled {
            continue;
        }
        let screen = to_screen(*dst);
        let selected = app.selected_slice == *index;
        let color = if selected {
            ORANGE
        } else {
            Color32::from_white_alpha(130)
        };
        painter.rect_stroke(
            screen,
            CornerRadius::same(2),
            Stroke::new(if selected { 2.0 } else { 1.0 }, color),
            StrokeKind::Inside,
        );
        if selected {
            painter.rect_filled(
                Rect::from_center_size(screen.right_bottom(), vec2(9.0, 9.0)),
                CornerRadius::same(2),
                ORANGE,
            );
        }
        let label_rect = Rect::from_min_size(screen.left_top() + vec2(3.0, 3.0), vec2(118.0, 14.0));
        painter.rect_filled(
            label_rect,
            CornerRadius::same(2),
            Color32::from_black_alpha(150),
        );
        painter.text(
            label_rect.left_center() + vec2(4.0, 0.0),
            Align2::LEFT_CENTER,
            crate::trf!("{}. {}", index + 1, ellipsize(name, 15)),
            FontId::proportional(9.5),
            color,
        );
    }

    if !slices.iter().any(|(_, _, enabled, _)| *enabled) {
        painter.text(
            target.center(),
            Align2::CENTER_CENTER,
            t("Activa o añade un corte"),
            FontId::proportional(13.0),
            TEXT_FAINT,
        );
    }

    // Interacción: seleccionar, mover y redimensionar cortes.
    let pointer = response.hover_pos();
    let mut pick: Option<(usize, DragMode)> = None;
    if let Some(position) = pointer {
        for (index, _, enabled, dst) in slices.iter().rev() {
            if !enabled {
                continue;
            }
            let screen = to_screen(*dst);
            if screen.contains(position) {
                let corner =
                    Rect::from_min_size(screen.right_bottom() - vec2(13.0, 13.0), vec2(13.0, 13.0));
                let mode = if corner.contains(position) {
                    DragMode::Resize
                } else {
                    DragMode::Move
                };
                pick = Some((*index, mode));
                break;
            }
        }
    }

    if let Some((_, mode)) = pick {
        ui.ctx().set_cursor_icon(match mode {
            DragMode::Move => CursorIcon::Grab,
            DragMode::Resize => CursorIcon::ResizeNwSe,
        });
    }
    if response.drag_started()
        && let Some((index, mode)) = pick
    {
        app.drag = Some(DragState {
            output: oi,
            slice: index,
            mode,
        });
        app.selected_slice = index;
    }
    if response.dragged()
        && let Some(state) = app.drag
        && state.output == oi
    {
        let delta = ui.ctx().input(|i| i.pointer.delta());
        let dx = delta.x / scale_x.max(0.0001);
        let dy = delta.y / scale_y.max(0.0001);
        if let Some(slice) = app.comp.outputs[oi].slices.get_mut(state.slice) {
            match state.mode {
                DragMode::Move => {
                    slice.dst[0] += dx;
                    slice.dst[1] += dy;
                }
                DragMode::Resize => {
                    slice.dst[2] = (slice.dst[2] + dx).max(8.0);
                    slice.dst[3] = (slice.dst[3] + dy).max(8.0);
                }
            }
            app.needs_render = true;
        }
        ui.ctx().set_cursor_icon(match state.mode {
            DragMode::Move => CursorIcon::Grabbing,
            DragMode::Resize => CursorIcon::ResizeNwSe,
        });
    }
    if response.drag_stopped() {
        app.drag = None;
    }
    if response.clicked()
        && let Some((index, _)) = pick
    {
        app.selected_slice = index;
    }

    painter.text(
        rect.left_bottom() + vec2(8.0, -6.0),
        Align2::LEFT_BOTTOM,
        t("Arrastra un corte para moverlo · esquina inferior derecha para redimensionar"),
        FontId::proportional(10.0),
        TEXT_FAINT,
    );
    painter.text(
        rect.right_bottom() + vec2(-8.0, -6.0),
        Align2::RIGHT_BOTTOM,
        crate::trf!("{}×{} px", canvas_w as u32, canvas_h as u32),
        FontId::monospace(10.0),
        TEXT_DIM,
    );
    let _ = Vec2::ZERO;
}

/// Ventanas de salida independientes (una por salida abierta).
pub(super) fn viewports(app: &mut OsvjApp, ctx: &egui::Context) {
    if app.open_outputs.is_empty() {
        return;
    }
    let mut indices: Vec<usize> = app.open_outputs.iter().copied().collect();
    indices.sort_unstable();

    for index in indices {
        if index >= app.comp.outputs.len() {
            app.open_outputs.remove(&index);
            continue;
        }
        let output = app.comp.outputs[index].clone();
        let texture = app
            .out_tex
            .get(index)
            .and_then(|t| t.as_ref())
            .map(egui::TextureHandle::id);
        let aspect = output.width.max(1) as f32 / output.height.max(1) as f32;
        let viewport_id = egui::ViewportId::from_hash_of((t("osvj-salida"), index));
        let builder = egui::ViewportBuilder::default()
            .with_title(crate::trf!("{} — {}", output.name, APP_NAME))
            .with_inner_size([
                (output.width as f32 * 0.55).clamp(320.0, 1600.0),
                (output.height as f32 * 0.55).clamp(180.0, 1000.0),
            ])
            .with_min_inner_size([320.0, 180.0]);
        // Si el proyecto fija un monitor, la salida se abre a pantalla completa
        // en ese monitor (sin bordes ni barra de título).
        let builder = if let Some(monitor) = output.monitor {
            builder.with_monitor(monitor).with_fullscreen(true)
        } else {
            builder
        };
        let mut close = false;

        ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                close = true;
                return;
            }
            if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            if ui.ctx().input(|i| i.key_pressed(egui::Key::F)) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            }

            let rect = ui.ctx().viewport_rect();
            let painter = ui.painter().with_clip_rect(rect);
            painter.rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
            if let Some(texture) = texture {
                let target = fit_rect(rect, aspect);
                painter.image(texture, target, uv01(), Color32::WHITE);
            } else {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    t("Preparando salida…"),
                    FontId::proportional(14.0),
                    TEXT_FAINT,
                );
            }
        });

        if close {
            app.open_outputs.remove(&index);
        }
    }
}
