//! Tema visual Mac Seamless: glassmorphism oscuro índigo/violeta, ventana
//! integrada sin barra de título separada y fondo continuo de borde a borde.
//!
//! Este es el estándar visual obligatorio para todas las vistas nuevas (ver
//! `.opencode/skills/mac-seamless-ui/SKILL.md` y `AGENTS.md`).

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Margin, Painter,
    Pos2, Rect, ResizeDirection, Sense, Shadow, Stroke, StrokeKind, TextStyle, ViewportCommand,
    pos2, vec2,
};

/// Color translúcido sin premultiplicar, válido en constantes.
///
/// egui guarda los colores premultiplicados; aquí se convierte una vez.
const fn glass(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    const fn mix(c: u8, a: u8) -> u8 {
        ((c as u16 * a as u16 + 127) / 255) as u8
    }
    Color32::from_rgba_premultiplied(mix(r, a), mix(g, a), mix(b, a), a)
}

/// Acento principal violeta con glow (elemento activo, foco, disparo).
pub const ORANGE: Color32 = Color32::from_rgb(0xC0, 0x4B, 0xFF);
/// Violeta apagado para fondos seleccionados.
pub const ORANGE_DIM: Color32 = glass(0x7C, 0x2A, 0xE8, 110);
/// Verde de reproducción.
pub const GREEN: Color32 = Color32::from_rgb(0x28, 0xC8, 0x40);
/// Amarillo de aviso / disparo en cola.
pub const YELLOW: Color32 = Color32::from_rgb(0xFE, 0xBC, 0x2E);
/// Fondo general de la ventana: transparente; lo pinta el fondo continuo.
pub const BG: Color32 = Color32::TRANSPARENT;
/// Fondo de paneles translúcidos (glass 5%).
pub const PANEL: Color32 = glass(255, 255, 255, 13);
/// Fondo elevado de tarjetas de cristal (glass 7%).
pub const CARD: Color32 = glass(255, 255, 255, 18);
/// Fondo de campos de texto y zonas hundidas.
pub const SUNKEN: Color32 = glass(0, 0, 0, 90);
/// Borde o separador muy sutil (glass 6%).
pub const STROKE: Color32 = glass(255, 255, 255, 15);
/// Borde de luz de cristal (glass 14%).
pub const GLASS_EDGE: Color32 = glass(255, 255, 255, 36);
/// Tokens de tarjeta de cristal.
pub const GLASS_FILL: Color32 = glass(255, 255, 255, 18);
/// Hover de tarjeta de cristal (glass 11%).
pub const GLASS_FILL_HOVER: Color32 = glass(255, 255, 255, 28);
/// Borde de tarjeta de cristal (glass 14%).
pub const GLASS_BORDER: Color32 = glass(255, 255, 255, 36);
/// Fondo de píldora translúcida (glass 16%).
pub const PILL_FILL: Color32 = glass(255, 255, 255, 41);
/// Inicio del degradado de acción primaria.
pub const ACCENT_START: Color32 = Color32::from_rgb(0xD9, 0x26, 0xAA);
/// Fin del degradado de acción primaria.
pub const ACCENT_END: Color32 = Color32::from_rgb(0x7C, 0x2A, 0xE8);
/// Semáforo rojo (cerrar).
pub const TRAFFIC_RED: Color32 = Color32::from_rgb(0xFF, 0x5F, 0x57);
/// Semáforo amarillo (minimizar).
pub const TRAFFIC_YELLOW: Color32 = Color32::from_rgb(0xFE, 0xBC, 0x2E);
/// Semáforo verde (maximizar).
pub const TRAFFIC_GREEN: Color32 = Color32::from_rgb(0x28, 0xC8, 0x40);
/// Degradado de fondo: arriba, centro y abajo.
pub const BACKDROP_TOP: Color32 = Color32::from_rgb(0x16, 0x0B, 0x2E);
/// Centro del degradado de fondo.
pub const BACKDROP_MID: Color32 = Color32::from_rgb(0x22, 0x10, 0x44);
/// Base del degradado de fondo.
pub const BACKDROP_BOTTOM: Color32 = Color32::from_rgb(0x2B, 0x14, 0x56);
/// Texto principal.
pub const TEXT: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Texto secundario.
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xC8, 0xBF, 0xE0);
/// Texto muy apagado.
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x90, 0x85, 0xB0);
/// Superficie elevada sutil, sobre paneles.
pub const SURFACE_1: Color32 = glass(255, 255, 255, 18);
/// Superficie de popups y ventanas flotantes (violeta oscuro translúcido).
pub const SURFACE_2: Color32 = glass(30, 16, 58, 235);
/// Borde fino de baja intensidad para separar superficies.
pub const HAIRLINE: Color32 = glass(255, 255, 255, 15);
/// Fondo suave de hover y selección secundaria.
pub const ACCENT_SOFT: Color32 = glass(0xC0, 0x4B, 0xFF, 45);
/// Sombra suave de popups y ventanas.
pub const SHADOW: Color32 = Color32::from_black_alpha(110);
/// Radio de las tarjetas de cristal.
pub const CARD_RADIUS: u8 = 16;
/// Padding interior de las tarjetas de cristal.
pub const CARD_PADDING: i8 = 18;
/// Alto de la franja superior integrada (zona de arrastre).
pub const TITLEBAR_HEIGHT: f32 = 44.0;
/// Ancho de la barra lateral de iconos.
pub const SIDEBAR_WIDTH: f32 = 68.0;
/// Margen izquierdo reservado para los semáforos nativos de macOS.
pub const MACOS_TRAFFIC_INSET: f32 = 78.0;
/// Radio de los semáforos dibujados en Windows/Linux.
pub const TRAFFIC_LIGHT_RADIUS: f32 = 6.5;

/// Papel tipográfico dentro de la escala del producto.
// La escala completa se consume en las tareas de rejilla, navegador y popups.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    /// Marca o cifra protagonista.
    Display,
    /// Título de panel o ventana.
    Title,
    /// Texto de lectura y botones.
    Body,
    /// Etiquetas de campo y pestañas.
    Label,
    /// Texto auxiliar y metadatos.
    Caption,
    /// Detalle mínimo de rejilla o pie.
    Micro,
}

/// Tamaño en puntos del papel tipográfico indicado.
#[must_use]
pub fn text_size(role: TextRole) -> f32 {
    match role {
        TextRole::Display => 19.0,
        TextRole::Title => 15.0,
        TextRole::Body => 13.0,
        TextRole::Label => 11.0,
        TextRole::Caption => 9.5,
        TextRole::Micro => 8.5,
    }
}

/// Fuente proporcional del papel tipográfico indicado.
#[must_use]
pub fn font(role: TextRole) -> FontId {
    FontId::proportional(text_size(role))
}

/// Superficie de popup de cristal: radio 16, borde de luz y sombra suave.
// Los omnibox y menús la consumen en tareas posteriores del plan.
#[allow(dead_code)]
pub fn popup_frame() -> Frame {
    Frame::NONE
        .fill(SURFACE_2)
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .stroke(Stroke::new(1.0, GLASS_BORDER))
        .inner_margin(Margin::same(12))
        .shadow(Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: SHADOW,
        })
}

/// Superficie de tarjeta de cristal: radio 16 y borde de acento si está seleccionada.
// La rejilla y el navegador la consumen en tareas posteriores del plan.
#[allow(dead_code)]
pub fn card_frame(selected: bool) -> Frame {
    Frame::NONE
        .fill(if selected { CARD } else { SURFACE_1 })
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .stroke(Stroke::new(
            1.0,
            if selected { ORANGE } else { GLASS_BORDER },
        ))
        .inner_margin(Margin::same(6))
}

/// Pinta el fondo continuo Mac Seamless: degradado índigo→violeta con
/// esquinas redondeadas de 16 px, halos radiales magenta/púrpura y borde
/// exterior de 1 px `rgba(255,255,255,0.14)`.
///
/// Debe llamarse una vez por fotograma al inicio del dibujo, antes de paneles
/// y barras, para que las superficies translúcidas lo dejen ver sin cortes.
pub fn draw_seamless_background(painter: &Painter, rect: Rect) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let radius = CornerRadius::same(CARD_RADIUS);
    let corner = f32::from(CARD_RADIUS).min(rect.height() * 0.5);
    let mut ys = Vec::with_capacity(24);
    if rect.height() <= corner * 2.0 + 1.0 {
        let steps = 12;
        for i in 0..=steps {
            ys.push(rect.top() + rect.height() * i as f32 / steps as f32);
        }
    } else {
        let slices = 10;
        for i in 0..=slices {
            ys.push(rect.top() + corner * i as f32 / slices as f32);
        }
        for i in (0..=slices).rev() {
            ys.push(rect.bottom() - corner * i as f32 / slices as f32);
        }
    }
    ys.dedup_by(|a, b| (*a - *b).abs() < 0.01);

    let color_at = |y: f32| {
        let t = ((y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        if t < 0.5 {
            BACKDROP_TOP.lerp_to_gamma(BACKDROP_MID, t * 2.0)
        } else {
            BACKDROP_MID.lerp_to_gamma(BACKDROP_BOTTOM, (t - 0.5) * 2.0)
        }
    };
    let max_radius = 0.5 * rect.width().min(rect.height());
    let r = f32::from(CARD_RADIUS).min(max_radius);
    let mut mesh = egui::Mesh::default();
    for pair in ys.windows(2) {
        let (top, bottom) = (pair[0], pair[1]);
        let top_color = color_at(top);
        let bottom_color = color_at(bottom);
        let top_inset = corner_inset(r, top - rect.top()).max(corner_inset(r, rect.bottom() - top));
        let bottom_inset =
            corner_inset(r, bottom - rect.top()).max(corner_inset(r, rect.bottom() - bottom));
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(pos2(rect.left() + top_inset, top), top_color);
        mesh.colored_vertex(pos2(rect.right() - top_inset, top), top_color);
        mesh.colored_vertex(pos2(rect.right() - bottom_inset, bottom), bottom_color);
        mesh.colored_vertex(pos2(rect.left() + bottom_inset, bottom), bottom_color);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(egui::Shape::mesh(mesh));

    // Halos radiales detrás del contenido, recortados al interior redondeado.
    let inner = painter.with_clip_rect(rect.shrink(f32::from(CARD_RADIUS)));
    let short = rect.width().min(rect.height());
    radial_halo(
        &inner,
        pos2(
            rect.left() + rect.width() * 0.62,
            rect.top() + rect.height() * 0.40,
        ),
        short * 0.55,
        Color32::from_rgba_unmultiplied(0x6A, 0x1B, 0x9A, 84),
    );
    radial_halo(
        &inner,
        pos2(
            rect.left() + rect.width() * 0.24,
            rect.top() + rect.height() * 0.72,
        ),
        short * 0.46,
        Color32::from_rgba_unmultiplied(0xA8, 0x24, 0x9A, 70),
    );

    painter.rect_stroke(
        rect.shrink(0.5),
        radius,
        Stroke::new(1.0, GLASS_EDGE),
        StrokeKind::Inside,
    );
}

/// Halo radial suave: color en el centro que se desvanece a transparente.
fn radial_halo(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    if radius <= 1.0 {
        return;
    }
    const SEGMENTS: usize = 48;
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let edge = Color32::from_rgba_unmultiplied(r, g, b, 0);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..=SEGMENTS {
        let angle = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        mesh.colored_vertex(center + vec2(angle.cos(), angle.sin()) * radius, edge);
    }
    for i in 0..SEGMENTS {
        mesh.add_triangle(0, (i + 1) as u32, (i + 2) as u32);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Tarjeta de cristal Mac Seamless: fondo `rgba(255,255,255,0.07)` (hover
/// `0.11`), borde de 1 px `rgba(255,255,255,0.14)`, esquinas de 16 px y
/// padding de 18 px. `accent_color` tiñe el borde; pasa `Color32::TRANSPARENT`
/// para el borde neutro.
pub fn glass_card<R>(
    ui: &mut egui::Ui,
    accent_color: Color32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let bg_idx = ui.painter().add(egui::Shape::Noop);
    let inner = Frame::NONE
        .inner_margin(Margin::same(CARD_PADDING))
        .show(ui, add_contents);
    let rect = inner.response.rect;
    let hovered = ui.rect_contains_pointer(rect);
    let id = egui::Id::unique((
        "glass_card",
        rect.left().to_bits(),
        rect.top().to_bits(),
        rect.width().to_bits(),
    ));
    let t = ui.ctx().animate_bool_with_time(id, hovered, 0.22);
    let fill = GLASS_FILL.lerp_to_gamma(GLASS_FILL_HOVER, t);
    let border = if accent_color == Color32::TRANSPARENT {
        GLASS_BORDER
    } else {
        accent_color
    };
    let _ = bg_idx;
    ui.painter().set(
        bg_idx,
        egui::epaint::RectShape::new(
            rect,
            CornerRadius::same(CARD_RADIUS),
            fill,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        ),
    );
    inner
}

/// Botón cápsula translúcido `rgba(255,255,255,0.16)` con hover animado.
pub fn pill_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let fg = TEXT;
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(TextRole::Body), fg);
    let size = galley.size() + vec2(28.0, 10.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let id = egui::Id::unique((
        "pill_button",
        rect.left().to_bits(),
        rect.top().to_bits(),
        rect.width().to_bits(),
    ));
    let t = ui
        .ctx()
        .animate_bool_with_time(id, response.hovered(), 0.18);
    let radius = CornerRadius::same(255);
    let fill = PILL_FILL.lerp_to_gamma(Color32::from_white_alpha(64), t);
    let fill = if response.is_pointer_button_down_on() {
        PILL_FILL.lerp_to_gamma(Color32::from_white_alpha(30), 0.6)
    } else {
        fill
    };
    ui.painter().rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0, Color32::from_white_alpha(31)),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, fg);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    response
}

/// Botón de acción primaria: cápsula con degradado `#D926AA` → `#7C2AE8`,
/// borde fino blanco y glow púrpura.
pub fn primary_action_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let fg = Color32::WHITE;
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(TextRole::Body), fg);
    let size = galley.size() + vec2(32.0, 12.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let id = egui::Id::unique((
        "primary_action",
        rect.left().to_bits(),
        rect.top().to_bits(),
        rect.width().to_bits(),
    ));
    let t = ui.ctx().animate_bool_with_time(id, response.hovered(), 0.2);
    let radius = CornerRadius::same(255);
    // Glow exterior suave.
    let glow = 0.5 + 0.5 * t;
    ui.painter().rect_stroke(
        rect.expand(2.5),
        radius,
        Stroke::new(
            6.0,
            Color32::from_rgba_unmultiplied(0xC0, 0x4B, 0xFF, (26.0 * glow) as u8),
        ),
        StrokeKind::Outside,
    );
    ui.painter().rect_stroke(
        rect.expand(1.0),
        radius,
        Stroke::new(
            3.0,
            Color32::from_rgba_unmultiplied(0xC0, 0x4B, 0xFF, (44.0 * glow) as u8),
        ),
        StrokeKind::Outside,
    );
    gradient_fill(ui.painter(), rect, radius);
    if response.hovered() {
        silhouette_fill(ui.painter(), rect, radius, Color32::from_white_alpha(18));
    }
    if response.is_pointer_button_down_on() {
        silhouette_fill(ui.painter(), rect, radius, Color32::from_black_alpha(28));
    }
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha(70)),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, fg);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    response
}

/// Franja superior integrada de 44 px: zona de arrastre de ventana, título
/// centrado y, fuera de macOS, semáforos minimalistas a la izquierda.
///
/// En macOS los semáforos son nativos y se reserva el margen izquierdo de
/// `~78 px` para que no se solapen con texto ni botones.
pub fn titlebar_drag_area(ui: &mut egui::Ui, title: &str) {
    let width = ui.available_width();
    let (_, rect) = ui.allocate_space(vec2(width, TITLEBAR_HEIGHT));
    let is_maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));

    let drag_rect = Rect::from_min_max(
        pos2(
            rect.left()
                + if cfg!(target_os = "macos") {
                    MACOS_TRAFFIC_INSET
                } else {
                    74.0
                },
            rect.top(),
        ),
        rect.max,
    );
    let drag = ui.interact(
        drag_rect,
        ui.scope_id().with("titlebar-drag"),
        Sense::click_and_drag(),
    );
    if drag.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
    } else if drag.drag_started() || (drag.hovered() && ui.input(|i| i.pointer.primary_pressed())) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let y = rect.center().y;
        let controls = [
            ("Cerrar", TRAFFIC_RED, rect.left() + 20.0),
            ("Minimizar", TRAFFIC_YELLOW, rect.left() + 40.0),
            ("Maximizar", TRAFFIC_GREEN, rect.left() + 60.0),
        ];
        for (index, (tip, color, x)) in controls.into_iter().enumerate() {
            let center = pos2(x, y);
            let hit = Rect::from_center_size(center, vec2(20.0, 20.0));
            let response = ui
                .interact(
                    hit,
                    ui.scope_id().with(("traffic-light", index)),
                    Sense::click(),
                )
                .on_hover_text(tip);
            let fill = if response.hovered() {
                color.lerp_to_gamma(Color32::WHITE, 0.28)
            } else {
                color
            };
            ui.painter()
                .circle_filled(center, TRAFFIC_LIGHT_RADIUS, fill);
            if response.hovered() {
                ui.painter().circle_stroke(
                    center,
                    TRAFFIC_LIGHT_RADIUS,
                    Stroke::new(1.0, Color32::from_white_alpha(120)),
                );
            }
            if response.clicked() {
                match index {
                    0 => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
                    1 => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                    _ => ui
                        .ctx()
                        .send_viewport_cmd(ViewportCommand::Maximized(!is_maximized)),
                }
            }
        }
    }

    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(12.5),
        TEXT_DIM,
    );
}

/// Redimensionado por los bordes de la ventana sin decoración nativa.
///
/// En Windows/Linux la ventana es `with_decorations(false)`; este manejador
/// detecta el puntero junto a los bordes y envía `BeginResize`.
pub fn handle_window_resize(ui: &egui::Ui) {
    if cfg!(target_os = "macos") {
        return;
    }
    let ctx = ui.ctx();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if maximized {
        return;
    }
    let Some(pos) = ctx.pointer_hover_pos() else {
        return;
    };
    let rect = ctx.viewport_rect();
    let edge = 6.0;
    let left = pos.x <= rect.left() + edge;
    let right = pos.x >= rect.right() - edge;
    let top = pos.y <= rect.top() + edge;
    let bottom = pos.y >= rect.bottom() - edge;
    let direction = match (left, right, top, bottom) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
        (true, _, _, _) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
        (_, true, _, _) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
        _ => None,
    };
    if let Some((dir, cursor)) = direction {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}

/// Número de bandas del degradado de acento.
const GRADIENT_BANDS: usize = 8;

/// Inset horizontal que introduce el arco de una esquina a `dy` puntos del borde.
///
/// `dy` se mide desde el borde superior (o inferior) del rectángulo: en los
/// primeros `radius` puntos el borde curvo se adentra hasta `radius` y después
/// vuelve a cero. En `dy = 0` el inset es el radio completo; en `dy = radius`
/// es cero, donde el arco toca la recta.
fn corner_inset(radius: f32, dy: f32) -> f32 {
    if radius <= 0.0 || dy >= radius {
        return 0.0;
    }
    if dy <= 0.0 {
        return radius;
    }
    let dy_from_center = radius - dy;
    radius - (radius * radius - dy_from_center * dy_from_center).sqrt()
}

/// Inset horizontal del borde izquierdo o derecho a la altura `y`.
fn edge_inset(rect: Rect, top_radius: f32, bottom_radius: f32, y: f32) -> f32 {
    corner_inset(top_radius, y - rect.top()).max(corner_inset(bottom_radius, rect.bottom() - y))
}

/// Malla de ocho bandas horizontales con la silueta redondeada real.
///
/// Cada banda es un trapecio cuyos lados siguen el arco de la esquina, de modo
/// que la silueta visible es un rectángulo redondeado de `radius` puntos y no
/// el radio que epaint recortaría al dibujar una banda de pocos píxeles.
fn rounded_band_mesh(
    rect: Rect,
    radius: CornerRadius,
    mut color_for_band: impl FnMut(usize) -> Color32,
) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return mesh;
    }
    // epaint recorta el radio a la mitad del lado menor; replicamos ese límite
    // para que la malla nunca se salga de `rect`.
    let max_radius = 0.5 * rect.width().min(rect.height());
    let nw = f32::from(radius.nw).min(max_radius);
    let ne = f32::from(radius.ne).min(max_radius);
    let sw = f32::from(radius.sw).min(max_radius);
    let se = f32::from(radius.se).min(max_radius);

    let band_height = rect.height() / GRADIENT_BANDS as f32;
    for band in 0..GRADIENT_BANDS {
        let top = rect.top() + band_height * band as f32;
        let bottom = if band + 1 == GRADIENT_BANDS {
            rect.bottom()
        } else {
            top + band_height
        };
        let color = color_for_band(band);
        let top_left = pos2(rect.left() + edge_inset(rect, nw, sw, top), top);
        let top_right = pos2(rect.right() - edge_inset(rect, ne, se, top), top);
        let bottom_right = pos2(rect.right() - edge_inset(rect, ne, se, bottom), bottom);
        let bottom_left = pos2(rect.left() + edge_inset(rect, nw, sw, bottom), bottom);

        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(top_left, color);
        mesh.colored_vertex(top_right, color);
        mesh.colored_vertex(bottom_right, color);
        mesh.colored_vertex(bottom_left, color);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    mesh
}

/// Pinta el degradado de acento dentro de la silueta redondeada de `rect`.
pub fn gradient_fill(painter: &Painter, rect: Rect, radius: CornerRadius) {
    let mesh = rounded_band_mesh(rect, radius, |band| {
        let t = band as f32 / (GRADIENT_BANDS - 1) as f32;
        ACCENT_START.lerp_to_gamma(ACCENT_END, t)
    });
    if !mesh.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Rellena la misma silueta que [`gradient_fill`] con un color plano.
///
/// La usan las veladuras de hover y pulsado: como comparten la malla, ninguna
/// asoma fuera de las esquinas del degradado.
pub fn silhouette_fill(painter: &Painter, rect: Rect, radius: CornerRadius, color: Color32) {
    let mesh = rounded_band_mesh(rect, radius, |_| color);
    if !mesh.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Aplica el tema al contexto de egui.
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.text_styles = [
        (TextStyle::Heading, font(TextRole::Display)),
        (TextStyle::Body, font(TextRole::Body)),
        (TextStyle::Button, font(TextRole::Body)),
        (TextStyle::Small, font(TextRole::Label)),
        (
            TextStyle::Monospace,
            FontId::new(12.0, FontFamily::Monospace),
        ),
    ]
    .into();

    style.spacing.item_spacing = vec2(7.0, 6.0);
    style.spacing.button_padding = vec2(10.0, 5.0);
    style.spacing.slider_width = 120.0;
    style.spacing.combo_width = 108.0;
    style.spacing.indent = 14.0;
    style.spacing.scroll.bar_width = 6.0;
    style.animation_time = 0.22;

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = SURFACE_2;
    visuals.window_stroke = Stroke::new(1.0, GLASS_BORDER);
    visuals.extreme_bg_color = SUNKEN;
    visuals.faint_bg_color = SURFACE_1;
    visuals.selection.bg_fill = ORANGE_DIM;
    visuals.selection.stroke = Stroke::new(1.0, ORANGE);
    visuals.hyperlink_color = ORANGE;
    visuals.warn_fg_color = YELLOW;
    visuals.error_fg_color = Color32::from_rgb(255, 96, 96);

    visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, STROKE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);

    visuals.widgets.inactive.bg_fill = GLASS_FILL;
    visuals.widgets.inactive.weak_bg_fill = GLASS_FILL;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, GLASS_BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);

    visuals.widgets.hovered.bg_fill = GLASS_FILL_HOVER;
    visuals.widgets.hovered.weak_bg_fill = ACCENT_SOFT;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ORANGE);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);

    visuals.widgets.active.bg_fill = ORANGE_DIM;
    visuals.widgets.active.weak_bg_fill = ORANGE_DIM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ORANGE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);

    visuals.widgets.open.bg_fill = GLASS_FILL_HOVER;
    visuals.widgets.open.weak_bg_fill = GLASS_FILL_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, ORANGE);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);

    let popup_shadow = Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: SHADOW,
    };
    visuals.window_corner_radius = CornerRadius::same(CARD_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(CARD_RADIUS);
    visuals.window_shadow = popup_shadow;
    visuals.popup_shadow = popup_shadow;

    style.visuals = visuals;
    ctx.set_global_style(style);
}

/// Texto de título pequeño en mayúsculas.
#[must_use]
pub fn section(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into().to_uppercase())
        .size(10.5)
        .color(TEXT_FAINT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blend_over(top: Color32, below: Color32) -> Color32 {
        let [r, g, b, a] = top.to_srgba_unmultiplied();
        let a = f32::from(a) / 255.0;
        let mix = |t: u8, b: u8| (f32::from(t) * a + f32::from(b) * (1.0 - a)).round() as u8;
        Color32::from_rgb(mix(r, below.r()), mix(g, below.g()), mix(b, below.b()))
    }

    fn luminance(color: Color32) -> f32 {
        let lin = |c: u8| {
            let c = f32::from(c) / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(color.r()) + 0.7152 * lin(color.g()) + 0.0722 * lin(color.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn body_text_meets_contrast_on_the_lightest_glass() {
        let glass = blend_over(PANEL, BACKDROP_TOP);
        assert!(contrast(TEXT, glass) >= 4.5);
        assert!(contrast(TEXT_DIM, glass) >= 4.5);
    }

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
        assert_eq!(popup.corner_radius.nw, CARD_RADIUS);
        assert_eq!(popup.fill, SURFACE_2);
        assert_eq!(card_frame(false).corner_radius.nw, CARD_RADIUS);
        assert_eq!(card_frame(true).stroke.color, ORANGE);
    }

    #[test]
    fn rounded_band_mesh_follows_the_corner_arcs() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 24.0));
        let radius = CornerRadius::same(6);
        let mesh = rounded_band_mesh(rect, radius, |_| Color32::WHITE);

        // Ocho bandas, cada una con cuatro vértices y dos triángulos.
        assert_eq!(mesh.vertices.len(), 8 * 4);
        assert_eq!(mesh.indices.len(), 8 * 6);
        assert!(mesh.is_valid());

        // El inset del borde superior coincide con el radio del arco.
        assert_eq!(corner_inset(6.0, 0.0), 6.0);
        assert_eq!(corner_inset(6.0, 6.0), 0.0);
        assert!((corner_inset(6.0, 3.0) - (6.0 - 27.0f32.sqrt())).abs() < 1.0e-5);
        assert_eq!(mesh.vertices[0].pos, pos2(rect.left() + 6.0, rect.top()));

        // Ningún vértice se escapa del rectángulo ni del arco de su esquina.
        let corners = [
            (
                pos2(rect.left() + 6.0, rect.top() + 6.0),
                rect.left(),
                rect.top(),
            ),
            (
                pos2(rect.right() - 6.0, rect.top() + 6.0),
                rect.right(),
                rect.top(),
            ),
            (
                pos2(rect.left() + 6.0, rect.bottom() - 6.0),
                rect.left(),
                rect.bottom(),
            ),
            (
                pos2(rect.right() - 6.0, rect.bottom() - 6.0),
                rect.right(),
                rect.bottom(),
            ),
        ];
        for vertex in &mesh.vertices {
            let p = vertex.pos;
            assert!(rect.left() <= p.x && p.x <= rect.right());
            assert!(rect.top() <= p.y && p.y <= rect.bottom());
            for (center, edge_x, edge_y) in corners {
                let in_corner = if edge_x == rect.left() {
                    p.x < rect.left() + 6.0
                } else {
                    p.x > rect.right() - 6.0
                } && if edge_y == rect.top() {
                    p.y < rect.top() + 6.0
                } else {
                    p.y > rect.bottom() - 6.0
                };
                if in_corner {
                    assert!((p - center).length() <= 6.0 + 1.0e-3);
                }
            }
        }

        // La veladura de hover/pulsado comparte exactamente la misma silueta.
        let overlay = rounded_band_mesh(rect, radius, |_| Color32::from_white_alpha(18));
        let positions = |m: &egui::Mesh| m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>();
        assert_eq!(positions(&mesh), positions(&overlay));
    }
}
