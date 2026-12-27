//! Decodificación de paquetes DXV3 a texturas DXT y a RGBA.
//!
//! Un paquete DXV3 contiene una textura DXT1 (8 bytes por bloque 4×4) o DXT5
//! (16 bytes por bloque). Resolume la comprime con un esquema intermedio
//! propio; este módulo lo deshace hasta dejar los bloques DXT tal cual, que es
//! justo lo que necesitan las texturas comprimidas de la GPU (`BC1`/`BC3`).
//!
//! La ruta RGBA es solo para grabación, mapeo de salidas y equipos sin soporte
//! de texturas comprimidas.

/// Formato de textura DXT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DxtFormat {
    /// DXT1/BC1: color opaco, 8 bytes por bloque.
    Bc1,
    /// DXT5/BC3: color con alfa, 16 bytes por bloque.
    Bc3,
}

impl DxtFormat {
    /// Bytes que ocupa un bloque 4×4.
    #[must_use]
    pub const fn block_bytes(self) -> usize {
        match self {
            Self::Bc1 => 8,
            Self::Bc3 => 16,
        }
    }
}

/// Fotograma DXV ya descomprimido a bloques DXT, listo para subir a la GPU.
#[derive(Debug, Clone)]
pub struct CompressedFrame {
    /// Formato de los bloques.
    pub format: DxtFormat,
    /// Ancho visible (puede no ser múltiplo de 4).
    pub width: u32,
    /// Alto visible (puede no ser múltiplo de 4).
    pub height: u32,
    /// Ancho de la textura, alineado a 16 como hace DXV.
    pub texture_width: u32,
    /// Alto de la textura, alineado a 4.
    pub texture_height: u32,
    /// Bloques DXT en orden de filas, sin relleno entre filas.
    pub data: Vec<u8>,
}

impl CompressedFrame {
    /// Convierte los bloques DXT a RGBA de tamaño visible.
    #[must_use]
    pub fn to_rgba(&self) -> Vec<u8> {
        let width = self.width.max(1);
        let height = self.height.max(1);
        let mut out = vec![0u8; (width as usize) * (height as usize) * 4];
        let blocks_x = (self.texture_width / 4) as usize;
        let block_bytes = self.format.block_bytes();
        for by in 0..(self.texture_height / 4) as usize {
            for bx in 0..blocks_x {
                let at = (by * blocks_x + bx) * block_bytes;
                let Some(block) = self.data.get(at..at + block_bytes) else {
                    continue;
                };
                let pixels = match self.format {
                    DxtFormat::Bc1 => decode_bc1(block),
                    DxtFormat::Bc3 => decode_bc3(block),
                };
                for row in 0..4 {
                    for col in 0..4 {
                        let x = bx as u32 * 4 + col as u32;
                        let y = by as u32 * 4 + row as u32;
                        if x >= width || y >= height {
                            continue;
                        }
                        let src = (row * 4 + col) * 4;
                        let dst = ((y * width + x) * 4) as usize;
                        out[dst..dst + 4].copy_from_slice(&pixels[src..src + 4]);
                        if self.format == DxtFormat::Bc3 {
                            // DXV3 guarda el color premultiplicado; se devuelve
                            // RGBA con alfa recto para la ruta de CPU.
                            let alpha = i32::from(out[dst + 3]);
                            if alpha > 0 {
                                for channel in 0..3 {
                                    let value = i32::from(out[dst + channel]) * 255 / alpha;
                                    out[dst + channel] = value.clamp(0, 255) as u8;
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Convierte el fotograma a una imagen RGBA con el tamaño indicado.
    ///
    /// Decodifica solo los bloques DXT que caen bajo cada píxel de salida en
    /// vez de generar primero la imagen a resolución completa: para una previa
    /// 480×270 a partir de un DXV 4K evita decodificar decenas de megapíxeles
    /// por fotograma.
    #[must_use]
    pub fn to_rgba_scaled(&self, width: u32, height: u32) -> Vec<u8> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        if width == self.width && height == self.height {
            return self.to_rgba();
        }
        let mut out = vec![0u8; (width as usize) * (height as usize) * 4];
        let sw = self.width.max(1) as f32;
        let sh = self.height.max(1) as f32;
        let blocks_x = (self.texture_width / 4) as usize;
        let block_bytes = self.format.block_bytes();
        let mut cached: Option<(usize, usize, [u8; 64])> = None;
        for y in 0..height {
            let sy = ((y as f32 + 0.5) / height as f32 * sh) as u32;
            let sy = sy.min(self.height.saturating_sub(1));
            let by = (sy / 4) as usize;
            for x in 0..width {
                let sx = ((x as f32 + 0.5) / width as f32 * sw) as u32;
                let sx = sx.min(self.width.saturating_sub(1));
                let bx = (sx / 4) as usize;
                let pixels = match cached {
                    Some((cbx, cby, pixels)) if cbx == bx && cby == by => pixels,
                    _ => {
                        let at = (by * blocks_x + bx) * block_bytes;
                        let Some(block) = self.data.get(at..at + block_bytes) else {
                            continue;
                        };
                        let pixels = match self.format {
                            DxtFormat::Bc1 => decode_bc1(block),
                            DxtFormat::Bc3 => decode_bc3(block),
                        };
                        cached = Some((bx, by, pixels));
                        pixels
                    }
                };
                let src = (((sy % 4) * 4 + (sx % 4)) * 4) as usize;
                let dst = ((y * width + x) * 4) as usize;
                out[dst..dst + 4].copy_from_slice(&pixels[src..src + 4]);
                if self.format == DxtFormat::Bc3 {
                    let alpha = i32::from(out[dst + 3]);
                    if alpha > 0 {
                        for channel in 0..3 {
                            let value = i32::from(out[dst + channel]) * 255 / alpha;
                            out[dst + channel] = value.clamp(0, 255) as u8;
                        }
                    }
                }
            }
        }
        out
    }
}

fn align(value: u32, multiple: u32) -> u32 {
    value.div_ceil(multiple).max(1) * multiple
}

fn le32(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn le16(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

/// Decodifica un paquete DXV3.
///
/// `width` y `height` son las dimensiones visibles que declara el contenedor.
pub fn decode_packet(packet: &[u8], width: u32, height: u32) -> Result<CompressedFrame, String> {
    if packet.len() < 12 || width == 0 || height == 0 {
        return Err("paquete DXV vacío".to_owned());
    }
    let tag = u32::from_le_bytes([packet[0], packet[1], packet[2], packet[3]]);
    let format = if tag == u32::from_be_bytes(*b"DXT1") {
        DxtFormat::Bc1
    } else if tag == u32::from_be_bytes(*b"DXT5") {
        DxtFormat::Bc3
    } else {
        return Err("textura DXV no soportada (se usará ffmpeg)".to_owned());
    };
    let size = le32(packet, 8) as usize;
    let body = packet
        .get(12..)
        .ok_or_else(|| "paquete DXV truncado".to_owned())?;
    if size != body.len() {
        return Err(format!(
            "paquete DXV incoherente (cabecera {size}, datos {})",
            body.len()
        ));
    }
    let texture_width = align(width, 16);
    let texture_height = align(height, 4);
    let expected =
        (texture_width / 4) as usize * (texture_height / 4) as usize * format.block_bytes();
    let data = if packet[6] != 0 {
        if body.len() < expected {
            return Err("textura DXV en crudo truncada".to_owned());
        }
        body[..expected].to_vec()
    } else {
        match format {
            DxtFormat::Bc1 => decompress_dxt1(body, expected)?,
            DxtFormat::Bc3 => decompress_dxt5(body, expected)?,
        }
    };
    Ok(CompressedFrame {
        format,
        width,
        height,
        texture_width,
        texture_height,
        data,
    })
}

/// Cursor de lectura con comprobación de límites.
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn u8(&mut self) -> Result<u8, String> {
        let value = *self
            .data
            .get(self.pos)
            .ok_or_else(|| "DXV comprimido truncado".to_owned())?;
        self.pos += 1;
        Ok(value)
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes = self
            .data
            .get(self.pos..self.pos + 2)
            .ok_or_else(|| "DXV comprimido truncado".to_owned())?;
        self.pos += 2;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self
            .data
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| "DXV comprimido truncado".to_owned())?;
        self.pos += 4;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

/// Equivalente al `CHECKPOINT` de FFmpeg: devuelve `(copiar, índice)`.
fn checkpoint(
    reader: &mut Reader<'_>,
    value: &mut u32,
    state: &mut u8,
    unit: usize,
    pos: usize,
) -> Result<Option<usize>, String> {
    if *state == 0 {
        *value = reader.u32()?;
        *state = 16;
    }
    let op = *value & 3;
    *value >>= 2;
    *state -= 1;
    let index = match op {
        0 => return Ok(None),
        1 => unit,
        2 => (usize::from(reader.u8()?) + 2) * unit,
        3 => (usize::from(reader.u16()?) + 0x102) * unit,
        _ => unreachable!(),
    };
    if index > pos {
        return Err("índice DXV fuera de rango".to_owned());
    }
    Ok(Some(index))
}

fn copy_dword(out: &mut [u8], pos: usize, index: usize) -> Result<(), String> {
    let from = (pos - index) * 4;
    let to = pos * 4;
    if to + 4 > out.len() || from + 4 > out.len() {
        return Err("copia DXV fuera de rango".to_owned());
    }
    let value: [u8; 4] = out[from..from + 4].try_into().unwrap_or([0; 4]);
    out[to..to + 4].copy_from_slice(&value);
    Ok(())
}

fn decompress_dxt1(src: &[u8], tex_size: usize) -> Result<Vec<u8>, String> {
    if tex_size < 8 || tex_size % 4 != 0 {
        return Err("tamaño DXT1 inválido".to_owned());
    }
    let total = tex_size / 4;
    let mut out = vec![0u8; tex_size];
    let mut reader = Reader::new(src);
    let mut pos = 2usize;
    for slot in 0..2 {
        let value = reader.u32()?;
        out[slot * 4..slot * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut value = 0u32;
    let mut state = 0u8;

    while pos + 2 <= total {
        if let Some(index) = checkpoint(&mut reader, &mut value, &mut state, 2, pos)? {
            copy_dword(&mut out, pos, index)?;
            pos += 1;
            copy_dword(&mut out, pos, index)?;
            pos += 1;
        } else {
            if let Some(index) = checkpoint(&mut reader, &mut value, &mut state, 2, pos)? {
                copy_dword(&mut out, pos, index)?;
            } else {
                let value = reader.u32()?;
                out[pos * 4..pos * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
            pos += 1;
            if let Some(index) = checkpoint(&mut reader, &mut value, &mut state, 2, pos)? {
                copy_dword(&mut out, pos, index)?;
            } else {
                let value = reader.u32()?;
                out[pos * 4..pos * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
            pos += 1;
        }
    }
    Ok(out)
}

fn decompress_dxt5(src: &[u8], tex_size: usize) -> Result<Vec<u8>, String> {
    if tex_size < 16 || tex_size % 4 != 0 {
        return Err("tamaño DXT5 inválido".to_owned());
    }
    let total = tex_size / 4;
    let mut out = vec![0u8; tex_size];
    let mut reader = Reader::new(src);
    let mut pos = 4usize;
    for slot in 0..4 {
        let value = reader.u32()?;
        out[slot * 4..slot * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut value = 0u32;
    let mut state = 0u8;
    let mut run = 0u32;

    while pos + 2 <= total {
        if run > 0 {
            run -= 1;
            copy_dword(&mut out, pos, 4)?;
            pos += 1;
            copy_dword(&mut out, pos, 4)?;
            pos += 1;
        } else {
            if state == 0 {
                value = reader.u32()?;
                state = 16;
            }
            let op = value & 3;
            value >>= 2;
            state -= 1;
            match op {
                0 => {
                    let mut check = i64::from(reader.u8()?) + 1;
                    if check == 256 {
                        loop {
                            let probe = reader.u16()?;
                            check += i64::from(probe);
                            if probe != 0xFFFF {
                                break;
                            }
                        }
                    }
                    while check > 0 && pos + 4 <= total {
                        copy_dword(&mut out, pos, 4)?;
                        pos += 1;
                        copy_dword(&mut out, pos, 4)?;
                        pos += 1;
                        copy_dword(&mut out, pos, 4)?;
                        pos += 1;
                        copy_dword(&mut out, pos, 4)?;
                        pos += 1;
                        check -= 1;
                    }
                    continue;
                }
                1 => {
                    run = u32::from(reader.u8()?);
                    if run == 255 {
                        loop {
                            let probe = reader.u16()?;
                            run += u32::from(probe);
                            if probe != 0xFFFF {
                                break;
                            }
                        }
                    }
                    copy_dword(&mut out, pos, 4)?;
                    pos += 1;
                    copy_dword(&mut out, pos, 4)?;
                    pos += 1;
                }
                2 => {
                    let index = 8 + 4 * usize::from(reader.u16()?);
                    if index > pos {
                        return Err("índice DXV5 fuera de rango".to_owned());
                    }
                    copy_dword(&mut out, pos, index)?;
                    pos += 1;
                    copy_dword(&mut out, pos, index)?;
                    pos += 1;
                }
                3 => {
                    let first = reader.u32()?;
                    out[pos * 4..pos * 4 + 4].copy_from_slice(&first.to_le_bytes());
                    pos += 1;
                    let second = reader.u32()?;
                    out[pos * 4..pos * 4 + 4].copy_from_slice(&second.to_le_bytes());
                    pos += 1;
                }
                _ => {}
            }
        }

        if pos + 2 > total {
            break;
        }
        if let Some(index) = checkpoint(&mut reader, &mut value, &mut state, 4, pos)? {
            copy_dword(&mut out, pos, index)?;
            pos += 1;
            copy_dword(&mut out, pos, index)?;
            pos += 1;
        } else {
            if let Some(index) = checkpoint(&mut reader, &mut value, &mut state, 4, pos)? {
                copy_dword(&mut out, pos, index)?;
            } else {
                let value = reader.u32()?;
                out[pos * 4..pos * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
            pos += 1;
            if let Some(index) = checkpoint(&mut reader, &mut value, &mut state, 4, pos)? {
                copy_dword(&mut out, pos, index)?;
            } else {
                let value = reader.u32()?;
                out[pos * 4..pos * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
            pos += 1;
        }
    }
    Ok(out)
}

fn expand565(value: u16) -> [u8; 3] {
    let r = (value >> 11) & 0x1F;
    let g = (value >> 5) & 0x3F;
    let b = value & 0x1F;
    [
        ((u32::from(r) * 255 + 15) / 31) as u8,
        ((u32::from(g) * 255 + 31) / 63) as u8,
        ((u32::from(b) * 255 + 15) / 31) as u8,
    ]
}

fn palette(p0: [u8; 3], p1: [u8; 3], four: bool) -> [[u8; 3]; 4] {
    if four {
        [
            p0,
            p1,
            [
                ((2 * u16::from(p0[0]) + u16::from(p1[0])) / 3) as u8,
                ((2 * u16::from(p0[1]) + u16::from(p1[1])) / 3) as u8,
                ((2 * u16::from(p0[2]) + u16::from(p1[2])) / 3) as u8,
            ],
            [
                ((u16::from(p0[0]) + 2 * u16::from(p1[0])) / 3) as u8,
                ((u16::from(p0[1]) + 2 * u16::from(p1[1])) / 3) as u8,
                ((u16::from(p0[2]) + 2 * u16::from(p1[2])) / 3) as u8,
            ],
        ]
    } else {
        [
            p0,
            p1,
            [
                ((u16::from(p0[0]) + u16::from(p1[0])) / 2) as u8,
                ((u16::from(p0[1]) + u16::from(p1[1])) / 2) as u8,
                ((u16::from(p0[2]) + u16::from(p1[2])) / 2) as u8,
            ],
            [0, 0, 0],
        ]
    }
}

fn decode_bc1(block: &[u8]) -> [u8; 64] {
    let c0 = le16(block, 0);
    let c1 = le16(block, 2);
    let colors = palette(expand565(c0), expand565(c1), c0 > c1);
    let indices = le32(block, 4);
    let mut out = [0u8; 64];
    for pixel in 0..16 {
        let index = ((indices >> (pixel * 2)) & 3) as usize;
        let color = colors[index];
        out[pixel * 4..pixel * 4 + 3].copy_from_slice(&color);
        out[pixel * 4 + 3] = 255;
    }
    out
}

fn decode_bc3(block: &[u8]) -> [u8; 64] {
    let a0 = u16::from(block[0]);
    let a1 = u16::from(block[1]);
    let mut alpha = [0u8; 8];
    alpha[0] = a0 as u8;
    alpha[1] = a1 as u8;
    if a0 > a1 {
        for i in 0..6 {
            let i = i as u16;
            alpha[2 + i as usize] = (((6 - i) * a0 + (1 + i) * a1) / 7) as u8;
        }
    } else {
        for i in 0..4 {
            let i = i as u16;
            alpha[2 + i as usize] = (((4 - i) * a0 + (1 + i) * a1) / 5) as u8;
        }
        alpha[6] = 0;
        alpha[7] = 255;
    }
    let mut bits = 0u64;
    for (index, byte) in block[2..8].iter().enumerate() {
        bits |= u64::from(*byte) << (index * 8);
    }
    let c0 = le16(block, 8);
    let c1 = le16(block, 10);
    let colors = palette(expand565(c0), expand565(c1), true);
    let indices = le32(block, 12);
    let mut out = [0u8; 64];
    for pixel in 0..16 {
        let color = colors[((indices >> (pixel * 2)) & 3) as usize];
        let a = alpha[((bits >> (pixel * 3)) & 7) as usize];
        out[pixel * 4..pixel * 4 + 3].copy_from_slice(&color);
        out[pixel * 4 + 3] = a;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode_frame;

    #[test]
    fn scaled_decode_matches_nearest_sampling_of_full_decode() {
        let width = 32;
        let height = 16;
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for (i, pixel) in rgba.chunks_exact_mut(4).enumerate() {
            let x = (i as u32) % width;
            let y = (i as u32) / width;
            pixel.copy_from_slice(&[(x * 8) as u8, (y * 15) as u8, 40, 255]);
        }
        let packet = encode_frame(&rgba, width, height, false);
        let frame = decode_packet(&packet, width, height).expect("decodificar");
        let full = frame.to_rgba();
        let (ow, oh) = (8u32, 4u32);
        let scaled = frame.to_rgba_scaled(ow, oh);
        assert_eq!(scaled.len(), (ow * oh * 4) as usize);
        for y in 0..oh {
            let sy = (((y as f32 + 0.5) / oh as f32 * height as f32) as u32).min(height - 1);
            for x in 0..ow {
                let sx = (((x as f32 + 0.5) / ow as f32 * width as f32) as u32).min(width - 1);
                let src = ((sy * width + sx) * 4) as usize;
                let dst = ((y * ow + x) * 4) as usize;
                assert_eq!(&scaled[dst..dst + 4], &full[src..src + 4]);
            }
        }
    }

    #[test]
    fn decodes_our_raw_bc1_packet() {
        let width = 32;
        let height = 16;
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[220, 40, 10, 255]);
        }
        let packet = encode_frame(&rgba, width, height, false);
        let frame = decode_packet(&packet, width, height).expect("decodificar");
        assert_eq!(frame.format, DxtFormat::Bc1);
        assert_eq!((frame.width, frame.height), (width, height));
        assert_eq!((frame.texture_width, frame.texture_height), (32, 16));
        let decoded = frame.to_rgba();
        assert_eq!(decoded.len(), rgba.len());
        for pixel in decoded.chunks_exact(4) {
            assert!((i16::from(pixel[0]) - 220).abs() <= 6);
            assert!((i16::from(pixel[1]) - 40).abs() <= 6);
            assert!((i16::from(pixel[2]) - 10).abs() <= 6);
            assert_eq!(pixel[3], 255);
        }
    }

    #[test]
    fn decodes_our_raw_bc3_packet() {
        let width = 16;
        let height = 8;
        let rgba = [90u8, 140, 200, 128].repeat((width * height) as usize);
        let packet = encode_frame(&rgba, width, height, true);
        let frame = decode_packet(&packet, width, height).expect("decodificar");
        assert_eq!(frame.format, DxtFormat::Bc3);
        let decoded = frame.to_rgba();
        for pixel in decoded.chunks_exact(4) {
            // El DXT5 premultiplicado con alfa medio amplía un poco el error de
            // cuantización al recuperar el color recto.
            assert!((i16::from(pixel[0]) - 90).abs() <= 12);
            assert!((i16::from(pixel[3]) - 128).abs() <= 8);
        }
    }

    #[test]
    fn rejects_non_dxv_payload() {
        assert!(decode_packet(b"not a dxv packet", 16, 16).is_err());
    }
}
