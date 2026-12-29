//! OpenSource VJ — composición raíz del producto.
//!
//! `app-shell` monta la interfaz egui, el motor de composición en CPU y la
//! persistencia del proyecto. Es el único crate que conoce a la vez la UI y los
//! motores; ningún otro crate depende de él.
//!
//! # Módulos
//!
//! - [`app`]: estado, atajos, render por frame y guardado.
//! - [`engine`]: disparos cuantizados y composición de capas.
//! - [`fs_browser`]: navegador de carpetas con miniaturas en segundo plano.
//! - [`gpu`]: composición de capas en GPU con presentación directa en egui.
//! - [`media_cache`]: caché de medios y streams de vídeo.
//! - [`resources`]: monitor de CPU y RAM del equipo.
//! - [`search`]: búsqueda de medios en todo el equipo en segundo plano.
//! - [`selftest`]: autodiagnóstico sin ventana.
//! - [`workspace`]: espacios de trabajo y preferencias de paneles.

pub mod app;
pub mod convert;
pub mod engine;
pub mod fs_browser;
pub mod gpu;
pub mod i18n;
pub mod media_cache;
pub mod monitors;
pub mod resources;
pub mod search;
pub mod selftest;
mod theme;
mod ui;
pub mod workspace;

pub use app::{APP_NAME, APP_SHORT, APP_VERSION, OsvjApp};

/// Configuración de wgpu que habilita texturas DXT comprimidas (BC1/BC3).
///
/// eframe pide un dispositivo sin características opcionales. Para reproducir
/// DXV3 sin descomprimir en CPU hace falta `TEXTURE_COMPRESSION_BC`; se activa
/// solo si el adaptador la soporta y se conserva el resto de la configuración.
#[must_use]
pub fn wgpu_configuration() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut config = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut config.wgpu_setup {
        let previous = std::sync::Arc::clone(&setup.device_descriptor);
        setup.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = previous(adapter);
            descriptor.required_features |=
                adapter.features() & eframe::wgpu::Features::TEXTURE_COMPRESSION_BC;
            descriptor
        });
    }
    config
}
