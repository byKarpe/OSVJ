//! Puente dinámico multiplataforma (**Windows, macOS y Linux**) para interfaces
//! USB **Chauvet DJ Xpress** (Xpress 100 / 512 / 512S / 512 Plus / 1024) usando
//! la librería `efk_hardware` instalada por Chauvet ShowXpress / SweetLight /
//! TheLightingController:
//!
//! - **Windows:** `efk_hardware.dll` (junto a `efk_usb.dll` y `ftd2xx.dll`)
//! - **macOS:** `efk_hardware.dylib` (junto a `efk_usb.dylib`)
//! - **Linux:** `efk_hardware.so` / `libefk_hardware.so` (junto a `efk_usb.so`)
//!
//! # Responsabilidad
//!
//! - Localizar `efk_hardware` en las rutas estándar de cada sistema operativo
//!   (o mediante `OSVJ_SHOWXPRESS_DIR`) sin redistribuir librerías privativas.
//! - Cargarla dinámicamente en tiempo de ejecución (con precarga de la librería
//!   hermana `efk_usb` en macOS/Linux y `LOAD_WITH_ALTERED_SEARCH_PATH` en Windows).
//! - Abrir el hardware (`EFK_check_hardware`, `EFK_open`, `EFK_stream_mode`),
//!   consultar el nombre de las interfaces conectadas (`EFK_get_name_of_interfaces`)
//!   y transmitir hasta 16 universos DMX512 en vivo (`EFK_send_dmx`).

#![allow(unsafe_code)]

use crate::UNIVERSE_CHANNELS;
use libloading::Library;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Número máximo de universos consecutivos en el búfer EFK (16 × 512 = 8192 bytes).
pub const MAX_EFK_UNIVERSES: usize = 16;

/// Nombre de archivo de la librería `efk_hardware` en el sistema operativo actual.
#[cfg(target_os = "windows")]
pub const EFK_LIB_FILENAME: &str = "efk_hardware.dll";
/// Nombre de archivo de la librería `efk_hardware` en el sistema operativo actual.
#[cfg(target_os = "macos")]
pub const EFK_LIB_FILENAME: &str = "efk_hardware.dylib";
/// Nombre de archivo de la librería `efk_hardware` en el sistema operativo actual.
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
pub const EFK_LIB_FILENAME: &str = "efk_hardware.so";

/// Estado de detección del puente Chauvet DJ Xpress (`efk_hardware`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChauvetXpressStatus {
    /// `true` si se encontró `efk_hardware` instalada en el equipo.
    pub available: bool,
    /// Ruta completa a la librería `efk_hardware` cuando está disponible.
    pub dll_path: Option<String>,
    /// Nombre(s) de interfaces físicas detectadas por `EFK_get_name_of_interfaces`.
    pub interfaces: String,
    /// Mensaje de estado legible para la interfaz.
    pub message: String,
}

/// Busca `efk_hardware` (`.dll` en Windows, `.dylib` en macOS, `.so` en Linux)
/// en las rutas habituales de Chauvet ShowXpress / SweetLight / TheLightingController.
#[must_use]
pub fn find_efk_hardware_dll() -> Option<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(custom_dir) = std::env::var("OSVJ_SHOWXPRESS_DIR") {
        let trimmed = custom_dir.trim();
        if !trimmed.is_empty() {
            let base = PathBuf::from(trimmed);
            if base.is_file() {
                candidates.push(base);
            } else {
                candidates.push(base.join(EFK_LIB_FILENAME));
                #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
                candidates.push(base.join("libefk_hardware.so"));
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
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
    }

    #[cfg(target_os = "macos")]
    {
        for base in [
            "/Applications/ShowXpress",
            "/Applications/ShowXpress/TheLightingController.app/Contents/MacOS",
            "/Applications/SweetLight",
            "/Applications/TheLightingController",
            "/Applications/QuickDMX",
            "/usr/local/lib",
        ] {
            candidates.push(PathBuf::from(base).join("efk_hardware.dylib"));
        }
        if let Ok(home) = std::env::var("HOME") {
            let h = PathBuf::from(home);
            candidates.push(h.join("Applications/ShowXpress/efk_hardware.dylib"));
            candidates.push(h.join("Applications/TheLightingController/efk_hardware.dylib"));
            candidates.push(h.join("Applications/SweetLight/efk_hardware.dylib"));
        }
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        for base in [
            "/opt/ShowXpress",
            "/opt/TheLightingController",
            "/opt/SweetLight",
            "/opt/QuickDMX",
            "/usr/local/lib",
            "/usr/lib",
        ] {
            let dir = PathBuf::from(base);
            candidates.push(dir.join("efk_hardware.so"));
            candidates.push(dir.join("libefk_hardware.so"));
        }
        if let Ok(home) = std::env::var("HOME") {
            let h = PathBuf::from(home);
            for rel in [
                "ShowXpress",
                "TheLightingController",
                "SweetLight",
                ".local/share/ShowXpress",
                ".local/lib",
            ] {
                let dir = h.join(rel);
                candidates.push(dir.join("efk_hardware.so"));
                candidates.push(dir.join("libefk_hardware.so"));
            }
        }
    }

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(EFK_LIB_FILENAME));
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        candidates.push(dir.join("libefk_hardware.so"));
    }

    candidates.into_iter().find(|p| p.is_file())
}

/// Aplica la permutación autoinversa que `efk_hardware` aplica internamente
/// al recibir el búfer de `EFK_send_dmx`: para `i` en `10..=19`, si `buf[i + 10] > i * 5 + 50`
/// intercambia `buf[i]` con `buf[i + 20]`.
///
/// Como los índices leídos (`20..=29`) son disjuntos de los intercambiados
/// (`10..=19` y `30..=39`), aplicar esta función antes de `EFK_send_dmx` hace
/// que la librería restaure exactamente los canales DMX originales 1..512.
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

/// Consulta si `efk_hardware` está presente en el equipo (sin bloquear si no hay dongle).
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
            message: format!(
                "Instalá Chauvet ShowXpress ({EFK_LIB_FILENAME}) o definí OSVJ_SHOWXPRESS_DIR"
            ),
        },
    }
}

type FnVoid = unsafe extern "C" fn() -> i64;
type FnGetStr = unsafe extern "C" fn() -> *const u8;
type FnSendDmx = unsafe extern "C" fn(*const u8) -> i64;

/// Puente activo multiplataforma hacia `efk_hardware` para transmitir universos
/// DMX a interfaces Chauvet DJ Xpress conectadas por USB en Windows, macOS y Linux.
pub struct ChauvetXpressBridge {
    /// Mantiene cargada la librería hermana `efk_usb` en macOS/Linux para que
    /// `efk_hardware` resuelva sus símbolos sin alterar el directorio de trabajo.
    _usb_companion: Option<Library>,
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
    /// Crea el puente sin cargar todavía la librería nativa.
    #[must_use]
    pub fn new() -> Self {
        let cap = MAX_EFK_UNIVERSES * UNIVERSE_CHANNELS;
        Self {
            _usb_companion: None,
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

    /// Garantiza que `efk_hardware` esté cargada y el hardware abierto en modo stream.
    pub fn ensure_open(&mut self) -> Result<(), String> {
        if self.opened && self.lib.is_some() {
            return Ok(());
        }
        let Some(path) = find_efk_hardware_dll() else {
            let msg = format!(
                "Chauvet Xpress: no se encontró {EFK_LIB_FILENAME} (instala Chauvet ShowXpress)"
            );
            self.error = Some(msg.clone());
            return Err(msg);
        };

        let (companion, lib) = load_efk_library(&path).map_err(|err| {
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
                self.interfaces = read_efk_string(ptr);
            }
        }

        self.dll_path = Some(path.display().to_string());
        self._usb_companion = companion;
        self.lib = Some(lib);
        self.opened = true;
        self.error = None;
        log::info!(
            "DMX LightShow: Chauvet Xpress ({EFK_LIB_FILENAME}) listo · interfaces: «{}»",
            if self.interfaces.is_empty() {
                "ninguna detectada aún"
            } else {
                &self.interfaces
            }
        );
        Ok(())
    }

    /// Actualiza los 512 canales de un universo (`0..MAX_EFK_UNIVERSES`) en el búfer compartido.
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
                    self.error = Some(format!("Chauvet Xpress: falta símbolo EFK_send_dmx: {err}"));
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

    /// Paquetes enviados a través de `efk_hardware`.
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
                    format!("{EFK_LIB_FILENAME} cargada · conecta tu Chauvet DJ Xpress por USB")
                } else {
                    format!("Conectado: {}", self.interfaces)
                },
            }
        } else {
            probe_chauvet_xpress()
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

fn load_efk_library(path: &Path) -> Result<(Option<Library>, Library), libloading::Error> {
    #[cfg(target_os = "windows")]
    {
        use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library as WinLibrary};
        let win_lib = unsafe { WinLibrary::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }?;
        Ok((None, Library::from(win_lib)))
    }
    #[cfg(not(target_os = "windows"))]
    {
        // En macOS y Linux, precargar la librería hermana `efk_usb.dylib` / `efk_usb.so`
        // si existe junto a `efk_hardware` para evitar errores de búsqueda relativa.
        let companion = path.parent().and_then(|dir| {
            #[cfg(target_os = "macos")]
            let usb_names = ["efk_usb.dylib", "libefk_usb.dylib"];
            #[cfg(not(target_os = "macos"))]
            let usb_names = ["efk_usb.so", "libefk_usb.so"];

            for name in usb_names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    if let Ok(usb_lib) = unsafe { Library::new(&candidate) } {
                        return Some(usb_lib);
                    }
                }
            }
            None
        });
        let lib = unsafe { Library::new(path) }?;
        Ok((companion, lib))
    }
}

/// Decodifica la cadena devuelta por `EFK_get_name_of_interfaces()`:
/// - En Windows (PureBasic Unicode) es UTF-16 LE (`u16`).
/// - En macOS/Linux puede ser UTF-8 (PureBasic 6) o UTF-16 LE (builds anteriores).
unsafe fn read_efk_string(ptr: *const u8) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let first = unsafe { *ptr };
    if first == 0 {
        return String::new();
    }
    let second = unsafe { *ptr.add(1) };
    let looks_utf16 = cfg!(target_os = "windows") || (second == 0 && first.is_ascii());

    if looks_utf16 {
        let mut units = Vec::new();
        for idx in 0..512usize {
            let lo = unsafe { *ptr.add(idx * 2) };
            let hi = unsafe { *ptr.add(idx * 2 + 1) };
            let unit = u16::from_le_bytes([lo, hi]);
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        String::from_utf16_lossy(&units).trim().to_owned()
    } else {
        let mut bytes = Vec::new();
        for idx in 0..1024usize {
            let b = unsafe { *ptr.add(idx) };
            if b == 0 {
                break;
            }
            bytes.push(b);
        }
        String::from_utf8_lossy(&bytes).trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn efk_buffer_scramble_is_self_inverse() {
        let mut original = [0u8; UNIVERSE_CHANNELS];
        for (idx, b) in original.iter_mut().enumerate() {
            *b = ((idx * 17 + 33) % 256) as u8;
        }
        original[20] = 200;
        original[25] = 250;
        original[10] = 11;
        original[30] = 33;

        let mut encoded = original;
        encode_efk_dmx_buffer(&mut encoded);
        assert_eq!(encoded[10], 33);
        assert_eq!(encoded[30], 11);

        encode_efk_dmx_buffer(&mut encoded);
        assert_eq!(encoded, original);
    }

    #[test]
    fn decodes_utf16_and_utf8_efk_strings() {
        let utf16: Vec<u8> = "Xpress 512S\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let decoded16 = unsafe { read_efk_string(utf16.as_ptr()) };
        assert_eq!(decoded16, "Xpress 512S");

        if !cfg!(target_os = "windows") {
            let utf8 = b"Xpress 512S\0";
            let decoded8 = unsafe { read_efk_string(utf8.as_ptr()) };
            assert_eq!(decoded8, "Xpress 512S");
        }
    }

    #[test]
    fn probe_chauvet_xpress_does_not_panic() {
        let _ = probe_chauvet_xpress();
    }
}
