//! Lector mínimo de QuickTime (`.mov`) para reproducir DXV3 sin `ffmpeg`.
//!
//! Solo se soporta lo que necesita una pista de vídeo DXV: átomos `moov`,
//! `trak`, `mdia`, `minf` y `stbl` con `stsd`, `stts`, `stsz`, `stsc` y
//! `stco`/`co64`. Es deliberadamente pequeño y sin dependencias.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Muestra (fotograma) dentro del archivo.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// Desplazamiento absoluto del paquete en el archivo.
    pub offset: u64,
    /// Longitud del paquete en bytes.
    pub size: u32,
    /// Duración en unidades de la escala de tiempo de la pista.
    pub duration: u32,
}

/// Pista de vídeo DXV lista para reproducir.
#[derive(Debug, Clone)]
pub struct MovVideo {
    /// Cuatro caracteres del códec (`DXD3`, `DXV3`, …).
    pub codec: [u8; 4],
    /// Ancho visible del vídeo.
    pub width: u32,
    /// Alto visible del vídeo.
    pub height: u32,
    /// Unidades por segundo de la pista.
    pub timescale: u32,
    /// Fotogramas en orden de presentación.
    pub samples: Vec<Sample>,
}

impl MovVideo {
    /// Abre y valida la pista de vídeo de un `.mov`.
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| format!("no se pudo abrir el .mov: {e}"))?;
        let file_len = file
            .seek(SeekFrom::End(0))
            .map_err(|e| format!("no se pudo medir el .mov: {e}"))?;
        let moov = read_moov(&mut file, file_len)?;
        let video = parse_moov(&moov, file_len)?;
        log::info!(
            "DXV: {}×{} · {} fotogramas · códec {}",
            video.width,
            video.height,
            video.samples.len(),
            String::from_utf8_lossy(&video.codec)
        );
        Ok(video)
    }

    /// Indica si el códec es DXV.
    #[must_use]
    pub fn is_dxv(&self) -> bool {
        matches!(&self.codec, b"DXD3" | b"DXV3" | b"dxv3")
    }

    /// Duración total del vídeo en segundos.
    #[must_use]
    pub fn duration_secs(&self) -> f32 {
        if self.timescale == 0 || self.samples.is_empty() {
            return 0.0;
        }
        let total: u64 = self.samples.iter().map(|s| u64::from(s.duration)).sum();
        total as f32 / self.timescale as f32
    }

    /// Velocidad nominal en fotogramas por segundo.
    #[must_use]
    pub fn fps(&self) -> f32 {
        let dur = self.duration_secs();
        if dur <= 0.0001 || self.samples.is_empty() {
            return 30.0;
        }
        (self.samples.len() as f32 / dur).clamp(1.0, 240.0)
    }

    /// Lee los bytes comprimidos del fotograma `index` desde el archivo ya abierto.
    pub fn read_sample(&self, file: &mut File, index: usize) -> Result<Vec<u8>, String> {
        let Some(sample) = self.samples.get(index) else {
            return Err(format!("fotograma {index} fuera de rango"));
        };
        if sample.size == 0 || sample.size > 64 * 1024 * 1024 {
            return Err("tamaño de fotograma DXV inválido".to_owned());
        }
        file.seek(SeekFrom::Start(sample.offset))
            .map_err(|e| format!("error posicionando en fotograma {index}: {e}"))?;
        let mut buf = vec![0u8; sample.size as usize];
        file.read_exact(&mut buf)
            .map_err(|e| format!("error leyendo fotograma {index}: {e}"))?;
        Ok(buf)
    }
}

/// Lee el átomo `moov` completo (suele estar al final del archivo).
fn read_moov(file: &mut File, file_len: u64) -> Result<Vec<u8>, String> {
    let mut position = 0u64;
    while position + 8 <= file_len {
        file.seek(SeekFrom::Start(position))
            .map_err(|e| format!("error buscando átomo: {e}"))?;
        let mut head = [0u8; 16];
        file.read_exact(&mut head[..8])
            .map_err(|e| format!("error leyendo átomo: {e}"))?;
        let mut size = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
        let kind = [head[4], head[5], head[6], head[7]];
        let mut header = 8u64;
        if size == 1 {
            file.read_exact(&mut head[8..16])
                .map_err(|e| format!("error leyendo tamaño de átomo: {e}"))?;
            size = u64::from_be_bytes([
                head[8], head[9], head[10], head[11], head[12], head[13], head[14], head[15],
            ]);
            header = 16;
        } else if size == 0 {
            size = file_len - position;
        }
        if size < header || position.saturating_add(size) > file_len {
            return Err("átomo QuickTime inválido".to_owned());
        }
        if &kind == b"moov" {
            let payload = (size - header) as usize;
            let mut data = vec![0u8; payload];
            file.read_exact(&mut data)
                .map_err(|e| format!("error leyendo moov: {e}"))?;
            return Ok(data);
        }
        position += size;
    }
    Err("el .mov no contiene un átomo moov".to_owned())
}

#[derive(Debug, Clone, Copy)]
struct Atom {
    kind: [u8; 4],
    payload: usize,
    end: usize,
}

fn atoms(data: &[u8], start: usize, end: usize) -> Result<Vec<Atom>, String> {
    let end = end.min(data.len());
    let mut out = Vec::new();
    let mut position = start;
    while position + 8 <= end {
        let size32 = u32::from_be_bytes([
            data[position],
            data[position + 1],
            data[position + 2],
            data[position + 3],
        ]);
        let kind = [
            data[position + 4],
            data[position + 5],
            data[position + 6],
            data[position + 7],
        ];
        let (size, header) = if size32 == 1 {
            if position + 16 > end {
                return Err("átomo truncado".to_owned());
            }
            let size = u64::from_be_bytes([
                data[position + 8],
                data[position + 9],
                data[position + 10],
                data[position + 11],
                data[position + 12],
                data[position + 13],
                data[position + 14],
                data[position + 15],
            ]);
            (size, 16usize)
        } else if size32 == 0 {
            ((end - position) as u64, 8usize)
        } else {
            (u64::from(size32), 8usize)
        };
        if size < header as u64 || position + size as usize > end {
            return Err("átomo inválido".to_owned());
        }
        let payload = position + header;
        let atom_end = position + size as usize;
        out.push(Atom {
            kind,
            payload,
            end: atom_end,
        });
        position = atom_end;
    }
    Ok(out)
}

fn child(data: &[u8], parent: &Atom, kind: &[u8; 4]) -> Option<Atom> {
    atoms(data, parent.payload, parent.end)
        .ok()?
        .into_iter()
        .find(|atom| &atom.kind == kind)
}

fn children(data: &[u8], parent: &Atom, kind: &[u8; 4]) -> Vec<Atom> {
    atoms(data, parent.payload, parent.end)
        .map(|list| list.into_iter().filter(|atom| &atom.kind == kind).collect())
        .unwrap_or_default()
}

fn be16(data: &[u8], at: usize) -> Result<u16, String> {
    data.get(at..at + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or_else(|| "MOV truncado".to_owned())
}

fn be32(data: &[u8], at: usize) -> Result<u32, String> {
    data.get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "MOV truncado".to_owned())
}

fn be64(data: &[u8], at: usize) -> Result<u64, String> {
    data.get(at..at + 8)
        .map(|b| u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
        .ok_or_else(|| "MOV truncado".to_owned())
}

fn parse_moov(moov: &[u8], file_len: u64) -> Result<MovVideo, String> {
    let moov_atom = Atom {
        kind: *b"moov",
        payload: 0,
        end: moov.len(),
    };
    let tracks = children(moov, &moov_atom, b"trak");
    let track = tracks
        .iter()
        .find(|trak| is_video_track(moov, trak))
        .or_else(|| tracks.first())
        .ok_or_else(|| "el .mov no tiene pista de vídeo".to_owned())?;

    let mdia = child(moov, track, b"mdia").ok_or_else(|| "trak sin mdia".to_owned())?;
    let mdhd = child(moov, &mdia, b"mdhd").ok_or_else(|| "mdia sin mdhd".to_owned())?;
    let timescale = parse_timescale(moov, &mdhd)?;
    let minf = child(moov, &mdia, b"minf").ok_or_else(|| "mdia sin minf".to_owned())?;
    let stbl = child(moov, &minf, b"stbl").ok_or_else(|| "minf sin stbl".to_owned())?;

    let stsd = child(moov, &stbl, b"stsd").ok_or_else(|| "stbl sin stsd".to_owned())?;
    let (codec, width, height) = parse_stsd(moov, &stsd)?;

    let stsz = child(moov, &stbl, b"stsz").ok_or_else(|| "stbl sin stsz".to_owned())?;
    let sizes = parse_sizes(moov, &stsz)?;
    let stts = child(moov, &stbl, b"stts").ok_or_else(|| "stbl sin stts".to_owned())?;
    let durations = parse_durations(moov, &stts, sizes.len())?;
    let stsc = child(moov, &stbl, b"stsc").ok_or_else(|| "stbl sin stsc".to_owned())?;
    let chunks = parse_stsc(moov, &stsc)?;
    let stco = child(moov, &stbl, b"stco");
    let co64 = child(moov, &stbl, b"co64");
    let offsets = if let Some(atom) = stco {
        parse_chunk_offsets32(moov, &atom)?
    } else if let Some(atom) = co64 {
        parse_chunk_offsets64(moov, &atom)?
    } else {
        return Err("stbl sin stco/co64".to_owned());
    };

    let mut samples = Vec::with_capacity(sizes.len());
    let mut index = 0usize;
    for (chunk_index, chunk_offset) in offsets.iter().enumerate() {
        let per_chunk = samples_per_chunk(&chunks, chunk_index as u32 + 1);
        let mut cursor = *chunk_offset;
        for _ in 0..per_chunk {
            if index >= sizes.len() {
                break;
            }
            let size = sizes[index];
            let duration = durations.get(index).copied().unwrap_or(1).max(1);
            if cursor.saturating_add(u64::from(size)) > file_len {
                return Err("muestra fuera del archivo .mov".to_owned());
            }
            samples.push(Sample {
                offset: cursor,
                size,
                duration,
            });
            cursor += u64::from(size);
            index += 1;
        }
        if index >= sizes.len() {
            break;
        }
    }
    if samples.is_empty() {
        return Err("la pista de vídeo no tiene muestras".to_owned());
    }

    Ok(MovVideo {
        codec,
        width,
        height,
        timescale: timescale.max(1),
        samples,
    })
}

fn is_video_track(data: &[u8], trak: &Atom) -> bool {
    let Some(mdia) = child(data, trak, b"mdia") else {
        return false;
    };
    let Some(hdlr) = child(data, &mdia, b"hdlr") else {
        return false;
    };
    let at = hdlr.payload + 8;
    data.get(at..at + 4).is_some_and(|kind| kind == b"vide")
}

fn parse_timescale(data: &[u8], mdhd: &Atom) -> Result<u32, String> {
    let version = *data
        .get(mdhd.payload)
        .ok_or_else(|| "mdhd truncado".to_owned())?;
    let at = if version == 1 {
        mdhd.payload + 20
    } else {
        mdhd.payload + 12
    };
    be32(data, at)
}

fn parse_stsd(data: &[u8], stsd: &Atom) -> Result<([u8; 4], u32, u32), String> {
    let entry = stsd.payload + 8;
    let size = be32(data, entry)? as usize;
    if size < 36 || entry + size > stsd.end {
        return Err("entrada stsd inválida".to_owned());
    }
    let codec = [
        data[entry + 4],
        data[entry + 5],
        data[entry + 6],
        data[entry + 7],
    ];
    // 6 reservados + 2 referencia + 16 predefinidos + ancho + alto.
    let width = u32::from(be16(data, entry + 32)?);
    let height = u32::from(be16(data, entry + 34)?);
    if width == 0 || height == 0 {
        return Err("stsd sin dimensiones".to_owned());
    }
    Ok((codec, width, height))
}

fn parse_sizes(data: &[u8], stsz: &Atom) -> Result<Vec<u32>, String> {
    let default_size = be32(data, stsz.payload + 4)?;
    let count = be32(data, stsz.payload + 8)? as usize;
    if count > 10_000_000 {
        return Err("stsz con demasiadas muestras".to_owned());
    }
    let mut sizes = Vec::with_capacity(count);
    if default_size == 0 {
        let mut at = stsz.payload + 12;
        for _ in 0..count {
            sizes.push(be32(data, at)?);
            at += 4;
        }
    } else {
        sizes.resize(count, default_size);
    }
    Ok(sizes)
}

fn parse_durations(data: &[u8], stts: &Atom, count: usize) -> Result<Vec<u32>, String> {
    let entries = be32(data, stts.payload + 4)? as usize;
    if entries > 10_000_000 {
        return Err("stts con demasiadas entradas".to_owned());
    }
    let mut durations = Vec::with_capacity(count);
    let mut at = stts.payload + 8;
    for _ in 0..entries {
        let repeats = be32(data, at)? as usize;
        let delta = be32(data, at + 4)?;
        at += 8;
        for _ in 0..repeats {
            if durations.len() >= count {
                break;
            }
            durations.push(delta);
        }
        if durations.len() >= count {
            break;
        }
    }
    if durations.len() < count {
        let last = durations.last().copied().unwrap_or(1);
        durations.resize(count, last);
    }
    Ok(durations)
}

#[derive(Debug, Clone, Copy)]
struct StscEntry {
    first_chunk: u32,
    samples_per_chunk: u32,
}

fn parse_stsc(data: &[u8], stsc: &Atom) -> Result<Vec<StscEntry>, String> {
    let entries = be32(data, stsc.payload + 4)? as usize;
    if entries > 1_000_000 {
        return Err("stsc con demasiadas entradas".to_owned());
    }
    let mut out = Vec::with_capacity(entries);
    let mut at = stsc.payload + 8;
    for _ in 0..entries {
        out.push(StscEntry {
            first_chunk: be32(data, at)?,
            samples_per_chunk: be32(data, at + 4)?,
        });
        at += 12;
    }
    out.sort_by_key(|entry| entry.first_chunk);
    Ok(out)
}

fn samples_per_chunk(entries: &[StscEntry], chunk: u32) -> u32 {
    let mut count = 1;
    for entry in entries {
        if entry.first_chunk <= chunk {
            count = entry.samples_per_chunk.max(1);
        } else {
            break;
        }
    }
    count
}

fn parse_chunk_offsets32(data: &[u8], stco: &Atom) -> Result<Vec<u64>, String> {
    let count = be32(data, stco.payload + 4)? as usize;
    let mut out = Vec::with_capacity(count);
    let mut at = stco.payload + 8;
    for _ in 0..count {
        out.push(u64::from(be32(data, at)?));
        at += 4;
    }
    Ok(out)
}

fn parse_chunk_offsets64(data: &[u8], co64: &Atom) -> Result<Vec<u64>, String> {
    let count = be32(data, co64.payload + 4)? as usize;
    let mut out = Vec::with_capacity(count);
    let mut at = co64.payload + 8;
    for _ in 0..count {
        out.push(be64(data, at)?);
        at += 8;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MovWriter, encode_frame};
    use std::path::PathBuf;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("osvj-mov-{name}-{}.mov", std::process::id()))
    }

    #[test]
    fn reads_samples_from_our_writer() {
        let path = temp_path("lector");
        let mut writer = MovWriter::create(&path, 32, 16, 30.0).expect("crear");
        for shade in [0u8, 128, 255] {
            let frame = vec![shade; 32 * 16 * 4];
            let packet = encode_frame(&frame, 32, 16, false);
            writer.push(&packet).expect("push");
        }
        let bytes = writer.finish().expect("finish");
        assert!(bytes > 0);

        let video = MovVideo::open(&path).expect("abrir");
        assert!(video.is_dxv());
        assert_eq!((video.width, video.height), (32, 16));
        assert_eq!(video.samples.len(), 3);
        assert_eq!(video.timescale, 60_000);
        let first = video.samples[0];
        assert!(first.size > 12);
        assert!(first.offset + u64::from(first.size) <= bytes);
        let mut file = File::open(&path).expect("reabrir");
        let raw = video.read_sample(&mut file, 1).expect("leer sample 1");
        let decoded = crate::decode_packet(&raw, video.width, video.height).expect("decodificar");
        assert_eq!(decoded.format, crate::DxtFormat::Bc1);
        assert_eq!((decoded.width, decoded.height), (32, 16));
        assert!((video.fps() - 30.0).abs() < 0.5);
        let _ = std::fs::remove_file(path);
    }
}
