//! Control OSC: servidor UDP y parser del mapa de direcciones del producto.
//!
//! # Responsabilidad
//!
//! Escuchar mensajes OSC 1.0 y entregarlos a la shell como eventos simples.
//! El mapa de direcciones está documentado en `docs/CONTROL.md`.
//!
//! # Reglas
//!
//! - El puerto es configurable y se puede abrir o cerrar en caliente.
//! - Los paquetes malformados se descartan sin afectar al resto.
//! - La escucha ocurre en un hilo propio con timeout: nunca bloquea la UI.

use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

/// Argumento OSC admitido.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OscArg {
    /// Entero de 32 bits.
    Int(i32),
    /// Coma flotante de 32 bits.
    Float(f32),
}

impl OscArg {
    /// Valor como número real.
    #[must_use]
    pub fn as_f32(self) -> f32 {
        match self {
            Self::Int(value) => value as f32,
            Self::Float(value) => value,
        }
    }

    /// Valor como entero.
    #[must_use]
    pub fn as_i32(self) -> i32 {
        match self {
            Self::Int(value) => value,
            Self::Float(value) => value as i32,
        }
    }
}

/// Mensaje OSC interpretado.
#[derive(Debug, Clone, PartialEq)]
pub struct OscMessage {
    /// Dirección, por ejemplo `/osvj/column`.
    pub address: String,
    /// Argumentos en orden.
    pub args: Vec<OscArg>,
}

impl OscMessage {
    /// Primer argumento, si existe.
    #[must_use]
    pub fn first(&self) -> Option<OscArg> {
        self.args.first().copied()
    }

    /// Texto corto para el monitor.
    #[must_use]
    pub fn describe(&self) -> String {
        let args: Vec<String> = self
            .args
            .iter()
            .map(|arg| match arg {
                OscArg::Int(value) => value.to_string(),
                OscArg::Float(value) => format!("{value:.3}"),
            })
            .collect();
        format!("{} {}", self.address, args.join(" "))
    }
}

fn read_string(data: &[u8], pos: &mut usize) -> Option<String> {
    let start = *pos;
    while *pos < data.len() && data[*pos] != 0 {
        *pos += 1;
    }
    if *pos >= data.len() {
        return None;
    }
    let text = String::from_utf8_lossy(&data[start..*pos]).into_owned();
    *pos += 1;
    while *pos % 4 != 0 {
        *pos += 1;
    }
    Some(text)
}

/// Interpreta un paquete OSC 1.0.
#[must_use]
pub fn parse_packet(data: &[u8]) -> Option<OscMessage> {
    if data.len() < 8 || data.starts_with(b"#bundle") {
        return None;
    }
    let mut pos = 0;
    let address = read_string(data, &mut pos)?;
    if !address.starts_with('/') {
        return None;
    }
    let tags = read_string(data, &mut pos)?;
    if !tags.starts_with(',') {
        return None;
    }
    let mut args = Vec::new();
    for tag in tags[1..].chars() {
        match tag {
            'i' => {
                let bytes = data.get(pos..pos + 4)?;
                args.push(OscArg::Int(i32::from_be_bytes([
                    bytes[0], bytes[1], bytes[2], bytes[3],
                ])));
                pos += 4;
            }
            'f' => {
                let bytes = data.get(pos..pos + 4)?;
                args.push(OscArg::Float(f32::from_be_bytes([
                    bytes[0], bytes[1], bytes[2], bytes[3],
                ])));
                pos += 4;
            }
            's' => {
                let text = read_string(data, &mut pos)?;
                args.push(OscArg::Int(text.len() as i32));
            }
            _ => return None,
        }
    }
    Some(OscMessage { address, args })
}

/// Servidor OSC que escucha en un puerto UDP.
pub struct OscServer {
    thread: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
    rx: Receiver<OscMessage>,
    tx: Sender<OscMessage>,
    running: bool,
    port: u16,
    last: Option<String>,
    error: Option<String>,
}

impl OscServer {
    /// Crea el servidor sin abrir el puerto.
    #[must_use]
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self {
            thread: None,
            stop: Arc::new(AtomicBool::new(false)),
            rx,
            tx,
            running: false,
            port: 0,
            last: None,
            error: None,
        }
    }

    /// Abre el puerto indicado en `127.0.0.1` por defecto.
    ///
    /// Para aceptar control desde otros equipos de la red hay que definir
    /// explícitamente `OSVJ_OSC_BIND=0.0.0.0` (o una IP local concreta).
    pub fn start(&mut self, port: u16) -> Result<(), String> {
        self.stop();
        let host = std::env::var("OSVJ_OSC_BIND").unwrap_or_else(|_| "127.0.0.1".to_owned());
        let ip = host
            .trim()
            .parse::<std::net::IpAddr>()
            .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
        let bind_addr = SocketAddr::new(ip, port);
        let socket = UdpSocket::bind(bind_addr)
            .map_err(|e| format!("OSC: no se pudo abrir {bind_addr}: {e}"))?;
        socket
            .set_read_timeout(Some(Duration::from_millis(150)))
            .map_err(|e| format!("OSC: {e}"))?;
        let tx = self.tx.clone();
        let stop = self.stop.clone();
        let handle = std::thread::Builder::new()
            .name("osvj-osc".to_owned())
            .spawn(move || {
                let mut buffer = [0u8; 2048];
                while !stop.load(Ordering::Relaxed) {
                    match socket.recv_from(&mut buffer) {
                        Ok((size, _addr)) => {
                            if let Some(message) = parse_packet(&buffer[..size]) {
                                let _ = tx.send(message);
                            }
                        }
                        Err(err)
                            if matches!(
                                err.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) => {}
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| format!("OSC: no se pudo crear el hilo: {e}"))?;
        self.thread = Some(handle);
        self.running = true;
        self.port = port;
        self.error = None;
        log::info!("OSC: escuchando en UDP {bind_addr}");
        Ok(())
    }

    /// Cierra el puerto.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        self.running = false;
        self.stop.store(false, Ordering::Relaxed);
    }

    /// ¿Está escuchando?
    #[must_use]
    pub fn running(&self) -> bool {
        self.running
    }

    /// Puerto configurado.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Drena los mensajes recibidos.
    pub fn poll(&mut self) -> Vec<OscMessage> {
        let mut messages = Vec::new();
        while let Ok(message) = self.rx.try_recv() {
            self.last = Some(message.describe());
            messages.push(message);
        }
        messages
    }

    /// Último mensaje recibido.
    #[must_use]
    pub fn last_message(&self) -> Option<&str> {
        self.last.as_deref()
    }

    /// Último error.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

impl Default for OscServer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for OscServer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(address: &str, tags: &str, args: &[u8]) -> Vec<u8> {
        let mut data = Vec::new();
        for text in [address, tags] {
            data.extend_from_slice(text.as_bytes());
            data.push(0);
            while data.len() % 4 != 0 {
                data.push(0);
            }
        }
        data.extend_from_slice(args);
        data
    }

    #[test]
    fn parses_int_and_float() {
        let mut args = Vec::new();
        args.extend_from_slice(&3_i32.to_be_bytes());
        args.extend_from_slice(&0.5_f32.to_be_bytes());
        let msg = parse_packet(&packet("/osvj/layer/2/opacity", ",if", &args)).unwrap();
        assert_eq!(msg.address, "/osvj/layer/2/opacity");
        assert_eq!(msg.first(), Some(OscArg::Int(3)));
        assert_eq!(msg.args[1].as_f32(), 0.5);
    }

    #[test]
    fn rejects_malformed() {
        assert!(parse_packet(b"hello").is_none());
        assert!(parse_packet(&packet("sin-barra", ",i", &1_i32.to_be_bytes())).is_none());
    }
}
