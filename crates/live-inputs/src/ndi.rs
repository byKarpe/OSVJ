//! Receptor NDI (Network Device Interface) con carga dinámica en runtime.
//!
//! No requiere el SDK propietario para compilar ni redistribuye DLLs privativas:
//! si el usuario tiene instalado *NDI Tools / NDI Runtime* en Windows, OSVJ
//! carga `Processing.NDI.Lib.x64.dll` dinámicamente para descubrir y recibir
//! señales NDI por red local en tiempo real.

#![allow(unsafe_code)]

use libloading::{Library, Symbol};
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Estado de disponibilidad del NDI Runtime en el sistema.
#[derive(Debug, Clone, Serialize)]
pub struct NdiRuntimeStatus {
    /// `true` si se encontró y cargó `Processing.NDI.Lib.x64.dll`.
    pub available: bool,
    /// Ruta de la DLL cargada (si existe).
    pub dll_path: Option<String>,
    /// Mensaje orientativo para el usuario.
    pub message: String,
}

/// Fuente NDI descubierta en la red local.
#[derive(Debug, Clone, Serialize)]
pub struct NdiSourceInfo {
    /// Nombre NDI completo (`EQUIPO (Fuente)`).
    pub name: String,
    /// Dirección URL / IP anunciada por el emisor.
    pub url: String,
}

#[repr(C)]
struct NdiSourceC {
    p_ndi_name: *const c_char,
    p_url_address: *const c_char,
}

#[repr(C)]
struct NdiFindCreateC {
    show_local_sources: bool,
    p_groups: *const c_char,
    p_extra_ips: *const c_char,
}

#[repr(C)]
struct NdiRecvCreateV3C {
    source_to_connect_to: NdiSourceC,
    color_format: c_int, // 1 = RGBA/BGRA, 3 = fastest (UYVY/BGRA) -> usamos 1 (RGBA_BGRA = 1)
    bandwidth: c_int,    // 100 = highest
    allow_video_fields: bool,
    p_ndi_recv_name: *const c_char,
}

#[repr(C)]
struct NdiVideoFrameV2C {
    xres: c_int,
    yres: c_int,
    fourcc: u32,
    frame_rate_n: c_int,
    frame_rate_d: c_int,
    picture_aspect_ratio: f32,
    frame_format_type: c_int,
    timecode: i64,
    p_data: *mut u8,
    line_stride_in_bytes: c_int,
    p_metadata: *const c_char,
    timestamp: i64,
}

type FnInit = unsafe extern "C" fn() -> bool;
type FnFindCreateV2 = unsafe extern "C" fn(*const NdiFindCreateC) -> *mut c_void;
type FnFindWait = unsafe extern "C" fn(*mut c_void, u32) -> bool;
type FnFindGetSources = unsafe extern "C" fn(*mut c_void, *mut u32) -> *const NdiSourceC;
type FnFindDestroy = unsafe extern "C" fn(*mut c_void);
type FnRecvCreateV3 = unsafe extern "C" fn(*const NdiRecvCreateV3C) -> *mut c_void;
type FnRecvDestroy = unsafe extern "C" fn(*mut c_void);
type FnRecvCaptureV2 = unsafe extern "C" fn(
    *mut c_void,
    *mut NdiVideoFrameV2C,
    *mut c_void,
    *mut c_void,
    u32,
) -> c_int;
type FnRecvFreeVideoV2 = unsafe extern "C" fn(*mut c_void, *const NdiVideoFrameV2C);

fn candidate_dll_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    #[cfg(windows)]
    {
        for env_var in [
            "NDI_RUNTIME_DIR_V6",
            "NDI_RUNTIME_DIR_V5",
            "NDI_RUNTIME_DIR_V4",
        ] {
            if let Ok(dir) = std::env::var(env_var) {
                paths.push(PathBuf::from(dir).join("Processing.NDI.Lib.x64.dll"));
            }
        }
        paths.push(PathBuf::from(
            r"C:\Program Files\NDI\NDI 6 Runtime\v6\Processing.NDI.Lib.x64.dll",
        ));
        paths.push(PathBuf::from(
            r"C:\Program Files\NDI\NDI 6 Tools\Runtime\Processing.NDI.Lib.x64.dll",
        ));
        paths.push(PathBuf::from(
            r"C:\Program Files\NDI\NDI 5 Runtime\v5\Processing.NDI.Lib.x64.dll",
        ));
        paths.push(PathBuf::from("Processing.NDI.Lib.x64.dll"));
    }
    #[cfg(target_os = "macos")]
    {
        paths.push(PathBuf::from(
            "/Library/NDI SDK for Apple/lib/macOS/libndi.dylib",
        ));
        paths.push(PathBuf::from("/usr/local/lib/libndi.dylib"));
        paths.push(PathBuf::from("libndi.dylib"));
    }
    #[cfg(target_os = "linux")]
    {
        for env_var in ["NDI_RUNTIME_DIR_V6", "NDI_RUNTIME_DIR_V5"] {
            if let Ok(dir) = std::env::var(env_var) {
                paths.push(PathBuf::from(&dir).join("libndi.so.6"));
                paths.push(PathBuf::from(&dir).join("libndi.so.5"));
                paths.push(PathBuf::from(&dir).join("libndi.so"));
            }
        }
        paths.push(PathBuf::from("/usr/local/lib/libndi.so.6"));
        paths.push(PathBuf::from("/usr/local/lib/libndi.so.5"));
        paths.push(PathBuf::from("/usr/local/lib/libndi.so"));
        paths.push(PathBuf::from("/usr/lib/libndi.so"));
        paths.push(PathBuf::from("libndi.so.6"));
        paths.push(PathBuf::from("libndi.so.5"));
        paths.push(PathBuf::from("libndi.so"));
    }
    paths
}

fn load_ndi_library() -> Option<(Library, PathBuf)> {
    for path in candidate_dll_paths() {
        // SAFETY: Carga dinámica opcional de la librería oficial de NDI Runtime instalada por el usuario.
        if let Ok(lib) = unsafe { Library::new(&path) } {
            let init_ok = unsafe {
                lib.get::<FnInit>(b"NDIlib_initialize\0")
                    .map(|f| f())
                    .unwrap_or(false)
            };
            if init_ok {
                return Some((lib, path));
            }
        }
    }
    None
}

struct ActiveNdiStream {
    stop: Arc<AtomicBool>,
    latest_frame: Arc<Mutex<Option<Vec<u8>>>>,
}

impl Drop for ActiveNdiStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Gestor de descubrimiento y recepción de fuentes NDI en red local.
#[derive(Default)]
pub struct NdiManager {
    streams: Mutex<HashMap<String, ActiveNdiStream>>,
}

impl NdiManager {
    /// Comprueba si el NDI Runtime está disponible en Windows.
    #[must_use]
    pub fn status(&self) -> NdiRuntimeStatus {
        if let Some((_lib, path)) = load_ndi_library() {
            NdiRuntimeStatus {
                available: true,
                dll_path: Some(path.display().to_string()),
                message: "NDI Runtime detectado y listo".to_owned(),
            }
        } else {
            NdiRuntimeStatus {
                available: false,
                dll_path: None,
                message: "Instala NDI Tools (gratis en ndi.video) para recibir fuentes NDI nativas en red".to_owned(),
            }
        }
    }

    /// Descubre emisores NDI activos en la red local durante `timeout_ms`.
    pub fn discover(&self, timeout_ms: u32) -> Result<Vec<NdiSourceInfo>, String> {
        let Some((lib, _)) = load_ndi_library() else {
            return Err("NDI Runtime no encontrado en este equipo".to_owned());
        };
        // SAFETY: Símbolos estándar de la ABI C de NDI v5/v6.
        unsafe {
            let create: Symbol<'_, FnFindCreateV2> = lib
                .get(b"NDIlib_find_create_v2\0")
                .map_err(|e| format!("NDI find_create_v2 no disponible: {e}"))?;
            let wait: Symbol<'_, FnFindWait> = lib
                .get(b"NDIlib_find_wait_for_sources\0")
                .map_err(|e| format!("NDI wait_for_sources no disponible: {e}"))?;
            let get_sources: Symbol<'_, FnFindGetSources> = lib
                .get(b"NDIlib_find_get_current_sources\0")
                .map_err(|e| format!("NDI get_current_sources no disponible: {e}"))?;
            let destroy: Symbol<'_, FnFindDestroy> = lib
                .get(b"NDIlib_find_destroy\0")
                .map_err(|e| format!("NDI find_destroy no disponible: {e}"))?;

            let cfg = NdiFindCreateC {
                show_local_sources: true,
                p_groups: ptr::null(),
                p_extra_ips: ptr::null(),
            };
            let finder = create(&cfg);
            if finder.is_null() {
                return Err("No se pudo iniciar el buscador NDI".to_owned());
            }
            let _ = wait(finder, timeout_ms.clamp(200, 3000));
            let mut count = 0u32;
            let raw_sources = get_sources(finder, &mut count);
            let mut out = Vec::new();
            if !raw_sources.is_null() {
                for i in 0..count as usize {
                    let item = &*raw_sources.add(i);
                    let name = if item.p_ndi_name.is_null() {
                        String::new()
                    } else {
                        CStr::from_ptr(item.p_ndi_name)
                            .to_string_lossy()
                            .into_owned()
                    };
                    let url = if item.p_url_address.is_null() {
                        String::new()
                    } else {
                        CStr::from_ptr(item.p_url_address)
                            .to_string_lossy()
                            .into_owned()
                    };
                    if !name.is_empty() {
                        out.push(NdiSourceInfo { name, url });
                    }
                }
            }
            destroy(finder);
            Ok(out)
        }
    }

    /// Conecta a una fuente NDI por nombre y comienza a recibir fotogramas en segundo plano.
    pub fn connect(&self, source_name: String) -> Result<(), String> {
        if source_name.trim().is_empty() {
            return Err("Nombre de fuente NDI vacío".to_owned());
        }
        if let Ok(map) = self.streams.lock()
            && map.contains_key(&source_name)
        {
            return Ok(());
        }
        let Some((lib, _)) = load_ndi_library() else {
            return Err("NDI Runtime no encontrado en este equipo".to_owned());
        };
        let stop = Arc::new(AtomicBool::new(false));
        let latest_frame: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));

        let t_stop = Arc::clone(&stop);
        let t_frame = Arc::clone(&latest_frame);
        let t_name = source_name.clone();

        let _ = thread::Builder::new()
            .name("osvj-ndi-recv".to_owned())
            .spawn(move || {
                let c_name = match CString::new(t_name.as_str()) {
                    Ok(c) => c,
                    Err(_) => return,
                };
                let c_recv_name = CString::new("OSVJ NDI Receiver").unwrap_or_default();
                // SAFETY: Llamadas estándar a NDIlib_recv_create_v3 / capture_v2 / free_video_v2.
                unsafe {
                    let Ok(recv_create) = lib.get::<FnRecvCreateV3>(b"NDIlib_recv_create_v3\0")
                    else {
                        return;
                    };
                    let Ok(recv_capture) = lib.get::<FnRecvCaptureV2>(b"NDIlib_recv_capture_v2\0")
                    else {
                        return;
                    };
                    let Ok(recv_free) =
                        lib.get::<FnRecvFreeVideoV2>(b"NDIlib_recv_free_video_v2\0")
                    else {
                        return;
                    };
                    let Ok(recv_destroy) = lib.get::<FnRecvDestroy>(b"NDIlib_recv_destroy\0")
                    else {
                        return;
                    };

                    let cfg = NdiRecvCreateV3C {
                        source_to_connect_to: NdiSourceC {
                            p_ndi_name: c_name.as_ptr(),
                            p_url_address: ptr::null(),
                        },
                        color_format: 1, // NDIlib_recv_color_format_RGBX_RGBA
                        bandwidth: 100,  // NDIlib_recv_bandwidth_highest
                        allow_video_fields: false,
                        p_ndi_recv_name: c_recv_name.as_ptr(),
                    };
                    let recv = recv_create(&cfg);
                    if recv.is_null() {
                        return;
                    }
                    let mut vframe = std::mem::zeroed::<NdiVideoFrameV2C>();
                    while !t_stop.load(Ordering::Relaxed) {
                        let kind =
                            recv_capture(recv, &mut vframe, ptr::null_mut(), ptr::null_mut(), 100);
                        // 1 == NDIlib_frame_type_video
                        if kind == 1
                            && !vframe.p_data.is_null()
                            && vframe.xres > 0
                            && vframe.yres > 0
                        {
                            let w = vframe.xres as u32;
                            let h = vframe.yres as u32;
                            let stride = vframe.line_stride_in_bytes.max(vframe.xres * 4) as usize;
                            let row_bytes = (w as usize) * 4;
                            let mut packet = Vec::with_capacity(12 + row_bytes * (h as usize));
                            packet.extend_from_slice(b"NDIG");
                            packet.extend_from_slice(&w.to_le_bytes());
                            packet.extend_from_slice(&h.to_le_bytes());
                            for y in 0..h as usize {
                                let row_ptr = vframe.p_data.add(y * stride);
                                let slice = std::slice::from_raw_parts(row_ptr, row_bytes);
                                packet.extend_from_slice(slice);
                            }
                            if let Ok(mut guard) = t_frame.lock() {
                                *guard = Some(packet);
                            }
                            recv_free(recv, &vframe);
                        } else if kind == 0 {
                            thread::sleep(Duration::from_millis(5));
                        }
                    }
                    recv_destroy(recv);
                }
            });

        if let Ok(mut map) = self.streams.lock() {
            map.insert(source_name, ActiveNdiStream { stop, latest_frame });
        }
        Ok(())
    }

    /// Desconecta una fuente NDI activa.
    pub fn disconnect(&self, source_name: &str) -> bool {
        self.streams
            .lock()
            .map(|mut m| m.remove(source_name).is_some())
            .unwrap_or(false)
    }

    /// Devuelve el último fotograma RGBA en paquete binario `NDIG` (`12B header + RGBA`).
    #[must_use]
    pub fn latest_frame(&self, source_name: &str) -> Option<Vec<u8>> {
        let map = self.streams.lock().ok()?;
        let stream = map.get(source_name)?;
        stream.latest_frame.lock().ok()?.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_does_not_panic_without_runtime() {
        let mgr = NdiManager::default();
        let st = mgr.status();
        assert!(!st.message.is_empty());
    }
}
