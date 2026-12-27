//! Detección de monitores conectados.
//!
//! En Windows se consulta el número de monitores con `GetSystemMetrics`; en
//! otros sistemas se devuelve al menos uno para no bloquear la interfaz. El
//! índice que se guarda en el proyecto coincide con el orden que usa el
//! backend de ventanas al colocar una salida a pantalla completa.

#![allow(unsafe_code)] // Una única llamada Win32 de solo lectura, encapsulada.

/// Número de monitores conectados (mínimo 1).
#[must_use]
pub fn count() -> usize {
    platform_count().max(1)
}

#[cfg(windows)]
fn platform_count() -> usize {
    // `SM_CMONITORS` = 80. Es una consulta barata y no requiere COM.
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }
    // SAFETY: `GetSystemMetrics` solo lee un valor global del sistema y no
    // requiere inicialización previa.
    let value = unsafe { GetSystemMetrics(80) };
    usize::try_from(value).unwrap_or(1)
}

#[cfg(not(windows))]
fn platform_count() -> usize {
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_least_one_monitor() {
        assert!(count() >= 1);
    }
}
