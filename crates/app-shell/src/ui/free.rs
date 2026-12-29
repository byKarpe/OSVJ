//! Espacio Libre: cinco bloques flotantes que el usuario mueve y redimensiona.
//!
//! Cada bloque es una ventana independiente. La posición y el tamaño viven en
//! `WorkspacePrefs::free`; el pie no es un bloque, sino un chip discreto con
//! CPU, RAM y FPS anclado a la esquina inferior derecha.

use super::{
    BG, GREEN, PANEL, STROKE, TEXT_FAINT, YELLOW, browser, grid, layers_strip, monitors,
    resource_color, resources_content,
};
use crate::app::OsvjApp;
use crate::i18n::t;
use crate::workspace::Block;
use eframe::egui::{self, Align2, CornerRadius, Frame, Id, Margin, RichText, Stroke, Ui, vec2};

pub(super) fn draw(app: &mut OsvjApp, ui: &mut Ui) {
    let screen = ui.available_rect_before_wrap();

    if app.free_area != screen {
        // Solo al entrar en Libre o al cambiar el área útil: evita recorrer y
        // reescribir los bloques en cada fotograma.
        app.ui_prefs.free.clamp_to(screen);
        app.free_area = screen;
    } else {
        app.ui_prefs.free.open_missing();
    }

    // Mosaico/Restablecer: forzar el rectángulo guardado solo este fotograma.
    // La bandera se consume aquí para que el siguiente sea normal.
    let force_layout = app.free_force_layout;
    app.free_force_layout = false;

    ui.painter().rect_filled(screen, 0.0, BG);

    // Mientras se arrastra o redimensiona no se toca el estado guardado: así el
    // rectángulo final, ya con el puntero suelto, es el que se persiste.
    let dragging = ui.ctx().input(|i| i.pointer.primary_down());
    let mut persist = false;
    for block in Block::ALL {
        if !app.ui_prefs.free.is_open(block) {
            continue;
        }
        let Some(stored) = app.ui_prefs.free.rect(block) else {
            continue;
        };
        let mut open = true;
        let mut window = egui::Window::new(t(block.label()))
            .id(Id::unique((t("libre"), block)))
            .default_pos(stored.min)
            .default_size(stored.size())
            .min_size(vec2(240.0, 80.0))
            .resizable(true)
            .collapsible(true)
            .constrain_to(screen)
            .open(&mut open);
        if force_layout {
            // `default_pos`/`default_size` solo valen al crear el estado de
            // egui; `fixed_rect` sí recoloca y redimensiona este fotograma.
            window = window.fixed_rect(stored);
        }
        let response = window.show(ui.ctx(), |ui| content(app, ui, block));

        if !open {
            app.set_panel_open(block, false);
            continue;
        }
        if let Some(response) = response {
            let rect = response.response.rect;
            // Una ventana plegada mide solo la barra de título: no debe
            // sobrescribir el tamaño recordado. En el fotograma forzado
            // tampoco: manda el rectángulo recién colocado por el mosaico.
            if !force_layout
                && !dragging
                && rect.height() >= 80.0
                && app.ui_prefs.free.rect(block) != Some(rect)
            {
                app.ui_prefs.free.save_rect(block, rect);
                persist = true;
            }
        }
    }

    // Se guarda como máximo una vez por fotograma, ya sin arrastre en curso.
    if persist {
        app.save_settings();
    }

    footer_chip(app, ui);
}

fn content(app: &mut OsvjApp, ui: &mut Ui, block: Block) {
    match block {
        Block::Browser => browser::content(app, ui),
        Block::Monitors => monitors(app, ui),
        Block::Grid => grid::draw(app, ui),
        Block::Layers => layers_strip(app, ui),
        Block::Resources => resources_content(app, ui),
    }
}

/// Chip flotante con CPU, RAM y FPS: el pie de Libre, sin ocupar un bloque.
fn footer_chip(app: &OsvjApp, ui: &mut Ui) {
    let usage = app.resources.usage();
    let fps = app.fps;
    let ram = usage.ram_fraction();
    let status = app.status.clone();
    egui::Area::new(Id::unique(t("pie-libre")))
        .anchor(Align2::RIGHT_BOTTOM, vec2(-12.0, -12.0))
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            Frame::NONE
                .fill(PANEL)
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(8, 4))
                .stroke(Stroke::new(1.0, STROKE))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&status).size(9.5).color(TEXT_FAINT));
                        ui.separator();
                        ui.label(
                            RichText::new(crate::trf!("CPU {:.0}%", usage.cpu * 100.0))
                                .size(9.5)
                                .monospace()
                                .color(resource_color(usage.cpu)),
                        );
                        ui.label(
                            RichText::new(crate::trf!("RAM {:.0}%", ram * 100.0))
                                .size(9.5)
                                .monospace()
                                .color(resource_color(ram)),
                        );
                        ui.label(
                            RichText::new(crate::trf!("{fps:.0} FPS"))
                                .size(9.5)
                                .monospace()
                                .color(if fps >= 45.0 { GREEN } else { YELLOW }),
                        );
                    });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{FreeLayout, Workspace};
    use eframe::egui::{Context, RawInput, Rect, pos2, vec2};

    /// Dibuja un fotograma de Libre con el área útil indicada.
    fn frame(ctx: &Context, app: &mut OsvjApp, screen: Rect) {
        let input = RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| {
                    draw(app, ui);
                });
        });
        output.textures_delta.clear();
    }

    fn assert_rect_close(actual: Rect, expected: Rect, block: Block) {
        let ok = (actual.min.x - expected.min.x).abs() <= 1.0
            && (actual.min.y - expected.min.y).abs() <= 1.0
            && (actual.width() - expected.width()).abs() <= 1.0
            && (actual.height() - expected.height()).abs() <= 1.0;
        assert!(
            ok,
            "{block:?}: rect real {actual:?} distinto del mosaico {expected:?}"
        );
    }

    #[test]
    fn reset_free_relocates_windows_on_the_next_frames() {
        let mut app = OsvjApp::for_test();
        app.set_workspace(Workspace::Free);
        let ctx = Context::default();

        // Fotogramas en la pantalla A: egui crea y persiste su estado aquí.
        let screen_a = Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 1080.0));
        app.ui_prefs.free = FreeLayout::tiled(screen_a);
        frame(&ctx, &mut app, screen_a);
        frame(&ctx, &mut app, screen_a);
        let rects_a: Vec<Rect> = Block::ALL
            .iter()
            .map(|block| app.ui_prefs.free.rect(*block).expect("bloque A"))
            .collect();
        // Restablecer sobre otra pantalla (con desplazamiento) y dibujar:
        // las ventanas deben moverse de verdad, no quedarse en el estado de egui.
        let screen_b = Rect::from_min_size(pos2(120.0, 80.0), vec2(1600.0, 900.0));
        let expected = FreeLayout::tiled(screen_b);
        app.reset_free(screen_b);
        frame(&ctx, &mut app, screen_b);
        for (block, before) in Block::ALL.iter().zip(&rects_a) {
            let moved = app.ui_prefs.free.rect(*block).expect("bloque B");
            assert_ne!(moved, *before, "{block:?} no se movió tras Restablecer");
            assert_rect_close(
                moved,
                expected.rect(*block).expect("bloque del mosaico B"),
                *block,
            );
        }

        // Un fotograma más, ya sin forzar: nada vuelve a su rect de A ni
        // sale de la pantalla B. El contenido puede autosimensionar alguna
        // ventana (igual que al arrancar), pero la posición forzada queda.
        frame(&ctx, &mut app, screen_b);
        for (block, before) in Block::ALL.iter().zip(&rects_a) {
            let rect = app
                .ui_prefs
                .free
                .rect(*block)
                .expect("bloque B tras forzar");
            assert_ne!(rect, *before, "{block:?} volvió a su rect de A");
            assert!(
                rect.min.x >= screen_b.min.x - 1.0
                    && rect.min.y >= screen_b.min.y - 1.0
                    && rect.max.x <= screen_b.max.x + 1.0
                    && rect.max.y <= screen_b.max.y + 1.0,
                "{block:?}: {rect:?} fuera de la pantalla B {screen_b:?}"
            );
        }
        // Navegador y monitores sí rellenan su ventana: conservan el mosaico.
        for block in [Block::Browser, Block::Monitors] {
            assert_rect_close(
                app.ui_prefs.free.rect(block).expect("bloque B tras forzar"),
                expected.rect(block).expect("bloque del mosaico B"),
                block,
            );
        }
    }
}
