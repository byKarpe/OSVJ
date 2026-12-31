//! Entradas de vídeo en vivo para OpenSource VJ:
//! - Puente RTMP (Pull y Push) / RTSP / HLS de baja latencia
//! - Receptor NDI con carga dinámica en runtime (`Processing.NDI.Lib.x64.dll`)
//! - Servidor HTTPS + WebSocket de señalización WebRTC para Cámara Móvil (iPhone Web & App Android)

use std::net::UdpSocket;

pub mod mobile_cam;
pub mod ndi;
pub mod rtmp;

/// Detecta la dirección IPv4 local (LAN/Wi-Fi) del equipo sin enviar tráfico externo.
#[must_use]
pub fn local_lan_ip() -> String {
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0")
        && socket.connect("8.8.8.8:80").is_ok()
        && let Ok(addr) = socket.local_addr()
    {
        return addr.ip().to_string();
    }
    "127.0.0.1".to_owned()
}
