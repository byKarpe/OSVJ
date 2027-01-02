//! Salida DMX512 por USB (Chauvet USB DMX, ENTTEC DMX USB Pro y Open DMX / FTDI).
//!
//! # Responsabilidad
//!
//! Detectar puertos USB/serie compatibles con interfaces DMX y enviar universos
//! completos de 512 canales mediante:
//!
//! - **ENTTEC DMX USB Pro / DMXking / Chauvet Pro serie**: trama empaquetada
//!   `0x7E 0x06 <len_lo> <len_hi> 0x00 <512 bytes> 0xE7`.
//! - **Open DMX USB / FTDI RS-485 / Chauvet USB-Serie**: trama DMX512 cruda a
//!   250.000 baudios 8N2 con pulso *BREAK* + *MAB* + código de inicio `0x00`.
//!
//! # Notas sobre hardware Chauvet
//!
//! Las interfaces USB-DMX basadas en FTDI/serie (Open DMX, ENTTEC Pro, DMXking,
//! adaptadores USB-RS485 y puentes serie Chauvet) funcionan de forma directa.
//! Las llaves propietarias Chauvet Xpress 512 / 512S emplean un handshake
//! cerrado exclusivo de ShowXpress; si una interfaz no expone puerto serie
//! estándar, se recomienda usar un nodo Art-Net (p. ej. Chauvet DMX-AN) o una
//! interfaz USB compatible ENTTEC/FTDI.

use crate::UNIVERSE_CHANNELS;
use serde::{Deserialize, Serialize};
use serialport::{DataBits, Parity, SerialPort, SerialPortType, StopBits};
use std::io::Write;
use std::time::{Duration, Instant};

/// Protocolo de transmisión sobre puerto USB/serie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsbDmxProtocol {
    /// Modo Chauvet USB DMX (trama ENTTEC Pro / DMX512 sobre USB serie).
    UsbChauvet,
    /// Protocolo ENTTEC DMX USB Pro / DMXking ultraDMX.
    UsbEnttecPro,
    /// Protocolo ENTTEC Open DMX USB / FTDI RS-485 crudo a 250.000 baudios.
    UsbOpenDmx,
}

impl UsbDmxProtocol {
    /// Convierte el identificador de transporte del documento en protocolo USB.
    #[must_use]
    pub fn from_transport(transport: &str) -> Option<Self> {
        match transport {
            "usb_chauvet" => Some(Self::UsbChauvet),
            "usb_enttec_pro" => Some(Self::UsbEnttecPro),
            "usb_open_dmx" => Some(Self::UsbOpenDmx),
            _ => None,
        }
    }

    /// Identificador de texto persistido en el documento.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UsbChauvet => "usb_chauvet",
            Self::UsbEnttecPro => "usb_enttec_pro",
            Self::UsbOpenDmx => "usb_open_dmx",
        }
    }
}

/// Información de un puerto USB/serie detectado para DMX.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsbDmxDeviceInfo {
    /// Nombre del puerto (`COM3`, `/dev/ttyUSB0`, `/dev/cu.usbserial-...`).
    pub port_name: String,
    /// Etiqueta legible para la interfaz de usuario.
    pub label: String,
    /// Protocolo recomendado para este dispositivo.
    pub recommended_protocol: String,
    /// Vendor ID USB si está disponible.
    pub vid: Option<u16>,
    /// Product ID USB si está disponible.
    pub pid: Option<u16>,
    /// Fabricante reportado por el sistema.
    pub manufacturer: Option<String>,
    /// Producto reportado por el sistema.
    pub product: Option<String>,
}

/// Lista los puertos USB/serie disponibles en el sistema ordenando primero los
/// dispositivos DMX / Chauvet / FTDI / ENTTEC reconocidos.
#[must_use]
pub fn list_usb_dmx_devices() -> Vec<UsbDmxDeviceInfo> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    let mut devices = Vec::new();
    for port in ports {
        // En macOS preferir `/dev/cu.*` sobre `/dev/tty.*` para no bloquear por DCD.
        if cfg!(target_os = "macos") && port.port_name.starts_with("/dev/tty.") {
            continue;
        }
        let (vid, pid, manufacturer, product, recommended, priority) = match port.port_type {
            SerialPortType::UsbPort(info) => {
                let mfg_lc = info
                    .manufacturer
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let prod_lc = info.product.as_deref().unwrap_or("").to_ascii_lowercase();
                let (rec, prio) = classify_usb_device(info.vid, info.pid, &mfg_lc, &prod_lc);
                (
                    Some(info.vid),
                    Some(info.pid),
                    info.manufacturer,
                    info.product,
                    rec,
                    prio,
                )
            }
            SerialPortType::BluetoothPort => continue,
            SerialPortType::PciPort | SerialPortType::Unknown => {
                (None, None, None, None, "usb_open_dmx", 3u8)
            }
        };

        let descriptor = match (&manufacturer, &product) {
            (Some(m), Some(p)) if !p.is_empty() => format!("{m} · {p}"),
            (_, Some(p)) if !p.is_empty() => p.clone(),
            (Some(m), _) if !m.is_empty() => m.clone(),
            _ => "Puerto serie USB".to_owned(),
        };
        let label = match (vid, pid) {
            (Some(v), Some(p)) => format!("{} — {} ({v:04X}:{p:04X})", port.port_name, descriptor),
            _ => format!("{} — {}", port.port_name, descriptor),
        };
        devices.push((
            priority,
            UsbDmxDeviceInfo {
                port_name: port.port_name,
                label,
                recommended_protocol: recommended.to_owned(),
                vid,
                pid,
                manufacturer,
                product,
            },
        ));
    }
    devices.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.port_name.cmp(&b.1.port_name))
    });
    devices.into_iter().map(|(_, info)| info).collect()
}

fn classify_usb_device(
    vid: u16,
    pid: u16,
    manufacturer_lc: &str,
    product_lc: &str,
) -> (&'static str, u8) {
    if manufacturer_lc.contains("chauvet")
        || product_lc.contains("chauvet")
        || product_lc.contains("xpress")
        || product_lc.contains("d-fi")
    {
        return ("usb_chauvet", 0);
    }
    if manufacturer_lc.contains("enttec")
        || product_lc.contains("dmx usb pro")
        || product_lc.contains("dmxking")
        || product_lc.contains("ultradmx")
    {
        return ("usb_enttec_pro", 0);
    }
    if product_lc.contains("open dmx") || product_lc.contains("dmx") {
        return ("usb_open_dmx", 1);
    }
    // FTDI (0x0403): usado por ENTTEC Open DMX, ENTTEC Pro y adaptadores RS-485
    if vid == 0x0403 {
        let rec = if pid == 0x6001 {
            "usb_open_dmx"
        } else {
            "usb_enttec_pro"
        };
        return (rec, 1);
    }
    // Otros puentes USB-RS485 comunes (CH340, CP210x, Prolific, Microchip)
    if matches!(vid, 0x1A86 | 0x10C4 | 0x067B | 0x04D8) {
        return ("usb_open_dmx", 2);
    }
    ("usb_open_dmx", 3)
}

/// Construye un paquete ENTTEC DMX USB Pro (etiqueta `0x06`, 512 canales).
#[must_use]
pub fn enttec_pro_packet(channels: &[u8; UNIVERSE_CHANNELS]) -> Vec<u8> {
    let payload_len = (UNIVERSE_CHANNELS + 1) as u16; // 1 start code + 512 canales = 513
    let [len_lo, len_hi] = payload_len.to_le_bytes();
    let mut packet = Vec::with_capacity(5 + UNIVERSE_CHANNELS + 1);
    packet.push(0x7E); // Start of message
    packet.push(0x06); // Output Only Send DMX Packet Request
    packet.push(len_lo);
    packet.push(len_hi);
    packet.push(0x00); // DMX Start Code
    packet.extend_from_slice(channels);
    packet.push(0xE7); // End of message
    packet
}

/// Construye una trama DMX512 cruda (código de inicio `0x00` + 512 canales).
#[must_use]
pub fn open_dmx_frame(channels: &[u8; UNIVERSE_CHANNELS]) -> [u8; UNIVERSE_CHANNELS + 1] {
    let mut frame = [0u8; UNIVERSE_CHANNELS + 1];
    frame[0] = 0x00;
    frame[1..].copy_from_slice(channels);
    frame
}

/// Emisor DMX por puerto USB/serie para un universo de LightShow.
pub struct UsbDmxSender {
    port: Option<Box<dyn SerialPort>>,
    port_name: String,
    protocol: Option<UsbDmxProtocol>,
    last_sent: Instant,
    last_packet: [u8; UNIVERSE_CHANNELS],
    sent: u64,
    error: Option<String>,
}

impl UsbDmxSender {
    /// Crea un emisor USB sin abrir todavía ningún puerto.
    #[must_use]
    pub fn new() -> Self {
        Self {
            port: None,
            port_name: String::new(),
            protocol: None,
            last_sent: Instant::now() - Duration::from_secs(1),
            last_packet: [0; UNIVERSE_CHANNELS],
            sent: 0,
            error: None,
        }
    }

    /// Abre o reconfigura el puerto USB para el protocolo indicado.
    pub fn configure(&mut self, port_name: &str, protocol: UsbDmxProtocol) -> Result<(), String> {
        let trimmed = port_name.trim();
        if trimmed.is_empty() {
            self.port = None;
            self.port_name.clear();
            self.protocol = Some(protocol);
            let msg = "USB DMX: selecciona un puerto COM/USB para este universo".to_owned();
            self.error = Some(msg.clone());
            return Err(msg);
        }
        if self.port.is_some() && self.port_name == trimmed && self.protocol == Some(protocol) {
            return Ok(());
        }
        self.port = None;
        let (baud, stop_bits) = match protocol {
            UsbDmxProtocol::UsbOpenDmx => (250_000, StopBits::Two),
            UsbDmxProtocol::UsbEnttecPro | UsbDmxProtocol::UsbChauvet => (57_600, StopBits::One),
        };
        let opened = serialport::new(trimmed, baud)
            .data_bits(DataBits::Eight)
            .parity(Parity::None)
            .stop_bits(stop_bits)
            .timeout(Duration::from_millis(60))
            .open();
        match opened {
            Ok(port) => {
                self.port = Some(port);
                self.port_name = trimmed.to_owned();
                self.protocol = Some(protocol);
                self.last_packet = [0; UNIVERSE_CHANNELS];
                self.sent = 0;
                self.error = None;
                log::info!(
                    "DMX LightShow: USB abierto en {trimmed} ({})",
                    protocol.as_str()
                );
                Ok(())
            }
            Err(err) => {
                self.port_name = trimmed.to_owned();
                self.protocol = Some(protocol);
                let msg = format!("USB DMX ({trimmed}): no se pudo abrir el puerto: {err}");
                self.error = Some(msg.clone());
                Err(msg)
            }
        }
    }

    /// Paquetes DMX enviados por USB desde la última apertura.
    #[must_use]
    pub fn sent(&self) -> u64 {
        self.sent
    }

    /// Último error de apertura o transmisión USB.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Envía el universo si cambió o como latido periódico (Open DMX refresca continuo).
    pub fn update(&mut self, channels: &[u8; UNIVERSE_CHANNELS]) -> bool {
        let Some(protocol) = self.protocol else {
            return false;
        };
        let now = Instant::now();
        let changed = channels != &self.last_packet;
        // Open DMX necesita refresco frecuente (~30 Hz) porque no tiene microprocesador
        // interno; ENTTEC Pro / Chauvet mantienen la última trama y solo necesitan latido.
        let heartbeat = match protocol {
            UsbDmxProtocol::UsbOpenDmx => Duration::from_millis(33),
            UsbDmxProtocol::UsbEnttecPro | UsbDmxProtocol::UsbChauvet => Duration::from_millis(600),
        };
        if !changed && now.duration_since(self.last_sent) < heartbeat {
            return false;
        }
        if !self.flush(channels, protocol) {
            return false;
        }
        self.last_packet = *channels;
        self.last_sent = now;
        true
    }

    fn flush(&mut self, channels: &[u8; UNIVERSE_CHANNELS], protocol: UsbDmxProtocol) -> bool {
        let Some(port) = self.port.as_mut() else {
            return false;
        };
        let result = match protocol {
            UsbDmxProtocol::UsbEnttecPro | UsbDmxProtocol::UsbChauvet => {
                let packet = enttec_pro_packet(channels);
                port.write_all(&packet)
            }
            UsbDmxProtocol::UsbOpenDmx => {
                let frame = open_dmx_frame(channels);
                let _ = port.set_break();
                std::thread::sleep(Duration::from_micros(100));
                let _ = port.clear_break();
                std::thread::sleep(Duration::from_micros(12));
                port.write_all(&frame)
            }
        };
        match result {
            Ok(()) => {
                self.sent += 1;
                self.error = None;
                true
            }
            Err(err) => {
                let msg = format!("USB DMX ({}): fallo al enviar: {err}", self.port_name);
                log::warn!("{msg}");
                self.error = Some(msg);
                // Cierra el handle para reintentar conexión limpia en el siguiente tick.
                self.port = None;
                false
            }
        }
    }
}

impl Default for UsbDmxSender {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_enttec_pro_packet() {
        let mut channels = [0u8; UNIVERSE_CHANNELS];
        channels[0] = 255;
        channels[511] = 77;
        let packet = enttec_pro_packet(&channels);
        assert_eq!(packet.len(), 518);
        assert_eq!(packet[0], 0x7E);
        assert_eq!(packet[1], 0x06);
        assert_eq!(u16::from_le_bytes([packet[2], packet[3]]), 513);
        assert_eq!(packet[4], 0x00);
        assert_eq!(packet[5], 255);
        assert_eq!(packet[5 + 511], 77);
        assert_eq!(packet[517], 0xE7);
    }

    #[test]
    fn builds_open_dmx_frame() {
        let mut channels = [0u8; UNIVERSE_CHANNELS];
        channels[10] = 199;
        let frame = open_dmx_frame(&channels);
        assert_eq!(frame.len(), 513);
        assert_eq!(frame[0], 0x00);
        assert_eq!(frame[11], 199);
    }

    #[test]
    fn classifies_chauvet_and_enttec_devices() {
        assert_eq!(
            classify_usb_device(0x0403, 0x6001, "chauvet dj", "xpress usb").0,
            "usb_chauvet"
        );
        assert_eq!(
            classify_usb_device(0x0403, 0x6001, "enttec", "dmx usb pro").0,
            "usb_enttec_pro"
        );
        assert_eq!(
            classify_usb_device(0x0403, 0x6001, "ftdi", "ft232r usb uart").0,
            "usb_open_dmx"
        );
    }

    #[test]
    fn list_usb_dmx_devices_does_not_panic() {
        let _ = list_usb_dmx_devices();
    }
}
