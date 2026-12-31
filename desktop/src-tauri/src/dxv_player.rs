//! Reproductor DXV3 de baja latencia para entrega directa de bloques DXT a GPU (WebGL2).

use osvj_dxv::{DxtFormat, MovVideo, decode_packet};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

const MAX_OPEN_SESSIONS: usize = 16;

struct OpenDxv {
    file: File,
    video: MovVideo,
    last_used: Instant,
}

/// Caché de sesiones DXV3 abiertas para lectura O(1) de fotogramas.
#[derive(Default)]
pub struct DxvPlayerState {
    sessions: Mutex<HashMap<PathBuf, OpenDxv>>,
}

/// Metadatos de un archivo DXV3 listo para reproducción en GPU.
#[derive(Debug, Clone, Serialize)]
pub struct DxvProbeDto {
    pub is_dxv: bool,
    pub resolved_path: String,
    pub width: u32,
    pub height: u32,
    pub frames: usize,
    pub fps: f32,
    pub duration_secs: f32,
}

impl DxvPlayerState {
    fn open_or_get<'a>(
        sessions: &'a mut HashMap<PathBuf, OpenDxv>,
        path: &Path,
    ) -> Result<&'a mut OpenDxv, String> {
        if !sessions.contains_key(path) {
            if sessions.len() >= MAX_OPEN_SESSIONS
                && let Some(oldest) = sessions
                    .iter()
                    .min_by_key(|(_, s)| s.last_used)
                    .map(|(k, _)| k.clone())
            {
                sessions.remove(&oldest);
            }
            let video = MovVideo::open(path)?;
            if !video.is_dxv() {
                return Err("El archivo no es DXV3".to_owned());
            }
            let file = File::open(path).map_err(|e| format!("no se pudo abrir DXV3: {e}"))?;
            sessions.insert(
                path.to_path_buf(),
                OpenDxv {
                    file,
                    video,
                    last_used: Instant::now(),
                },
            );
        }
        let entry = sessions
            .get_mut(path)
            .ok_or_else(|| "Sesión DXV3 no disponible".to_owned())?;
        entry.last_used = Instant::now();
        Ok(entry)
    }

    /// Inspecciona un archivo DXV3 y devuelve sus metadatos para el reproductor GPU.
    pub fn probe(&self, path: &Path) -> Result<DxvProbeDto, String> {
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| "Caché DXV3 bloqueada".to_owned())?;
        let entry = Self::open_or_get(&mut sessions, path)?;
        Ok(DxvProbeDto {
            is_dxv: true,
            resolved_path: path.display().to_string(),
            width: entry.video.width,
            height: entry.video.height,
            frames: entry.video.samples.len(),
            fps: entry.video.fps(),
            duration_secs: entry.video.duration_secs(),
        })
    }

    /// Lee y empaqueta un fotograma DXV3 en formato binario `DXVG` (cabecera 24B + datos).
    ///
    /// Cabecera little-endian de 24 bytes:
    /// - `0..4`: `"DXVG"`
    /// - `4..8`: formato (`1` = BC1/DXT1, `3` = BC3/DXT5, `4` = RGBA fallback)
    /// - `8..12`: `width`
    /// - `12..16`: `height`
    /// - `16..20`: `texture_width`
    /// - `20..24`: `texture_height`
    /// - `24..`: bloques DXT crudos (o RGBA si `force_rgba` es `true`)
    pub fn read_gpu_frame(
        &self,
        path: &Path,
        frame_index: usize,
        force_rgba: bool,
    ) -> Result<Vec<u8>, String> {
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| "Caché DXV3 bloqueada".to_owned())?;
        let entry = Self::open_or_get(&mut sessions, path)?;
        let count = entry.video.samples.len();
        if count == 0 {
            return Err("El archivo DXV3 no tiene fotogramas".to_owned());
        }
        let idx = frame_index % count;
        let raw = entry.video.read_sample(&mut entry.file, idx)?;
        let decoded = decode_packet(&raw, entry.video.width, entry.video.height)?;

        if force_rgba {
            let rgba = decoded.to_rgba();
            let mut out = Vec::with_capacity(24 + rgba.len());
            out.extend_from_slice(b"DXVG");
            out.extend_from_slice(&4u32.to_le_bytes());
            out.extend_from_slice(&decoded.width.to_le_bytes());
            out.extend_from_slice(&decoded.height.to_le_bytes());
            out.extend_from_slice(&decoded.width.to_le_bytes());
            out.extend_from_slice(&decoded.height.to_le_bytes());
            out.extend_from_slice(&rgba);
            return Ok(out);
        }

        let fmt_code: u32 = match decoded.format {
            DxtFormat::Bc1 => 1,
            DxtFormat::Bc3 => 3,
        };
        let mut out = Vec::with_capacity(24 + decoded.data.len());
        out.extend_from_slice(b"DXVG");
        out.extend_from_slice(&fmt_code.to_le_bytes());
        out.extend_from_slice(&decoded.width.to_le_bytes());
        out.extend_from_slice(&decoded.height.to_le_bytes());
        out.extend_from_slice(&decoded.texture_width.to_le_bytes());
        out.extend_from_slice(&decoded.texture_height.to_le_bytes());
        out.extend_from_slice(&decoded.data);
        Ok(out)
    }
}
