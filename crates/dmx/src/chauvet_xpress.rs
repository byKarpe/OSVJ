//! Puente dinámico para interfaces USB **Chauvet DJ Xpress** (Xpress 100 / 512 /
//! 512S / 512 Plus / 1024) usando la librería `efk_hardware.dll` instalada por
//! Chauvet ShowXpress / SweetLight / TheLightingController.
//!
//! # Responsabilidad
//!
//! - Localizar `efk_hardware.dll` en el sistema sin redistribuir DLLs privativas.
//! - Cargarla dinámicamente en tiempo de ejecución (con `LOAD_WITH_ALTERED_SEARCH_PATH`
//!   en Windows para que resuelva `efk_usb.dll` y `ftd2xx.dll` del mismo directorio).
//! - Abrir el hardware (`EFK_check_hardware`, `EFK_open`, `EFK_stream_mode`),
//!   consultar el nombre de las interfaces conectadas (`EFK_get_name_of_interfaces`)
//!   y transmitir universos DMX512 en vivo (`EFK_send_dmx`).

#![allow(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Número máximo de universos consecutivos en el búfer EFK (16 × 512 = 8192 bytes).
pub const MAX_EFK_UNIVERSES: usize = 16;

/// Estado de detección del puente Chauvet DJ Xpress (`efk_hardware.dll`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChauvetXpressStatus {
    /// `true` si se encontró `efk_hardware.dll` instalada en el equipo.
    pub available: bool,
    /// Ruta completa a `efk_hardware.dll` cuando está disponible.
    pub dll_path: Option<String>,
    /// Nombre(s) de interfaces físicas detectadas por `EFK_get_name_of_interfaces`.
    pub interfaces: String,
    /// Mensaje de estado legible para la interfaz.
    pub message: String,
}

/// Busca `efk_hardware.dll` en las rutas habituales de Chauvet ShowXpress.
#[must_use]
pub fn find_efk_hardware_dll() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut candidates = Vec::new();
        if let Ok(custom_dir) = std::env::var("OSVJ_SHOWXPRESS_DIR") {
            let trimmed = custom_dir.trim();
            if !trimmed.is_empty() {
                candidates.push(PathBuf::from(trimmed).join("efk_hardware.dll"));
            }
        }
        candidates.push(PathBuf::from(
            r"C:\Program Files\ShowXpress\efk_hardware.dll",
        ));
        candidates.push(PathBuf::from(
            r"C:\Program Files\SweetLight\efk_hardware.dll",
        ));
        candidates.push(PathBuf::from(
            r"C:\Program Files\TheLightingController\efk_hardware.dll",
        ));
        candidates.push(PathBuf::from(r"C:\Program Files\QuickDMX\efk_hardware.dll"));
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            candidates.push(dir.join("efk_hardware.dll"));
        }
        candidates.into_iter().find(|p| p.is_file())
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Aplica la permutación autoinversa que `efk_hardware.dll` aplica internamente
/// al recibir el búfer de `EFK_send_dmx`: para `i` en `10..=19`, si `buf[i + 10] > i * 5 + 50`
/// intercambia `buf[i]` con `buf[i + 20]`.
///
/// Como los índices leídos (`20..=29`) son disjuntos de los intercambiados
/// (`10..=19` y `30..=39`), aplicar esta función antes de `EFK_send_dmx` hace
/// que la DLL restaure exactamente los canales DMX originales 1..512.
pub fn encode_efk_dmx_buffer(buf: &mut [u8]) {
    if buf.len() < 40 {
        return;
    }
    for i in 10..=19 {
        if usize::from(buf[i + 10]) > i * 5 + 50 {
            buf.swap(i, i + 20);
        }
    }
}

/// Consulta si `efk_hardware.dll` está presente en el equipo (sin bloquear si no hay dongle).
#[must_use]
pub fn probe_chauvet_xpress() -> ChauvetXpressStatus {
    match find_efk_hardware_dll() {
        Some(path) => ChauvetXpressStatus {
            available: true,
            dll_path: Some(path.display().to_string()),
            interfaces: String::new(),
            message: format!("ShowXpress detectado ({})", path.display()),
        },
        None => ChauvetXpressStatus {
            available: false,
            dll_path: None,
            interfaces: String::new(),
            message: "Instalá Chauvet ShowXpress para habilitar el driver nativo efk_hardware.dll"
                .to_owned(),
        },
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{
        ChauvetXpressStatus, MAX_EFK_UNIVERSES, encode_efk_dmx_buffer, find_efk_hardware_dll,
    };
    use crate::UNIVERSE_CHANNELS;
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
    use std::time::{Duration, Instant};

    type FnVoid = unsafe extern "C" fn() -> i64;
    type FnGetStr = unsafe extern "C" fn() -> *const u16;
    type FnSendDmx = unsafe extern "C" fn(*const u8) -> i64;

    /// Puente activo hacia `efk_hardware.dll` para transmitir universos DMX a
    /// interfaces Chauvet DJ Xpress conectadas por USB.
    pub struct ChauvetXpressBridge {
        lib: Option<Library>,
        dll_path: Option<String>,
        opened: bool,
        interfaces: String,
        buffer: Vec<u8>,
        scratch: Vec<u8>,
        dirty: bool,
        last_sent: Instant,
        sent: u64,
        error: Option<String>,
    }

    impl ChauvetXpressBridge {
        /// Crea el puente sin cargar todavía la DLL.
        #[must_use]
        pub fn new() -> Self {
            let cap = MAX_EFK_UNIVERSES * UNIVERSE_CHANNELS;
            Self {
                lib: None,
                dll_path: None,
                opened: false,
                interfaces: String::new(),
                buffer: vec![0u8; cap],
                scratch: vec![0u8; cap],
                dirty: false,
                last_sent: Instant::now() - Duration::from_secs(1),
                sent: 0,
                error: None,
            }
        }

        /// Garantiza que `efk_hardware.dll` esté cargada y el hardware abierto en modo stream.
        pub fn ensure_open(&mut self) -> Result<(), String> {
            if self.opened && self.lib.is_some() {
                return Ok(());
            }
            let Some(path) = find_efk_hardware_dll() else {
                let msg =
                    "Chauvet Xpress: no se encontró efk_hardware.dll (instala Chauvet ShowXpress)"
                        .to_owned();
                self.error = Some(msg.clone());
                return Err(msg);
            };
            let lib = unsafe { Library::load_with_flags(&path, LOAD_WITH_ALTERED_SEARCH_PATH) }
                .map_err(|err| {
                    let msg = format!(
                        "Chauvet Xpress: no se pudo cargar {}: {err}",
                        path.display()
                    );
                    self.error = Some(msg.clone());
                    msg
                })?;

            unsafe {
                if let Ok(check_fn) = lib.get::<FnVoid>(b"EFK_check_hardware\0") {
                    let _ = check_fn();
                }
                if let Ok(open_fn) = lib.get::<FnVoid>(b"EFK_open\0") {
                    let _ = open_fn();
                }
                if let Ok(stream_fn) = lib.get::<FnVoid>(b"EFK_stream_mode\0") {
                    let _ = stream_fn();
                }
                if let Ok(names_fn) = lib.get::<FnGetStr>(b"EFK_get_name_of_interfaces\0") {
                    let ptr = names_fn();
                    self.interfaces = read_wide_string(ptr);
                }
            }

            self.dll_path = Some(path.display().to_string());
            self.lib = Some(lib);
            self.opened = true;
            self.error = None;
            log::info!(
                "DMX LightShow: Chauvet Xpress (efk_hardware.dll) listo · interfaces: «{}»",
                if self.interfaces.is_empty() {
                    "ninguna detectada aún"
                } else {
                    &self.interfaces
                }
            );
            Ok(())
        }

        /// Actualiza los 512 canales de un universo (0..MAX_EFK_UNIVERSES) en el búfer compartido.
        pub fn stage_universe(&mut self, universe_slot: usize, channels: &[u8; UNIVERSE_CHANNELS]) {
            if universe_slot >= MAX_EFK_UNIVERSES {
                return;
            }
            let start = universe_slot * UNIVERSE_CHANNELS;
            let slice = &mut self.buffer[start..start + UNIVERSE_CHANNELS];
            if slice != channels {
                slice.copy_from_slice(channels);
                self.dirty = true;
            }
        }

        /// Envía el búfer multiuniverso a `EFK_send_dmx` si cambió o expiró el latido.
        pub fn flush(&mut self) -> bool {
            if let Err(err) = self.ensure_open() {
                log::warn!("{err}");
                return false;
            }
            let now = Instant::now();
            if !self.dirty && now.duration_since(self.last_sent) < Duration::from_millis(500) {
                return false;
            }
            let Some(lib) = self.lib.as_ref() else {
                return false;
            };
            self.scratch.copy_from_slice(&self.buffer);
            encode_efk_dmx_buffer(&mut self.scratch);
            let sent_ok = unsafe {
                match lib.get::<FnSendDmx>(b"EFK_send_dmx\0") {
                    Ok(send_fn) => {
                        let _ = send_fn(self.scratch.as_ptr());
                        true
                    }
                    Err(err) => {
                        self.error =
                            Some(format!("Chauvet Xpress: falta símbolo EFK_send_dmx: {err}"));
                        false
                    }
                }
            };
            if sent_ok {
                self.sent += 1;
                self.dirty = false;
                self.last_sent = now;
                self.error = None;
            }
            sent_ok
        }

        /// Apaga todos los canales y envía trama en cero.
        pub fn blackout_all(&mut self) {
            if !self.opened {
                return;
            }
            self.buffer.fill(0);
            self.dirty = true;
            let _ = self.flush();
        }

        /// Paquetes enviados a través de `efk_hardware.dll`.
        #[must_use]
        pub fn sent(&self) -> u64 {
            self.sent
        }

        /// Último error registrado.
        #[must_use]
        pub fn error(&self) -> Option<&str> {
            self.error.as_deref()
        }

        /// Estado detallado para la interfaz.
        #[must_use]
        pub fn status(&self) -> ChauvetXpressStatus {
            if self.opened {
                ChauvetXpressStatus {
                    available: true,
                    dll_path: self.dll_path.clone(),
                    interfaces: self.interfaces.clone(),
                    message: if self.interfaces.is_empty() {
                        "efk_hardware.dll cargada · conecta tu Chauvet DJ Xpress por USB".to_owned()
                    } else {
                        format!("Conectado: {}", self.interfaces)
                    },
                }
            } else {
                super::probe_chauvet_xpress()
            }
        }
    }

    impl Default for ChauvetXpressBridge {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Drop for ChauvetXpressBridge {
        fn drop(&mut self) {
            if self.opened
                && let Some(lib) = self.lib.as_ref()
            {
                unsafe {
                    if let Ok(close_fn) = lib.get::<FnVoid>(b"EFK_close\0") {
                        let _ = close_fn();
                    }
                }
            }
        }
    }

    unsafe fn read_wide_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while len < 512 {
            let ch = unsafe { *ptr.add(len) };
            if ch == 0 {
                break;
            }
            len += 1;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        String::from_utf16_lossy(slice).trim().to_owned()
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::ChauvetXpressStatus;
    use crate::UNIVERSE_CHANNELS;

    /// Stub multiplataforma en Linux/macOS (el driver `efk_hardware.dll` es Windows x64).
    #[derive(Default)]
    pub struct ChauvetXpressBridge {
        error: Option<String>,
    }

    impl ChauvetXpressBridge {
        /// Crea un puente inactivo en sistemas no Windows.
        #[must_use]
        pub fn new() -> Self {
            Self {
                error: Some(
                    "Chauvet DJ Xpress (efk_hardware.dll) requiere Windows x64 con ShowXpress instalado"
                        .to_owned(),
                ),
            }
        }

        /// Intenta abrir el puente (devuelve error informativo en Linux/macOS).
        pub fn ensure_open(&mut self) -> Result<(), String> {
            Err(self
                .error
                .clone()
                .unwrap_or_else(|| "Chauvet Xpress no disponible en este sistema".to_owned()))
        }

        /// No-op en sistemas no Windows.
        pub fn stage_universe(
            &mut self,
            _universe_slot: usize,
            _channels: &[u8; UNIVERSE_CHANNELS],
        ) {
        }

        /// No-op en sistemas no Windows.
        pub fn flush(&mut self) -> bool {
            false
        }

        /// No-op en sistemas no Windows.
        pub fn blackout_all(&mut self) {}

        /// Paquetes enviados (siempre 0 fuera de Windows).
        #[must_use]
        pub fn sent(&self) -> u64 {
            0
        }

        /// Último error.
        #[must_use]
        pub fn error(&self) -> Option<&str> {
            self.error.as_deref()
        }

        /// Estado para la interfaz.
        #[must_use]
        pub fn status(&self) -> ChauvetXpressStatus {
            super::probe_chauvet_xpress()
        }
    }
}

pub use imp::ChauvetXpressBridge;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::UNIVERSE_CHANNELS;

    #[test]
    fn efk_buffer_scramble_is_self_inverse() {
        let mut original = [0u8; UNIVERSE_CHANNELS];
        for (idx, b) in original.iter_mut().enumerate() {
            *b = ((idx * 17 + 33) % 256) as u8;
        }
        // Forzar algunos valores por encima del umbral i*5 + 50 (100..145)
        original[20] = 200;
        original[25] = 250;
        original[10] = 11;
        original[30] = 33;

        let mut encoded = original;
        encode_efk_dmx_buffer(&mut encoded);
        // Debe haber intercambiado índice 10 y 30 porque original[20] = 200 > 100
        assert_eq!(encoded[10], 33);
        assert_eq!(encoded[30], 11);

        // Aplicar la misma función por segunda vez (lo que hace efk_hardware.dll)
        // debe restaurar el búfer exacto byte a byte.
        encode_efk_dmx_buffer(&mut encoded);
        assert_eq!(encoded, original);
    }

    #[test]
    fn probe_chauvet_xpress_does_not_panic() {
        let _ = probe_chauvet_xpress();
    }
}
