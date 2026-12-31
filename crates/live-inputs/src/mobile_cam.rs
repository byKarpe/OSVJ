//! Servidor HTTPS + WebSocket de señalización WebRTC para Cámaras Móviles
//! (iPhone Safari Web App y App Nativa Android).

use futures_util::{SinkExt, StreamExt};
use qrcode::QrCode;
use qrcode::render::svg;
use rcgen::{CertificateParams, DnType, KeyPair, SanType};
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use serde::Serialize;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::accept_hdr_async;
use tokio_tungstenite::tungstenite::Message;

const MOBILE_HTML: &str = include_str!("../assets/mobile-cam.html");

/// Información del servidor de cámara móvil activo para mostrar QR en OSVJ.
#[derive(Debug, Clone, Serialize)]
pub struct MobileCamServerInfo {
    /// Si el servidor está escuchando.
    pub running: bool,
    /// URL HTTPS para abrir/escanear en iPhone o Android (`https://<LAN_IP>:<PORT>/cam?token=...`).
    pub phone_url: String,
    /// URL WebSocket local para que la interfaz OSVJ reciba la señalización WebRTC sin conflictos TLS.
    pub host_ws_url: String,
    /// IP LAN detectada del PC.
    pub lan_ip: String,
    /// Puerto HTTPS de los teléfonos.
    pub https_port: u16,
    /// Token de sesión incluido en el QR.
    pub token: String,
    /// Código QR en formato SVG vectorial generado 100% offline.
    pub qr_svg: String,
}

struct RunningMobileServer {
    info: MobileCamServerInfo,
    shutdown_tx: broadcast::Sender<()>,
}

/// Gestor del servidor de Cámaras Móviles de OSVJ.
#[derive(Default)]
pub struct MobileCamManager {
    state: Mutex<Option<RunningMobileServer>>,
}

impl MobileCamManager {
    /// Devuelve el estado actual del servidor móvil (si está iniciado).
    #[must_use]
    pub fn info(&self) -> Option<MobileCamServerInfo> {
        self.state
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.info.clone()))
    }

    /// Inicia el servidor HTTPS (para teléfonos) + WS local (para OSVJ) si no estaba corriendo.
    pub fn start(&self) -> Result<MobileCamServerInfo, String> {
        if let Some(existing) = self.info() {
            return Ok(existing);
        }

        let lan_ip = crate::local_lan_ip();
        let token = generate_token();
        let tls_config = build_self_signed_tls(&lan_ip)?;
        let acceptor = TlsAcceptor::from(Arc::new(tls_config));

        let (shutdown_tx, _) = broadcast::channel::<()>(4);
        let (signal_tx, _) = broadcast::channel::<String>(128);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| format!("No se pudo iniciar runtime Tokio para Cámara Móvil: {e}"))?;

        let (https_port, host_ws_port) = rt.block_on(async {
            let https_listener = bind_preferred_port(&[8443, 8444, 8445, 0]).await?;
            let https_port = https_listener
                .local_addr()
                .map_err(|e| format!("puerto HTTPS: {e}"))?
                .port();

            let host_listener = TcpListener::bind("127.0.0.1:0")
                .await
                .map_err(|e| format!("puerto WS host: {e}"))?;
            let host_port = host_listener
                .local_addr()
                .map_err(|e| format!("puerto WS host: {e}"))?
                .port();

            // Bucle HTTPS + WSS para teléfonos (iPhone Safari / App Android)
            let phone_signal = signal_tx.clone();
            let mut phone_stop = shutdown_tx.subscribe();
            let phone_token = token.clone();
            let phone_lan = lan_ip.clone();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = phone_stop.recv() => break,
                        res = https_listener.accept() => {
                            let Ok((tcp, _)) = res else { continue; };
                            let acc = acceptor.clone();
                            let sig = phone_signal.clone();
                            let tok = phone_token.clone();
                            let ip = phone_lan.clone();
                            tokio::spawn(async move {
                                if let Ok(tls_stream) = acc.accept(tcp).await {
                                    handle_phone_connection(tls_stream, sig, tok, ip, https_port).await;
                                }
                            });
                        }
                    }
                }
            });

            // Bucle WS plano en 127.0.0.1 para WebView2 (OSVJ Desktop)
            let host_signal = signal_tx.clone();
            let mut host_stop = shutdown_tx.subscribe();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = host_stop.recv() => break,
                        res = host_listener.accept() => {
                            let Ok((tcp, _)) = res else { continue; };
                            let sig = host_signal.clone();
                            tokio::spawn(async move {
                                handle_ws_stream(tcp, sig).await;
                            });
                        }
                    }
                }
            });

            Ok::<(u16, u16), String>((https_port, host_port))
        })?;

        // Mantener vivo el runtime en un hilo hasta que se llame a `stop()`.
        let mut rt_stop = shutdown_tx.subscribe();
        let _ = std::thread::Builder::new()
            .name("osvj-mobile-cam".to_owned())
            .spawn(move || {
                rt.block_on(async move {
                    let _ = rt_stop.recv().await;
                });
            });

        let phone_url = format!("https://{lan_ip}:{https_port}/cam?token={token}");
        let qr_svg = build_qr_svg(&phone_url);
        let info = MobileCamServerInfo {
            running: true,
            phone_url,
            host_ws_url: format!("ws://127.0.0.1:{host_ws_port}/ws"),
            lan_ip,
            https_port,
            token,
            qr_svg,
        };

        if let Ok(mut guard) = self.state.lock() {
            *guard = Some(RunningMobileServer {
                info: info.clone(),
                shutdown_tx,
            });
        }
        Ok(info)
    }

    /// Detiene el servidor de cámara móvil.
    pub fn stop(&self) {
        if let Ok(mut guard) = self.state.lock()
            && let Some(running) = guard.take()
        {
            let _ = running.shutdown_tx.send(());
        }
    }
}

async fn bind_preferred_port(ports: &[u16]) -> Result<TcpListener, String> {
    for &p in ports {
        let addr = SocketAddr::from(([0, 0, 0, 0], p));
        if let Ok(l) = TcpListener::bind(addr).await {
            return Ok(l);
        }
    }
    Err("No se pudo abrir ningún puerto HTTPS local para Cámara Móvil".to_owned())
}

fn build_qr_svg(data: &str) -> String {
    match QrCode::new(data.as_bytes()) {
        Ok(code) => code
            .render::<svg::Color<'_>>()
            .min_dimensions(180, 180)
            .dark_color(svg::Color("#0b0718"))
            .light_color(svg::Color("#ffffff"))
            .quiet_zone(true)
            .build(),
        Err(_) => String::new(),
    }
}

fn generate_token() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(12345, |d| d.as_nanos());
    format!("{:08x}", (nanos as u64) & 0xFFFF_FFFF)
}

fn build_self_signed_tls(lan_ip: &str) -> Result<ServerConfig, String> {
    let mut params = CertificateParams::new(vec!["localhost".to_owned()])
        .map_err(|e| format!("cert params: {e}"))?;
    params
        .distinguished_name
        .push(DnType::CommonName, "OSVJ Mobile Cam");
    if let Ok(ip) = lan_ip.parse::<IpAddr>() {
        params.subject_alt_names.push(SanType::IpAddress(ip));
    }
    let key_pair = KeyPair::generate().map_err(|e| format!("keypair: {e}"))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| format!("self_signed: {e}"))?;

    let cert_der = CertificateDer::from(cert.der().to_vec());
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_pair.serialize_der()));

    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("rustls versions: {e}"))?
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)
        .map_err(|e| format!("rustls config: {e}"))
}

async fn handle_phone_connection<S>(
    mut stream: S,
    signal_tx: broadcast::Sender<String>,
    token: String,
    lan_ip: String,
    https_port: u16,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut peek_buf = vec![0u8; 4096];
    let Ok(n) = stream.read(&mut peek_buf).await else {
        return;
    };
    if n == 0 {
        return;
    }
    let req_text = String::from_utf8_lossy(&peek_buf[..n]);
    let first_line = req_text.lines().next().unwrap_or("");

    // Si es upgrade WebSocket (`/ws`), reenviamos los bytes leídos a un stream prefijado para tungstenite.
    if req_text.to_ascii_lowercase().contains("upgrade: websocket") {
        let prefixed = PrefixedStream {
            prefix: peek_buf[..n].to_vec(),
            pos: 0,
            inner: stream,
        };
        handle_ws_stream(prefixed, signal_tx).await;
        return;
    }

    if first_line.starts_with("GET /info") {
        let body = format!(
            r#"{{"app":"OSVJ","wsUrl":"wss://{lan_ip}:{https_port}/ws","token":"{token}"}}"#
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        let _ = stream.flush().await;
        return;
    }

    // Por defecto sirve la Web App de cámara móvil (`mobile-cam.html`)
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        MOBILE_HTML.len(),
        MOBILE_HTML
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.flush().await;
}

async fn handle_ws_stream<S>(stream: S, signal_tx: broadcast::Sender<String>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Ok(ws) = accept_hdr_async(
        stream,
        |_req: &tokio_tungstenite::tungstenite::handshake::server::Request, resp| Ok(resp),
    )
    .await
    else {
        return;
    };
    let (mut sink, mut source) = ws.split();
    let mut rx = signal_tx.subscribe();

    let send_task = tokio::spawn(async move {
        while let Ok(msg) = rx.recv().await {
            if sink.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = source.next().await {
        if let Message::Text(text) = msg {
            let _ = signal_tx.send(text);
        }
    }
    send_task.abort();
}

struct PrefixedStream<S> {
    prefix: Vec<u8>,
    pos: usize,
    inner: S,
}

impl<S: AsyncRead + Unpin> AsyncRead for PrefixedStream<S> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        if self.pos < self.prefix.len() {
            let remaining = &self.prefix[self.pos..];
            let to_copy = remaining.len().min(buf.remaining());
            buf.put_slice(&remaining[..to_copy]);
            self.pos += to_copy;
            return std::task::Poll::Ready(Ok(()));
        }
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for PrefixedStream<S> {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        std::pin::Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_self_signed_tls_for_lan_ip() {
        let cfg = build_self_signed_tls("192.168.1.42");
        assert!(cfg.is_ok());
    }

    #[test]
    fn generates_offline_qr_svg() {
        let svg = build_qr_svg("https://192.168.1.42:8443/cam?token=abcd1234");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
    }
}
