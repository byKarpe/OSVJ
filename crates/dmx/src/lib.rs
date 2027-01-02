//! DMX: mapeo de parámetros a canales y salida Art-Net por UDP.
//!
//! # Responsabilidad
//!
//! Convertir el estado del mezclador (máster, crossfader, opacidad de capas,
//! columnas activas, BPM y nivel de audio) en un universo DMX y enviarlo por
//! Art-Net cada vez que cambia o como latido periódico.
//!
//! # Reglas
//!
//! - Depende de `project-model` y `diagnostics`.
//! - Solo se usa Art-Net, cuya especificación es pública.
//! - Si no hay red, el resto del producto no se degrada: el error se registra.
//! - El envío es no bloqueante y se limita a ~30 paquetes por segundo.

use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

pub mod chauvet_xpress;
pub mod lightshow;
pub mod usb_dmx;

/// Canales DMX que ocupa el producto dentro del universo.
pub const CHANNELS: usize = 16;

/// Canales de un universo DMX completo.
pub const UNIVERSE_CHANNELS: usize = 512;

/// Estado del mezclador que se publica por DMX.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DmxState {
    /// Volumen general 0 .. 1.
    pub master: f32,
    /// Posición del crossfader 0 .. 1.
    pub crossfader: f32,
    /// Opacidad de cada capa 0 .. 1.
    pub layers: [f32; 4],
    /// Columna activa por capa (0 = ninguna, 1 .. 8).
    pub columns: [u8; 4],
    /// Tempo en BPM.
    pub bpm: f32,
    /// Nivel de audio 0 .. 1.
    pub level: f32,
    /// Bandas de espectro, graves a agudos.
    pub bands: [f32; 8],
}

impl Default for DmxState {
    fn default() -> Self {
        Self {
            master: 1.0,
            crossfader: 0.5,
            layers: [1.0; 4],
            columns: [0; 4],
            bpm: 120.0,
            level: 0.0,
            bands: [0.0; 8],
        }
    }
}

/// Convierte el estado en los 16 canales del universo.
///
/// Distribución (1 = primer canal DMX):
///
/// | Canal | Uso |
/// |------:|-----|
/// | 1 | máster |
/// | 2 | crossfader |
/// | 3–6 | opacidad de las capas 1–4 |
/// | 7–10 | columna activa de las capas 1–4 (0 = ninguna) |
/// | 11 | BPM escalado (60–180 → 0–255) |
/// | 12 | nivel de audio |
/// | 13–16 | reservado (0) |
#[must_use]
pub fn map_state(state: &DmxState) -> [u8; CHANNELS] {
    let mut channels = [0u8; CHANNELS];
    let scale = |value: f32| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    channels[0] = scale(state.master);
    channels[1] = scale(state.crossfader);
    for (index, opacity) in state.layers.iter().enumerate() {
        channels[2 + index] = scale(*opacity);
    }
    for (index, column) in state.columns.iter().enumerate() {
        channels[6 + index] = (*column).min(8) * 28;
    }
    let bpm = ((state.bpm.clamp(60.0, 180.0) - 60.0) / 120.0 * 255.0 + 0.5) as u8;
    channels[10] = bpm;
    channels[11] = scale(state.level);
    for (index, band) in state.bands.iter().take(4).enumerate() {
        channels[12 + index] = scale(*band);
    }
    channels
}

/// Construye el paquete Art-Net `ArtDMX`.
#[must_use]
pub fn artdmx_packet(sequence: u8, universe: u16, channels: &[u8; CHANNELS]) -> Vec<u8> {
    artdmx_packet_channels(sequence, universe, channels)
}

/// Construye un `ArtDMX` con la cantidad de canales indicada (hasta 512).
#[must_use]
pub fn artdmx_packet_channels(sequence: u8, universe: u16, channels: &[u8]) -> Vec<u8> {
    let len = channels.len().min(UNIVERSE_CHANNELS);
    let mut packet = Vec::with_capacity(18 + len);
    packet.extend_from_slice(b"Art-Net\0");
    packet.extend_from_slice(&0x5000_u16.to_le_bytes()); // OpDmx
    packet.extend_from_slice(&[0, 14]); // versión 14
    packet.push(sequence);
    packet.push(0); // physical
    packet.push((universe & 0x00FF) as u8); // sub-uni
    packet.push(((universe >> 8) & 0x007F) as u8); // net
    packet.extend_from_slice(&(len as u16).to_be_bytes());
    packet.extend_from_slice(&channels[..len]);
    packet
}

/// Emisor Art-Net con dirección de destino y universo.
pub struct ArtNetSender {
    socket: Option<UdpSocket>,
    target: Option<SocketAddr>,
    universe: u16,
    sequence: u8,
    last_sent: Instant,
    last_packet: [u8; CHANNELS],
    sent: u64,
    error: Option<String>,
}

impl ArtNetSender {
    /// Crea el emisor sin abrir socket.
    #[must_use]
    pub fn new() -> Self {
        Self {
            socket: None,
            target: None,
            universe: 0,
            sequence: 0,
            last_sent: Instant::now() - Duration::from_secs(1),
            last_packet: [0; CHANNELS],
            sent: 0,
            error: None,
        }
    }

    /// Configura destino (`ip:puerto`, normalmente 6454) y universo.
    pub fn configure(&mut self, target: &str, universe: u16) -> Result<(), String> {
        let address = if target.contains(':') {
            target.to_owned()
        } else {
            format!("{target}:6454")
        };
        let resolved = address
            .to_socket_addrs()
            .map_err(|e| format!("DMX: dirección «{address}» no válida: {e}"))?
            .next()
            .ok_or_else(|| format!("DMX: «{address}» no resuelve a ninguna IP"))?;
        let socket = UdpSocket::bind("0.0.0.0:0")
            .map_err(|e| format!("DMX: no se pudo abrir el socket: {e}"))?;
        socket
            .set_broadcast(true)
            .map_err(|e| format!("DMX: no se pudo activar broadcast: {e}"))?;
        self.target = Some(resolved);
        self.socket = Some(socket);
        self.universe = universe.min(0x7FFF);
        self.last_packet = [0; CHANNELS];
        self.sent = 0;
        self.error = None;
        log::info!("DMX: Art-Net hacia {resolved}, universo {}", self.universe);
        Ok(())
    }

    /// ¿Hay destino configurado?
    #[must_use]
    pub fn is_configured(&self) -> bool {
        self.socket.is_some() && self.target.is_some()
    }

    /// Universo configurado.
    #[must_use]
    pub fn universe(&self) -> u16 {
        self.universe
    }

    /// Paquetes enviados desde la última configuración.
    #[must_use]
    pub fn sent(&self) -> u64 {
        self.sent
    }

    /// Último error.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Envía el estado si cambió o si pasó el latido mínimo.
    ///
    /// Devuelve `true` si se envió un paquete.
    pub fn update(&mut self, state: &DmxState) -> bool {
        let channels = map_state(state);
        let now = Instant::now();
        let changed = channels != self.last_packet;
        if !changed && now.duration_since(self.last_sent) < Duration::from_millis(900) {
            return false;
        }
        if !self.flush(&channels) {
            return false;
        }
        self.last_packet = channels;
        self.last_sent = now;
        true
    }

    fn flush(&mut self, channels: &[u8; CHANNELS]) -> bool {
        let (Some(socket), Some(target)) = (&self.socket, self.target) else {
            return false;
        };
        self.sequence = self.sequence.wrapping_add(1);
        let packet = artdmx_packet(self.sequence, self.universe, channels);
        match socket.send_to(&packet, target) {
            Ok(_) => {
                self.sent += 1;
                self.error = None;
                true
            }
            Err(err) => {
                self.error = Some(format!("DMX: fallo al enviar: {err}"));
                log::warn!("DMX: fallo al enviar: {err}");
                false
            }
        }
    }
}

impl Default for ArtNetSender {
    fn default() -> Self {
        Self::new()
    }
}

/// Emisor Art-Net de un universo completo de 512 canales.
///
/// A diferencia de [`ArtNetSender`], está pensado para el motor LightShow:
/// cada universo tiene su propio destino IP/puerto y número de universo
/// Art-Net, y se envía un paquete `ArtDMX` de 512 canales cuando cambia o
/// como latido de presencia.
pub struct UniverseSender {
    socket: Option<UdpSocket>,
    target: Option<SocketAddr>,
    target_text: String,
    universe: u16,
    sequence: u8,
    last_sent: Instant,
    last_packet: [u8; UNIVERSE_CHANNELS],
    sent: u64,
    error: Option<String>,
}

impl UniverseSender {
    /// Crea el emisor sin abrir socket.
    #[must_use]
    pub fn new() -> Self {
        Self {
            socket: None,
            target: None,
            target_text: String::new(),
            universe: 0,
            sequence: 0,
            last_sent: Instant::now() - Duration::from_secs(1),
            last_packet: [0; UNIVERSE_CHANNELS],
            sent: 0,
            error: None,
        }
    }

    /// Configura destino (`ip` o `ip:puerto`, 6454 por defecto) y universo.
    pub fn configure(&mut self, target: &str, universe: u16) -> Result<(), String> {
        let universe = universe.min(0x7FFF);
        if self.socket.is_some()
            && self.target.is_some()
            && self.target_text == target
            && self.universe == universe
        {
            return Ok(());
        }
        let address = if target.contains(':') {
            target.to_owned()
        } else {
            format!("{target}:6454")
        };
        let resolved = address
            .to_socket_addrs()
            .map_err(|e| format!("DMX: dirección «{address}» no válida: {e}"))?
            .next()
            .ok_or_else(|| format!("DMX: «{address}» no resuelve a ninguna IP"))?;
        let socket = UdpSocket::bind("0.0.0.0:0")
            .map_err(|e| format!("DMX: no se pudo abrir el socket: {e}"))?;
        socket
            .set_broadcast(true)
            .map_err(|e| format!("DMX: no se pudo activar broadcast: {e}"))?;
        self.target = Some(resolved);
        self.target_text = target.to_owned();
        self.socket = Some(socket);
        self.universe = universe;
        self.last_packet = [0; UNIVERSE_CHANNELS];
        self.sent = 0;
        self.error = None;
        log::info!("DMX LightShow: Art-Net hacia {resolved}, universo {universe}");
        Ok(())
    }

    /// Universo Art-Net configurado.
    #[must_use]
    pub fn universe(&self) -> u16 {
        self.universe
    }

    /// Paquetes enviados.
    #[must_use]
    pub fn sent(&self) -> u64 {
        self.sent
    }

    /// Último error de envío o configuración.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Envía el frame si cambió o si expiró el latido de 900 ms.
    pub fn update(&mut self, channels: &[u8; UNIVERSE_CHANNELS]) -> bool {
        let now = Instant::now();
        let changed = channels != &self.last_packet;
        if !changed && now.duration_since(self.last_sent) < Duration::from_millis(900) {
            return false;
        }
        if !self.flush(channels) {
            return false;
        }
        self.last_packet = *channels;
        self.last_sent = now;
        true
    }

    fn flush(&mut self, channels: &[u8; UNIVERSE_CHANNELS]) -> bool {
        let (Some(socket), Some(target)) = (&self.socket, self.target) else {
            return false;
        };
        self.sequence = self.sequence.wrapping_add(1);
        let packet = artdmx_packet_channels(self.sequence, self.universe, channels);
        match socket.send_to(&packet, target) {
            Ok(_) => {
                self.sent += 1;
                self.error = None;
                true
            }
            Err(err) => {
                self.error = Some(format!("DMX: fallo al enviar: {err}"));
                log::warn!("DMX: fallo al enviar: {err}");
                false
            }
        }
    }
}

impl Default for UniverseSender {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_state_to_channels() {
        let state = DmxState {
            master: 1.0,
            crossfader: 0.0,
            layers: [1.0, 0.5, 0.0, 1.0],
            columns: [1, 8, 0, 3],
            bpm: 120.0,
            level: 0.5,
            bands: [1.0, 0.5, 0.25, 0.0, 1.0, 1.0, 1.0, 1.0],
        };
        let channels = map_state(&state);
        assert_eq!(channels[0], 255);
        assert_eq!(channels[1], 0);
        assert_eq!(channels[2], 255);
        assert_eq!(channels[3], 128);
        assert_eq!(channels[5], 255);
        assert_eq!(channels[6], 28);
        assert_eq!(channels[7], 224);
        assert_eq!(channels[9], 84);
        assert_eq!(channels[10], 128);
        assert_eq!(channels[11], 128);
    }

    #[test]
    fn builds_artdmx_header() {
        let channels = [7u8; CHANNELS];
        let packet = artdmx_packet(3, 0x0102, &channels);
        assert_eq!(&packet[..8], b"Art-Net\0");
        assert_eq!(packet[8..10], [0x00, 0x50]);
        assert_eq!(packet[10..12], [0, 14]);
        assert_eq!(packet[12], 3);
        assert_eq!(packet[14], 0x02);
        assert_eq!(packet[15], 0x01);
        assert_eq!(packet[16..18], [0, CHANNELS as u8]);
        assert_eq!(&packet[18..], &channels);
    }

    #[test]
    fn universe_sender_emits_512_channel_artdmx() {
        let receiver = UdpSocket::bind("127.0.0.1:0").expect("receptor UDP");
        let port = receiver.local_addr().expect("dirección local").port();
        receiver
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("timeout");
        let mut sender = UniverseSender::new();
        sender
            .configure(&format!("127.0.0.1:{port}"), 0x0123)
            .expect("configurar emisor");
        let mut channels = [0u8; UNIVERSE_CHANNELS];
        channels[0] = 123;
        channels[511] = 45;
        assert!(sender.update(&channels));
        let mut buffer = [0u8; 600];
        let (len, _) = receiver.recv_from(&mut buffer).expect("paquete Art-Net");
        assert_eq!(len, 18 + UNIVERSE_CHANNELS);
        assert_eq!(&buffer[..8], b"Art-Net\0");
        assert_eq!(buffer[14], 0x23);
        assert_eq!(buffer[15], 0x01);
        assert_eq!(u16::from_be_bytes([buffer[16], buffer[17]]), 512);
        assert_eq!(buffer[18], 123);
        assert_eq!(buffer[18 + 511], 45);
        assert_eq!(sender.sent(), 1);
    }
}
