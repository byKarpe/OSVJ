//! Codificación DXV3 y contenenedor QuickTime para OpenSource VJ.
//!
//! # Responsabilidad
//!
//! Convertir fotogramas RGBA en paquetes DXV3 (texturas DXT1/DXT5) y
//! empaquetarlos en un `.mov` que pueda reproducir `ffmpeg` y, por tanto,
//! OSVJ. El decodificador DXV3 ya viene en el `ffmpeg` incluido; este crate
//! aporta la parte que `ffmpeg` no tiene: el codificador.
//!
//! # Reglas
//!
//! - Sin dependencias externas ni `unsafe`.
//! - El paquete sigue el formato que documenta el decodificador DXV de
//!   FFmpeg: cabecera de 12 bytes, textura DXT sin compresión intermedia.
//! - El contenedor es QuickTime mínimo con una pista de vídeo `DXD3`.

use rayon::prelude::*;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};

pub mod gpu_encode;
pub mod mov;
pub mod packet;

pub use gpu_encode::GpuDxtEncoder;
pub use mov::{MovVideo, Sample};
pub use packet::{CompressedFrame, DxtFormat, decode_packet};

/// Progreso en tiempo real de una conversión DXV3.
#[derive(Debug, Clone)]
pub struct ConvertProgress {
    /// Fotogramas codificados hasta el momento.
    pub frames: u64,
    /// Total estimado de fotogramas del vídeo (0 si no se pudo medir la duración).
    pub total_frames: u64,
    /// Porcentaje estimado (0.0 ..= 100.0).
    pub percent: f32,
    /// Velocidad de conversión en fotogramas por segundo.
    pub fps_speed: f32,
    /// Motor activo (`"GPU · ..."` o `"CPU"`).
    pub backend: String,
}

/// Resultado de una conversión.
#[derive(Debug, Clone)]
pub struct Summary {
    /// Fotogramas escritos.
    pub frames: u64,
    /// Ancho original del vídeo.
    pub width: u32,
    /// Alto original del vídeo.
    pub height: u32,
    /// Se usó DXT5 (alfa) en lugar de DXT1.
    pub dxt5: bool,
    /// Tamaño final del archivo.
    pub bytes: u64,
}

/// Cabecera DXV3 de 12 bytes.
///
/// El decodificador DXV de FFmpeg compara el primer entero con
/// `MKBETAG('D','X','T','1')` leyéndolo como entero *little endian*, así que los
/// cuatro bytes van en orden inverso al habitual: `1TXD` / `5TXD`. Es el mismo
/// orden que usan los archivos DXV3 reales y el que espera el `ffmpeg` incluido.
fn packet_header(size: usize, dxt5: bool) -> [u8; 12] {
    let mut header = [0u8; 12];
    let tag: &[u8; 4] = if dxt5 { b"5TXD" } else { b"1TXD" };
    header[..4].copy_from_slice(tag);
    // El decodificador resta 1: 4 se muestra como versión 3.0.
    header[4] = 4;
    header[5] = 0;
    // 1 = textura DXT en crudo, sin compresión intermedia.
    header[6] = 1;
    header[7] = 0;
    header[8..12].copy_from_slice(&(size as u32).to_le_bytes());
    header
}

/// Codifica un fotograma RGBA como paquete DXV3.
///
/// `rgba` debe tener `width * height * 4` bytes. El decodificador de FFmpeg
/// alinea el ancho a 16 píxeles y el alto a 4, así que las texturas se rellenan
/// de negro hasta esos múltiplos.
#[must_use]
pub fn encode_frame(rgba: &[u8], width: u32, height: u32, dxt5: bool) -> Vec<u8> {
    let w = width.max(1);
    let h = height.max(1);
    let aligned_w = w.div_ceil(16) * 16;
    let aligned_h = h.div_ceil(4) * 4;
    let blocks_x = aligned_w / 4;
    let rows = aligned_h / 4;
    let block_bytes = if dxt5 { 16usize } else { 8usize };
    let row_bytes = blocks_x as usize * block_bytes;
    let blocks_len = rows as usize * row_bytes;

    // Se reserva el paquete completo una sola vez. Cada fila de bloques DXT es
    // independiente, así que se rellena en paralelo en un pool acotado para no
    // saturar el 100% de la CPU durante conversiones en segundo plano.
    let mut packet = vec![0u8; 12 + blocks_len];
    packet[..12].copy_from_slice(&packet_header(blocks_len, dxt5));
    let mut encode_rows = || {
        packet[12..]
            .par_chunks_mut(row_bytes)
            .enumerate()
            .for_each(|(row, out_row)| {
                let by = row as u32 * 4;
                let mut color_block = [0u8; 8];
                let mut alpha_block = [0u8; 8];
                let mut cursor = 0usize;
                for column in 0..blocks_x {
                    let bx = column * 4;
                    if dxt5 {
                        encode_alpha_block(rgba, w, h, bx, by, &mut alpha_block);
                        out_row[cursor..cursor + 8].copy_from_slice(&alpha_block);
                        cursor += 8;
                    }
                    encode_color_block(rgba, w, h, bx, by, dxt5, &mut color_block);
                    out_row[cursor..cursor + 8].copy_from_slice(&color_block);
                    cursor += 8;
                }
            });
    };
    if let Some(pool) = encode_thread_pool() {
        pool.install(encode_rows);
    } else {
        encode_rows();
    }
    packet
}

/// Pool de hilos acotado para codificación DXT en segundo plano.
///
/// Evita que `rayon` global ocupe el 100% de los núcleos mientras el motor
/// reproduce vídeo o la interfaz responde en directo.
fn encode_thread_pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(background_threads() as usize)
            .thread_name(|index| format!("osvj-dxv-{index}"))
            .build()
            .ok()
    })
    .as_ref()
}

fn pixel(rgba: &[u8], width: u32, height: u32, x: u32, y: u32) -> [u8; 4] {
    if x >= width || y >= height {
        return [0, 0, 0, 255];
    }
    let o = ((y * width + x) * 4) as usize;
    if o + 3 < rgba.len() {
        [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]]
    } else {
        [0, 0, 0, 255]
    }
}

fn rgb565(color: [u8; 3]) -> u16 {
    ((u16::from(color[0]) >> 3) << 11)
        | ((u16::from(color[1]) >> 2) << 5)
        | (u16::from(color[2]) >> 3)
}

fn expand565(value: u16) -> [i32; 3] {
    let r = (value >> 11) & 0x1F;
    let g = (value >> 5) & 0x3F;
    let b = value & 0x1F;
    [
        (i32::from(r) * 255 / 31),
        (i32::from(g) * 255 / 63),
        (i32::from(b) * 255 / 31),
    ]
}

fn encode_color_block(
    rgba: &[u8],
    width: u32,
    height: u32,
    bx: u32,
    by: u32,
    premultiply: bool,
    out: &mut [u8; 8],
) {
    let mut colors = [[0u8; 4]; 16];
    let mut min = [255i32; 3];
    let mut max = [0i32; 3];
    for row in 0..4 {
        for col in 0..4 {
            let mut c = pixel(rgba, width, height, bx + col, by + row);
            if premultiply {
                // DXV3 guarda el color premultiplicado por el alfa (DXT4), igual
                // que Resolume; así el borde de un clip con transparencia no
                // arrastra el color del fondo.
                let a = i32::from(c[3]);
                for channel in c.iter_mut().take(3) {
                    *channel = ((i32::from(*channel) * a + 127) / 255) as u8;
                }
            }
            colors[(row * 4 + col) as usize] = c;
            for k in 0..3 {
                min[k] = min[k].min(i32::from(c[k]));
                max[k] = max[k].max(i32::from(c[k]));
            }
        }
    }

    let c0 = [max[0] as u8, max[1] as u8, max[2] as u8];
    let c1 = [min[0] as u8, min[1] as u8, min[2] as u8];
    let (lo, hi) = if u32::from(rgb565(c0)) >= u32::from(rgb565(c1)) {
        (rgb565(c1), rgb565(c0))
    } else {
        (rgb565(c0), rgb565(c1))
    };
    out[..2].copy_from_slice(&hi.to_le_bytes());
    out[2..4].copy_from_slice(&lo.to_le_bytes());

    let p0 = expand565(hi);
    let p1 = expand565(lo);
    let palette = [
        p0,
        p1,
        [
            (2 * p0[0] + p1[0]) / 3,
            (2 * p0[1] + p1[1]) / 3,
            (2 * p0[2] + p1[2]) / 3,
        ],
        [
            (p0[0] + 2 * p1[0]) / 3,
            (p0[1] + 2 * p1[1]) / 3,
            (p0[2] + 2 * p1[2]) / 3,
        ],
    ];

    let mut indices = 0u32;
    for (i, color) in colors.iter().enumerate() {
        let mut best = 0usize;
        let mut best_error = i32::MAX;
        for (index, candidate) in palette.iter().enumerate() {
            let dr = i32::from(color[0]) - candidate[0];
            let dg = i32::from(color[1]) - candidate[1];
            let db = i32::from(color[2]) - candidate[2];
            let error = dr * dr + dg * dg + db * db;
            if error < best_error {
                best_error = error;
                best = index;
            }
        }
        indices |= (best as u32) << (2 * i);
    }
    out[4..8].copy_from_slice(&indices.to_le_bytes());
}

fn encode_alpha_block(rgba: &[u8], width: u32, height: u32, bx: u32, by: u32, out: &mut [u8; 8]) {
    let mut alpha = [255u8; 16];
    let mut min = 255u8;
    let mut max = 0u8;
    for row in 0..4 {
        for col in 0..4 {
            let a = pixel(rgba, width, height, bx + col, by + row)[3];
            alpha[(row * 4 + col) as usize] = a;
            min = min.min(a);
            max = max.max(a);
        }
    }
    out[0] = max;
    out[1] = min;

    let palette: [i32; 8] = if max > min {
        let a0 = i32::from(max);
        let a1 = i32::from(min);
        [
            a0,
            a1,
            (6 * a0 + a1) / 7,
            (5 * a0 + 2 * a1) / 7,
            (4 * a0 + 3 * a1) / 7,
            (3 * a0 + 4 * a1) / 7,
            (2 * a0 + 5 * a1) / 7,
            (a0 + 6 * a1) / 7,
        ]
    } else {
        [i32::from(max), i32::from(min), 0, 0, 0, 0, 0, 0]
    };

    let mut bits = 0u64;
    for (i, value) in alpha.iter().enumerate() {
        let mut best = 0u64;
        let mut best_error = i32::MAX;
        for (index, candidate) in palette.iter().enumerate() {
            let error = (i32::from(*value) - candidate).abs();
            if error < best_error {
                best_error = error;
                best = index as u64;
            }
        }
        bits |= best << (3 * i);
    }
    out[2..8].copy_from_slice(&bits.to_le_bytes()[..6]);
}

// ---------------------------------------------------------------------------
// Contenedor QuickTime (.mov)
// ---------------------------------------------------------------------------

fn atom(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let size = 8 + payload.len();
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&(size as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

fn full_atom(kind: &[u8; 4], version_flags: u32, payload: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(4 + payload.len());
    body.extend_from_slice(&version_flags.to_be_bytes());
    body.extend_from_slice(payload);
    atom(kind, &body)
}

/// Escritor mínimo de QuickTime (`.mov`) para pistas DXV3.
///
/// Escribe cada paquete DXV tal cual y construye el `moov` al cerrar. Se usa
/// para el convertidor y para probar el reproductor nativo.
pub struct MovWriter {
    file: File,
    width: u32,
    height: u32,
    timescale: u32,
    sample_delta: u32,
    sizes: Vec<u32>,
    mdat_data_offset: u64,
}

impl MovWriter {
    /// Crea el archivo `.mov` y deja listo el `mdat`.
    pub fn create(path: &Path, width: u32, height: u32, fps: f32) -> Result<Self, String> {
        let mut file = File::create(path).map_err(|e| format!("no se pudo crear el .mov: {e}"))?;
        let mut ftyp_payload = Vec::with_capacity(12);
        ftyp_payload.extend_from_slice(b"qt  ");
        ftyp_payload.extend_from_slice(&0u32.to_be_bytes());
        ftyp_payload.extend_from_slice(b"qt  ");
        let ftyp = atom(b"ftyp", &ftyp_payload);
        file.write_all(&ftyp)
            .map_err(|e| format!("error escribiendo ftyp: {e}"))?;

        let mdat_data_offset = ftyp.len() as u64 + 8;
        // Reserva del átomo `mdat`: tamaño (se rellena al final) + tipo + datos.
        let mut mdat_head = [0u8; 8];
        mdat_head[4..8].copy_from_slice(b"mdat");
        file.write_all(&mdat_head)
            .map_err(|e| format!("error escribiendo mdat: {e}"))?;

        let timescale = 60_000u32;
        let sample_delta = ((60_000.0 / fps.clamp(1.0, 240.0)).round() as u32).max(1);
        Ok(Self {
            file,
            width: width.max(1),
            height: height.max(1),
            timescale,
            sample_delta,
            sizes: Vec::new(),
            mdat_data_offset,
        })
    }

    /// Añade un paquete DXV ya codificado.
    pub fn push(&mut self, packet: &[u8]) -> Result<(), String> {
        self.file
            .write_all(packet)
            .map_err(|e| format!("error escribiendo fotograma: {e}"))?;
        self.sizes.push(packet.len() as u32);
        Ok(())
    }

    /// Escribe el índice `moov` y devuelve el tamaño total del archivo.
    pub fn finish(mut self) -> Result<u64, String> {
        let payload: u64 = self.sizes.iter().map(|s| u64::from(*s)).sum();
        let mdat_size = 8 + payload;
        if mdat_size > u64::from(u32::MAX) {
            return Err("el vídeo DXV supera 4 GB; reduce la duración o la resolución".to_owned());
        }
        self.file
            .seek(SeekFrom::Start(self.mdat_data_offset - 8))
            .map_err(|e| format!("error buscando mdat: {e}"))?;
        self.file
            .write_all(&(mdat_size as u32).to_be_bytes())
            .map_err(|e| format!("error actualizando mdat: {e}"))?;
        self.file
            .seek(SeekFrom::End(0))
            .map_err(|e| format!("error buscando el final: {e}"))?;

        let moov = self.build_moov();
        self.file
            .write_all(&moov)
            .map_err(|e| format!("error escribiendo moov: {e}"))?;
        self.file
            .flush()
            .map_err(|e| format!("error cerrando el .mov: {e}"))?;
        let total = self
            .file
            .metadata()
            .map_err(|e| format!("error leyendo el tamaño: {e}"))?
            .len();
        Ok(total)
    }

    fn build_moov(&self) -> Vec<u8> {
        let frames = self.sizes.len() as u32;
        let duration = frames.saturating_mul(self.sample_delta);
        let mvhd = self.mvhd(duration);
        let tkhd = self.tkhd(duration);
        let mdhd = self.mdhd(duration);
        let hdlr = full_atom(
            b"hdlr",
            0,
            &[
                0, 0, 0, 0, // pre_defined
                b'v', b'i', b'd', b'e', // handler type
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // reserved
                b'V', b'i', b'd', b'e', b'o', b'H', b'a', b'n', b'd', b'l', b'e', b'r', 0,
            ],
        );
        let vmhd = full_atom(b"vmhd", 1, &[0, 0, 0, 0, 0, 0, 0, 0]);
        let url = full_atom(b"url ", 1, &[]);
        let mut dref_body = Vec::new();
        dref_body.extend_from_slice(&1u32.to_be_bytes());
        dref_body.extend_from_slice(&url);
        let dref = full_atom(b"dref", 0, &dref_body);
        let dinf = atom(b"dinf", &dref);

        let stsd = self.stsd();
        let stts = {
            let mut payload = Vec::new();
            payload.extend_from_slice(&1u32.to_be_bytes());
            payload.extend_from_slice(&frames.to_be_bytes());
            payload.extend_from_slice(&self.sample_delta.to_be_bytes());
            full_atom(b"stts", 0, &payload)
        };
        let stsc = {
            let mut payload = Vec::new();
            payload.extend_from_slice(&1u32.to_be_bytes());
            payload.extend_from_slice(&1u32.to_be_bytes());
            payload.extend_from_slice(&frames.to_be_bytes());
            payload.extend_from_slice(&1u32.to_be_bytes());
            full_atom(b"stsc", 0, &payload)
        };
        let stsz = {
            let mut payload = Vec::new();
            payload.extend_from_slice(&0u32.to_be_bytes());
            payload.extend_from_slice(&frames.to_be_bytes());
            for size in &self.sizes {
                payload.extend_from_slice(&size.to_be_bytes());
            }
            full_atom(b"stsz", 0, &payload)
        };
        let stco = {
            let mut payload = Vec::new();
            payload.extend_from_slice(&1u32.to_be_bytes());
            payload.extend_from_slice(&(self.mdat_data_offset as u32).to_be_bytes());
            full_atom(b"stco", 0, &payload)
        };
        let mut stbl_body = Vec::new();
        stbl_body.extend_from_slice(&stsd);
        stbl_body.extend_from_slice(&stts);
        stbl_body.extend_from_slice(&stsc);
        stbl_body.extend_from_slice(&stsz);
        stbl_body.extend_from_slice(&stco);
        let stbl = atom(b"stbl", &stbl_body);

        let mut minf_body = Vec::new();
        minf_body.extend_from_slice(&vmhd);
        minf_body.extend_from_slice(&dinf);
        minf_body.extend_from_slice(&stbl);
        let minf = atom(b"minf", &minf_body);

        let mut mdia_body = Vec::new();
        mdia_body.extend_from_slice(&mdhd);
        mdia_body.extend_from_slice(&hdlr);
        mdia_body.extend_from_slice(&minf);
        let mdia = atom(b"mdia", &mdia_body);

        let mut trak_body = Vec::new();
        trak_body.extend_from_slice(&tkhd);
        trak_body.extend_from_slice(&mdia);
        let trak = atom(b"trak", &trak_body);

        let mut moov_body = Vec::new();
        moov_body.extend_from_slice(&mvhd);
        moov_body.extend_from_slice(&trak);
        atom(b"moov", &moov_body)
    }

    fn mvhd(&self, duration: u32) -> Vec<u8> {
        let mut p = Vec::with_capacity(96);
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(&self.timescale.to_be_bytes());
        p.extend_from_slice(&duration.to_be_bytes());
        p.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        p.extend_from_slice(&0x0100u16.to_be_bytes());
        p.extend_from_slice(&[0u8; 2]);
        p.extend_from_slice(&[0u8; 8]);
        for value in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
            p.extend_from_slice(&value.to_be_bytes());
        }
        p.extend_from_slice(&[0u8; 24]);
        p.extend_from_slice(&2u32.to_be_bytes());
        full_atom(b"mvhd", 0, &p)
    }

    fn tkhd(&self, duration: u32) -> Vec<u8> {
        let mut p = Vec::with_capacity(80);
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(&1u32.to_be_bytes());
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(&duration.to_be_bytes());
        p.extend_from_slice(&[0u8; 8]);
        p.extend_from_slice(&0u16.to_be_bytes());
        p.extend_from_slice(&0u16.to_be_bytes());
        p.extend_from_slice(&0u16.to_be_bytes());
        p.extend_from_slice(&0u16.to_be_bytes());
        for value in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
            p.extend_from_slice(&value.to_be_bytes());
        }
        p.extend_from_slice(&(self.width << 16).to_be_bytes());
        p.extend_from_slice(&(self.height << 16).to_be_bytes());
        full_atom(b"tkhd", 7, &p)
    }

    fn mdhd(&self, duration: u32) -> Vec<u8> {
        let mut p = Vec::with_capacity(20);
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(&self.timescale.to_be_bytes());
        p.extend_from_slice(&duration.to_be_bytes());
        p.extend_from_slice(&0x55C4u16.to_be_bytes());
        p.extend_from_slice(&0u16.to_be_bytes());
        full_atom(b"mdhd", 0, &p)
    }

    fn stsd(&self) -> Vec<u8> {
        let mut entry = Vec::with_capacity(78);
        entry.extend_from_slice(&[0u8; 6]);
        entry.extend_from_slice(&1u16.to_be_bytes());
        entry.extend_from_slice(&[0u8; 16]);
        entry.extend_from_slice(&(self.width as u16).to_be_bytes());
        entry.extend_from_slice(&(self.height as u16).to_be_bytes());
        entry.extend_from_slice(&0x0048_0000u32.to_be_bytes());
        entry.extend_from_slice(&0x0048_0000u32.to_be_bytes());
        entry.extend_from_slice(&0u32.to_be_bytes());
        entry.extend_from_slice(&1u16.to_be_bytes());
        let mut compressor = [0u8; 32];
        compressor[0] = 12;
        compressor[1..12].copy_from_slice(b"DXV3 codec\0");
        entry.extend_from_slice(&compressor);
        entry.extend_from_slice(&24u16.to_be_bytes());
        entry.extend_from_slice(&u16::MAX.to_be_bytes());
        let sample_entry = atom(b"DXD3", &entry);

        let mut p = Vec::new();
        p.extend_from_slice(&1u32.to_be_bytes());
        p.extend_from_slice(&sample_entry);
        full_atom(b"stsd", 0, &p)
    }
}

/// Comprueba si un fotograma RGBA contiene transparencia real.
#[must_use]
pub fn has_alpha(rgba: &[u8]) -> bool {
    rgba.chunks_exact(4).any(|p| p[3] < 250)
}

fn probe_info(ffmpeg: &Path, input: &Path) -> Result<(u32, u32, Option<f32>, Option<f32>), String> {
    let output = background_command(ffmpeg)
        .arg("-hide_banner")
        .arg("-nostdin")
        .arg("-i")
        .arg(input)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("no se pudo ejecutar ffmpeg: {e}"))?;
    let text = String::from_utf8_lossy(&output.stderr);
    let mut duration_secs: Option<f32> = None;
    for line in text.lines() {
        if duration_secs.is_none()
            && let Some(pos) = line.find("Duration:")
        {
            let rest = line[pos + "Duration:".len()..].trim();
            if let Some(hms) = rest.split(',').next() {
                duration_secs = parse_duration_hms(hms.trim());
            }
        }
    }
    for line in text.lines() {
        if !line.contains("Video:") {
            continue;
        }
        let fps = parse_fps(line);
        for token in line.split(|c: char| !c.is_ascii_digit() && c != 'x') {
            let Some((w, h)) = token.split_once('x') else {
                continue;
            };
            let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) else {
                continue;
            };
            if w >= 16 && h >= 16 && w <= 16_384 && h <= 16_384 {
                return Ok((w, h, fps, duration_secs));
            }
        }
    }
    Err("no se pudo leer el tamaño del vídeo con ffmpeg".to_owned())
}

fn parse_duration_hms(hms: &str) -> Option<f32> {
    let mut parts = hms.split(':');
    let h: f32 = parts.next()?.trim().parse().ok()?;
    let m: f32 = parts.next()?.trim().parse().ok()?;
    let s: f32 = parts.next()?.trim().parse().ok()?;
    let total = h * 3600.0 + m * 60.0 + s;
    (total > 0.01 && total.is_finite()).then_some(total)
}

/// Lee la tasa de fotogramas de una línea de `ffmpeg -i` (`30 fps`, `29.97 fps`).
fn parse_fps(line: &str) -> Option<f32> {
    let words: Vec<&str> = line.split_whitespace().collect();
    for (index, word) in words.iter().enumerate() {
        if *word != "fps," && *word != "fps" {
            continue;
        }
        let previous = words.get(index.checked_sub(1)?)?;
        let value: f32 = previous.parse().ok()?;
        if (1.0..=240.0).contains(&value) {
            return Some(value);
        }
    }
    None
}

/// Convierte un vídeo a DXV3 (`.mov`).
///
/// `dxt5` conserva el canal alfa. `cancel` permite abortar desde la interfaz.
pub fn convert(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    fps: f32,
    dxt5: bool,
    cancel: &AtomicBool,
    progress: impl FnMut(u64),
) -> Result<Summary, String> {
    convert_resized(ffmpeg, input, output, fps, dxt5, None, cancel, progress)
}

/// Ajusta un tamaño de origen a una caja máxima conservando la proporción.
#[must_use]
pub fn fit_size(width: u32, height: u32, target: Option<(u32, u32)>) -> (u32, u32) {
    let (width, height) = (width.max(2), height.max(2));
    let Some((max_w, max_h)) = target else {
        return (width & !1, height & !1);
    };
    let scale = (max_w as f32 / width as f32)
        .min(max_h as f32 / height as f32)
        .min(1.0);
    let out_w = ((width as f32 * scale).round() as u32).max(2) & !1;
    let out_h = ((height as f32 * scale).round() as u32).max(2) & !1;
    (out_w, out_h)
}

/// Hilos para una conversión en segundo plano (la mitad de los del equipo).
///
/// Evita que ffmpeg acapare todos los núcleos mientras el usuario prepara la
/// sesión; deja margen para la interfaz, el audio y el propio sistema.
fn background_threads() -> u32 {
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get() as u32);
    (cores / 2).clamp(2, 8)
}

/// Lanzador de `ffmpeg` para trabajos de fondo.
///
/// En Windows oculta la ventana de consola (`CREATE_NO_WINDOW`) y arranca con
/// prioridad baja (`BELOW_NORMAL_PRIORITY_CLASS`) para no competir con la
/// interfaz ni con el audio en directo.
fn background_command(ffmpeg: &Path) -> std::process::Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW (0x0800_0000) | BELOW_NORMAL_PRIORITY_CLASS (0x0000_4000)
        command.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    command
}

/// Convierte un vídeo a DXV3, opcionalmente reescalándolo a una caja máxima.
///
/// `target` evita decodificar 4K en directo: el archivo final se ajusta a esa
/// caja sin ampliar el original.
#[allow(clippy::too_many_arguments)]
pub fn convert_resized(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    fps: f32,
    dxt5: bool,
    target: Option<(u32, u32)>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<Summary, String> {
    convert_resized_with_progress(ffmpeg, input, output, fps, dxt5, target, cancel, |p| {
        progress(p.frames);
    })
}

/// Convierte un vídeo a DXV3 usando Compute Shader GPU (`wgpu`) cuando hay GPU disponible,
/// decodificación por hardware (`-hwaccel auto`) y pipeline paralelo lector/codificador,
/// reportando progreso exacto (`%`, velocidad `fps`, y motor GPU/CPU).
#[allow(clippy::too_many_arguments)]
pub fn convert_resized_with_progress(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    fps: f32,
    dxt5: bool,
    target: Option<(u32, u32)>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(ConvertProgress),
) -> Result<Summary, String> {
    if !input.is_file() {
        return Err(format!("no existe el archivo: {}", input.display()));
    }
    let (source_w, source_h, source_fps, duration_secs) = probe_info(ffmpeg, input)?;
    let (width, height) = fit_size(source_w, source_h, target);
    let fps = source_fps
        .map_or(fps, |source| fps.min(source))
        .clamp(1.0, 240.0);
    let total_frames = duration_secs.map_or(0, |d| (d * fps).round().max(1.0) as u64);
    let fps_text = format!("{fps:.3}");
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("no se pudo crear la carpeta: {e}"))?;
    }
    let mut writer = MovWriter::create(output, width, height, fps)?;

    let mut gpu_encoder = GpuDxtEncoder::try_new();
    let backend_label = match &gpu_encoder {
        Some(gpu) => format!("GPU · {}", gpu.adapter_name()),
        None => "CPU paralelo".to_owned(),
    };
    log::info!("DXV3 convert: {width}×{height} @ {fps:.2} fps · motor: {backend_label}");

    let filter = if width == source_w && height == source_h {
        format!("fps={fps_text}")
    } else {
        format!("fps={fps_text},scale={width}:{height}:flags=bilinear")
    };
    let threads = background_threads();
    let mut child = background_command(ffmpeg)
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin")
        .arg("-hwaccel")
        .arg("auto")
        .arg("-threads")
        .arg(threads.to_string())
        .arg("-filter_threads")
        .arg(threads.to_string())
        .arg("-i")
        .arg(input)
        .arg("-map")
        .arg("0:v:0")
        .arg("-an")
        .arg("-vf")
        .arg(filter)
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("no se pudo iniciar ffmpeg: {e}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "ffmpeg no devolvió salida".to_owned())?;
    let frame_len = (width * height * 4) as usize;

    // Pipeline paralelo: un hilo lee fotogramas RGBA de FFmpeg (con buffer de 4 MB y reciclaje)
    // mientras este hilo comprime en GPU y escribe en disco.
    let (frame_tx, frame_rx) = std::sync::mpsc::sync_channel::<Result<Vec<u8>, String>>(4);
    let (recycle_tx, recycle_rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(4);
    for _ in 0..4 {
        let _ = recycle_tx.try_send(vec![0u8; frame_len]);
    }
    let reader_handle = std::thread::Builder::new()
        .name("osvj-dxv-reader".to_owned())
        .spawn(move || {
            let mut reader = std::io::BufReader::with_capacity(4 * 1024 * 1024, stdout);
            loop {
                let mut buf = recycle_rx
                    .try_recv()
                    .unwrap_or_else(|_| vec![0u8; frame_len]);
                if buf.len() != frame_len {
                    buf.resize(frame_len, 0);
                }
                match reader.read_exact(&mut buf) {
                    Ok(()) => {
                        if frame_tx.send(Ok(buf)).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                    Err(e) => {
                        let _ = frame_tx.send(Err(format!("error leyendo de ffmpeg: {e}")));
                        break;
                    }
                }
            }
        })
        .map_err(|e| format!("no se pudo crear hilo lector DXV3: {e}"))?;

    let started = std::time::Instant::now();
    let mut frames = 0u64;
    let mut alpha_seen = false;

    for incoming in frame_rx {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = reader_handle.join();
            let _ = std::fs::remove_file(output);
            return Err("conversión cancelada".to_owned());
        }
        let buffer = match incoming {
            Ok(b) => b,
            Err(err) => {
                let _ = child.kill();
                let _ = reader_handle.join();
                let _ = std::fs::remove_file(output);
                return Err(err);
            }
        };
        if dxt5 && !alpha_seen && has_alpha(&buffer) {
            alpha_seen = true;
        }
        let packet = match &mut gpu_encoder {
            Some(gpu) => match gpu.encode_frame(&buffer, width, height, dxt5) {
                Ok(pkt) => pkt,
                Err(_) => {
                    // Fallback silencioso a CPU si la GPU falla en mitad de la conversión
                    gpu_encoder = None;
                    encode_frame(&buffer, width, height, dxt5)
                }
            },
            None => encode_frame(&buffer, width, height, dxt5),
        };
        let _ = recycle_tx.try_send(buffer);
        if let Err(err) = writer.push(&packet) {
            let _ = child.kill();
            let _ = reader_handle.join();
            let _ = std::fs::remove_file(output);
            return Err(err);
        }
        frames += 1;
        let elapsed = started.elapsed().as_secs_f32().max(0.001);
        let percent = if total_frames > 0 {
            ((frames as f32 / total_frames as f32) * 100.0).min(99.5)
        } else {
            0.0
        };
        progress(ConvertProgress {
            frames,
            total_frames,
            percent,
            fps_speed: frames as f32 / elapsed,
            backend: backend_label.clone(),
        });
    }
    let _ = reader_handle.join();

    let status = child
        .wait()
        .map_err(|e| format!("error esperando a ffmpeg: {e}"))?;
    if !status.success() {
        let mut stderr = String::new();
        if let Some(mut pipe) = child.stderr.take() {
            let _ = pipe.read_to_string(&mut stderr);
        }
        let detail = stderr.trim();
        let _ = std::fs::remove_file(output);
        return Err(if detail.is_empty() {
            "ffmpeg terminó con error".to_owned()
        } else {
            format!("ffmpeg: {detail}")
        });
    }
    if frames == 0 {
        let _ = std::fs::remove_file(output);
        return Err("el vídeo no produjo fotogramas".to_owned());
    }
    let bytes = match writer.finish() {
        Ok(bytes) => bytes,
        Err(err) => {
            let _ = std::fs::remove_file(output);
            return Err(err);
        }
    };
    if dxt5 && !alpha_seen {
        log::info!("DXV3: DXT5 solicitado, pero el vídeo no tenía transparencia");
    }
    Ok(Summary {
        frames,
        width,
        height,
        dxt5,
        bytes,
    })
}

/// Nombre de salida sugerido para un archivo de entrada.
#[must_use]
pub fn suggested_output(input: &Path) -> PathBuf {
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "clip".to_owned());
    input.with_file_name(format!("{stem}_dxv3.mov"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
        color.repeat((w * h) as usize)
    }

    #[test]
    fn packet_header_is_dxv3_raw() {
        let frame = solid(16, 8, [255, 0, 0, 255]);
        let packet = encode_frame(&frame, 16, 8, false);
        // FFmpeg lee el tag como entero LE comparado con `MKBETAG`.
        assert_eq!(&packet[..4], b"1TXD");
        assert_eq!(packet[4], 4);
        assert_eq!(packet[6], 1);
        let size = u32::from_le_bytes([packet[8], packet[9], packet[10], packet[11]]) as usize;
        assert_eq!(size, packet.len() - 12);
        // 16x8 DXT1 = 4x2 bloques de 8 bytes.
        assert_eq!(size, 64);
    }

    #[test]
    fn odd_width_is_padded_to_16() {
        // 20 px de ancho se alinean a 32 (8 bloques), 5 de alto a 8 (2 filas).
        let frame = solid(20, 5, [1, 2, 3, 255]);
        let packet = encode_frame(&frame, 20, 5, false);
        assert_eq!(packet.len() - 12, 8 * 2 * 8);
    }

    #[test]
    fn dxt5_packet_has_alpha_blocks() {
        let frame = solid(16, 8, [10, 20, 30, 128]);
        let packet = encode_frame(&frame, 16, 8, true);
        assert_eq!(&packet[..4], b"5TXD");
        assert_eq!(packet.len() - 12, 4 * 2 * 16);
    }

    #[test]
    fn detects_alpha() {
        assert!(has_alpha(&[0, 0, 0, 12]));
        assert!(!has_alpha(&[0, 0, 0, 255, 1, 2, 3, 255]));
    }

    #[test]
    fn suggested_name_replaces_extension() {
        assert_eq!(
            suggested_output(Path::new("C:/clips/loop.mp4")),
            PathBuf::from("C:/clips/loop_dxv3.mov")
        );
    }

    #[test]
    fn parses_source_fps() {
        let line = "Stream #0:0: Video: h264, yuv420p, 1920x1080, 30 fps, 30 tbr, 90k tbn";
        assert_eq!(parse_fps(line), Some(30.0));
        let line = "Stream #0:0: Video: prores, 1280x720, 29.97 fps, 29.97 tbr";
        let fps = parse_fps(line).expect("fps");
        assert!((fps - 29.97).abs() < 0.01);
        assert_eq!(parse_fps("sin tasa"), None);
    }

    #[test]
    fn background_threads_leave_headroom() {
        let threads = background_threads();
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get() as u32);
        assert!(
            (2..=8).contains(&threads),
            "hilos fuera de rango: {threads}"
        );
        assert!(threads >= 2, "deja al menos dos hilos: {threads}");
        assert!(
            threads <= cores,
            "pide {threads} hilos con {cores} disponibles"
        );
    }

    #[test]
    fn converts_a_real_video_end_to_end() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let ffmpeg = root.join("dist/ffmpeg/ffmpeg.exe");
        if !ffmpeg.is_file() {
            return;
        }
        let input = std::env::temp_dir().join(format!("osvj-conv-{}.mp4", std::process::id()));
        let output = std::env::temp_dir().join(format!("osvj-conv-{}.mov", std::process::id()));
        let made = background_command(&ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=160x96:rate=30",
                "-t",
                "0.5",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&input)
            .status();
        if !made.map(|status| status.success()).unwrap_or(false) {
            let _ = std::fs::remove_file(&input);
            return;
        }

        let cancel = AtomicBool::new(false);
        let summary = convert(&ffmpeg, &input, &output, 60.0, false, &cancel, |_| {})
            .expect("convertir a DXV3");
        assert!(summary.frames > 0);
        assert_eq!(summary.width, 160);
        assert_eq!(summary.height, 96);

        let video = MovVideo::open(&output).expect("abrir DXV3");
        assert!(video.is_dxv());
        let sample = video.samples[0];
        let mut packet = vec![0u8; sample.size as usize];
        let mut file = File::open(&output).expect("abrir archivo");
        file.seek(SeekFrom::Start(sample.offset)).expect("seek");
        file.read_exact(&mut packet).expect("leer paquete");
        let frame = decode_packet(&packet, video.width, video.height).expect("decodificar");
        assert_eq!((frame.width, frame.height), (160, 96));

        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&output);
    }
}
