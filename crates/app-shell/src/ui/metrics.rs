//! Métricas puras de la interfaz.
//!
//! Traduce el espacio disponible en medidas concretas (rejilla, tarjetas, pies)
//! para que las vistas decidan qué mostrar. No guarda estado ni toca el contexto
//! de egui: todas las funciones dependen solo de sus argumentos.
//!
//! Las vistas de las tareas 3, 6 y 7 consumirán estas medidas; mientras tanto el
//! crate no las usa fuera de las pruebas, así que `dead_code` se silencia aquí.
#![allow(dead_code)]

use eframe::egui::Vec2;

/// Medidas de la rejilla de clips para un área y un número de columnas.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GridMetrics {
    /// Ancho de la columna de etiquetas (nombres de capa).
    pub label_w: f32,
    /// Ancho de cada celda de clip.
    pub cell_w: f32,
    /// Alto de cada celda, en proporción 16:9 y dentro de límites.
    pub cell_h: f32,
    /// Si cabe la cabecera con los números de columna.
    pub show_header: bool,
}

/// Calcula las medidas de la rejilla.
///
/// La etiqueta de capa se ensancha con la ventana; el ancho de celda descuenta
/// etiqueta y separaciones y nunca baja de 40 px. El alto mantiene 16:9 entre
/// 26 y 96 px. La cabecera solo aparece con espacio suficiente.
#[must_use]
pub(crate) fn grid_metrics(available: Vec2, columns: usize) -> GridMetrics {
    let label_w = if available.x >= 560.0 {
        80.0
    } else if available.x >= 420.0 {
        56.0
    } else {
        44.0
    };
    let columns = columns.max(1);
    let columns_f = columns as f32;
    let cell_w = ((available.x - label_w - 4.0 * (columns_f + 1.0)) / columns_f).max(40.0);
    let cell_h = (cell_w * 9.0 / 16.0).clamp(26.0, 96.0);

    GridMetrics {
        label_w,
        cell_w,
        cell_h,
        show_header: available.x >= 560.0,
    }
}

/// Nivel de detalle que admite una celda según su ancho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellMode {
    /// Miniatura, nombre y estado.
    Full,
    /// Miniatura y nombre.
    Compact,
    /// Miniatura y una marca de estado.
    Minimal,
    /// Solo la miniatura.
    ThumbOnly,
}

/// Elige el nivel de detalle de una celda a partir de los puntos de ruptura.
#[must_use]
pub(crate) fn cell_mode(cell_w: f32) -> CellMode {
    if cell_w >= 104.0 {
        CellMode::Full
    } else if cell_w >= 72.0 {
        CellMode::Compact
    } else if cell_w >= 52.0 {
        CellMode::Minimal
    } else {
        CellMode::ThumbOnly
    }
}

/// Número máximo de caracteres del nombre que caben en una celda.
#[must_use]
pub(crate) fn cell_text_chars(cell_w: f32) -> usize {
    ((cell_w - 8.0) / 5.2).max(4.0) as usize
}

/// Columnas de tarjetas que caben en un panel.
#[must_use]
pub(crate) fn card_columns(panel_w: f32) -> usize {
    if panel_w >= 220.0 { 2 } else { 1 }
}

/// Nivel de detalle del pie de la rejilla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FooterMode {
    /// Controles y texto completos.
    Full,
    /// Controles agrupados y texto corto.
    Compact,
    /// Solo lo imprescindible.
    Minimal,
}

/// Elige el nivel de detalle del pie según su ancho.
#[must_use]
pub(crate) fn compact_footer(width: f32) -> FooterMode {
    if width >= 520.0 {
        FooterMode::Full
    } else if width >= 360.0 {
        FooterMode::Compact
    } else {
        FooterMode::Minimal
    }
}

/// Filas de rejilla que caben en el alto disponible, sin pasar del total.
#[must_use]
pub(crate) fn visible_grid_rows(available_h: f32, cell_h: f32, rows: usize) -> usize {
    if rows == 0 {
        return 0;
    }
    ((available_h / (cell_h + 4.0)).floor() as usize).clamp(1, rows)
}

/// Si la tarjeta de capa debe usar su variante compacta.
#[must_use]
pub(crate) fn layer_card_compact(width: f32) -> bool {
    width < 260.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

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
}
