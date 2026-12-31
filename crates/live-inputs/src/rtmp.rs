//! Puente RTMP (Pull y Push) / RTSP / HLS de baja latencia para OSVJ.
//!
//! Lanza `ffmpeg` con flags de baja latencia generando un flujo MJPEG en memoria
//! servido por HTTP local (`http://127.0.0.1:<puerto>/stream.mjpg`), compatible
//! con `<img>` y `<canvas>` en WebView2 con latencia de ~150 ms.

use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Modo de entrada del stream de red.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamMode {
    /// OSVJ se conecta a una URL externa (`rtmp://`, `rtsp://`, `http(s)://...m3u8`).
    Pull,
    /// OSVJ escucha en un puerto RTMP local para recibir señal de OBS, cámaras o Larix.
    Push,
}

/// Información pública de un stream RTMP/RTSP activo.
#[derive(Debug, Clone, Serialize)]
pub struct LiveStreamInfo {
    /// Identificador único del stream.
    pub id: String,
    /// Nombre visible.
    pub name: String,
    /// Modo Pull o Push.
    pub mode: StreamMode,
    /// URL de origen (o URL RTMP para configurar en OBS si es Push).
    pub source_url: String,
    /// URL HTTP MJPEG local que consume la interfaz de OSVJ.
    pub local_url: String,
    /// Estado actual (`conectando`, `activo`, `error`).
    pub status: String,
}

struct ActiveStream {
    info: LiveStreamInfo,
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Drop for ActiveStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut c) = guard.take()
        {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Valida que una URL de entrada de red use un esquema permitido.
pub fn validate_stream_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("La URL del stream está vacía".to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    let ok = lower.starts_with("rtmp://")
        || lower.starts_with("rtmps://")
        || lower.starts_with("rtsp://")
        || lower.starts_with("rtsps://")
        || lower.starts_with("srt://")
        || lower.starts_with("http://")
        || lower.starts_with("https://");
    if !ok {
        return Err("Esquema no admitido. Usa rtmp://, rtsp://, srt:// o http(s)://".to_owned());
    }
    Ok(trimmed.to_owned())
}

/// Gestor de streams RTMP/RTSP activos.
#[derive(Default)]
pub struct RtmpBridgeManager {
    streams: Mutex<HashMap<String, ActiveStream>>,
    next_id: Mutex<u64>,
}

impl RtmpBridgeManager {
    /// Lista los streams activos.
    #[must_use]
    pub fn list(&self) -> Vec<LiveStreamInfo> {
        self.streams
            .lock()
            .map(|m| m.values().map(|s| s.info.clone()).collect())
            .unwrap_or_default()
    }

    /// Inicia un stream RTMP/RTSP en modo Pull.
    pub fn start_pull(&self, name: String, url: String) -> Result<LiveStreamInfo, String> {
        let valid_url = validate_stream_url(&url)?;
        self.spawn_stream(name, StreamMode::Pull, valid_url, None)
    }

    /// Inicia un receptor RTMP Push local (`rtmp://<LAN_IP>:<port>/live/<key>`).
    pub fn start_push(
        &self,
        name: String,
        port: u16,
        stream_key: String,
    ) -> Result<LiveStreamInfo, String> {
        let safe_port = if port < 1024 { 1935 } else { port };
        let key: String = stream_key
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(32)
            .collect();
        let key = if key.is_empty() {
            "osvj".to_owned()
        } else {
            key
        };
        let lan = crate::local_lan_ip();
        let display_url = format!("rtmp://{lan}:{safe_port}/live/{key}");
        let listen_url = format!("rtmp://0.0.0.0:{safe_port}/live/{key}");
        self.spawn_stream(name, StreamMode::Push, display_url, Some(listen_url))
    }

    /// Detiene y elimina un stream por ID.
    pub fn stop(&self, id: &str) -> bool {
        self.streams
            .lock()
            .map(|mut m| m.remove(id).is_some())
            .unwrap_or(false)
    }

    fn spawn_stream(
        &self,
        name: String,
        mode: StreamMode,
        display_url: String,
        listen_url: Option<String>,
    ) -> Result<LiveStreamInfo, String> {
        let ffmpeg = osvj_video_io::ffmpeg_path().ok_or_else(|| {
            "ffmpeg no encontrado para decodificar el stream RTMP/RTSP".to_owned()
        })?;

        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("no se pudo abrir puerto HTTP local para stream: {e}"))?;
        let http_port = listener
            .local_addr()
            .map_err(|e| format!("error obteniendo puerto local: {e}"))?
            .port();
        let _ = listener.set_nonblocking(true);

        let id = {
            let mut n = self.next_id.lock().unwrap_or_else(|e| e.into_inner());
            *n += 1;
            format!("stream-{}", *n)
        };
        let label = if name.trim().is_empty() {
            if mode == StreamMode::Push {
                "RTMP Push Local".to_owned()
            } else {
                format!("Stream {}", id)
            }
        } else {
            name.trim().to_owned()
        };

        type FrameSlot = Arc<Mutex<Option<(u64, Vec<u8>)>>>;
        let local_url = format!("http://127.0.0.1:{http_port}/stream.mjpg");
        let latest_jpeg: FrameSlot = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let child_slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

        // Hilo 1: FFmpeg -> parser SOI/EOI JPEG -> latest_jpeg
        let ff_stop = Arc::clone(&stop);
        let ff_frame = Arc::clone(&latest_jpeg);
        let ff_child = Arc::clone(&child_slot);
        let input_arg = listen_url.unwrap_or_else(|| display_url.clone());
        let is_push = mode == StreamMode::Push;

        let _ = thread::Builder::new()
            .name(format!("osvj-rtmp-ff-{id}"))
            .spawn(move || {
                while !ff_stop.load(Ordering::Relaxed) {
                    let mut cmd = Command::new(&ffmpeg);
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                        cmd.creation_flags(CREATE_NO_WINDOW);
                    }
                    cmd.args(["-hide_banner", "-loglevel", "error"]);
                    cmd.args(["-fflags", "nobuffer", "-flags", "low_delay"]);
                    if is_push {
                        cmd.args(["-listen", "1", "-f", "flv", "-i", &input_arg]);
                    } else {
                        if input_arg.to_ascii_lowercase().starts_with("rtsp://") {
                            cmd.args(["-rtsp_transport", "tcp"]);
                        }
                        cmd.args(["-i", &input_arg]);
                    }
                    cmd.args([
                        "-an",
                        "-vf",
                        "scale='min(1280,iw)':-2",
                        "-r",
                        "30",
                        "-q:v",
                        "5",
                        "-f",
                        "mjpeg",
                        "pipe:1",
                    ]);
                    cmd.stdout(Stdio::piped()).stderr(Stdio::null());

                    let Ok(mut child) = cmd.spawn() else {
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    };
                    let stdout = child.stdout.take();
                    if let Ok(mut slot) = ff_child.lock() {
                        *slot = Some(child);
                    }
                    if let Some(mut reader) = stdout {
                        read_mjpeg_frames(&mut reader, &ff_stop, &ff_frame);
                    }
                    if let Ok(mut slot) = ff_child.lock()
                        && let Some(mut c) = slot.take()
                    {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                    if !ff_stop.load(Ordering::Relaxed) {
                        thread::sleep(Duration::from_millis(800));
                    }
                }
            });

        // Hilo 2: Servidor HTTP MJPEG multipart en 127.0.0.1:<http_port>
        let srv_stop = Arc::clone(&stop);
        let srv_frame = Arc::clone(&latest_jpeg);
        let _ = thread::Builder::new()
            .name(format!("osvj-rtmp-http-{id}"))
            .spawn(move || {
                while !srv_stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let client_stop = Arc::clone(&srv_stop);
                            let client_frame = Arc::clone(&srv_frame);
                            let _ = thread::spawn(move || {
                                let _ = stream.set_nonblocking(false);
                                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                                let mut req_buf = [0u8; 512];
                                let _ = stream.read(&mut req_buf);
                                let header = "HTTP/1.1 200 OK\r\n\
                                    Content-Type: multipart/x-mixed-replace; boundary=osvjframe\r\n\
                                    Cache-Control: no-cache, no-store\r\n\
                                    Access-Control-Allow-Origin: *\r\n\
                                    Connection: close\r\n\r\n";
                                if stream.write_all(header.as_bytes()).is_err() {
                                    return;
                                }
                                let mut last_seq = 0u64;
                                while !client_stop.load(Ordering::Relaxed) {
                                    let next = client_frame.lock().ok().and_then(|g| {
                                        g.as_ref().and_then(|(seq, data)| {
                                            if *seq != last_seq {
                                                Some((*seq, data.clone()))
                                            } else {
                                                None
                                            }
                                        })
                                    });
                                    if let Some((seq, jpg)) = next {
                                        last_seq = seq;
                                        let part_head = format!(
                                            "--osvjframe\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n",
                                            jpg.len()
                                        );
                                        if stream.write_all(part_head.as_bytes()).is_err()
                                            || stream.write_all(&jpg).is_err()
                                            || stream.write_all(b"\r\n").is_err()
                                        {
                                            break;
                                        }
                                    } else {
                                        thread::sleep(Duration::from_millis(12));
                                    }
                                }
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(30));
                        }
                        Err(_) => break,
                    }
                }
            });

        let info = LiveStreamInfo {
            id: id.clone(),
            name: label,
            mode,
            source_url: display_url,
            local_url,
            status: "activo".to_owned(),
        };
        if let Ok(mut map) = self.streams.lock() {
            map.insert(
                id,
                ActiveStream {
                    info: info.clone(),
                    stop,
                    child: child_slot,
                },
            );
        }
        Ok(info)
    }
}

fn read_mjpeg_frames(
    reader: &mut impl Read,
    stop: &AtomicBool,
    latest: &Mutex<Option<(u64, Vec<u8>)>>,
) {
    let mut chunk = [0u8; 32 * 1024];
    let mut buf: Vec<u8> = Vec::with_capacity(256 * 1024);
    let mut seq = 0u64;

    while !stop.load(Ordering::Relaxed) {
        let Ok(n) = reader.read(&mut chunk) else {
            break;
        };
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        // Extrae fotogramas completos delimitados por SOI (FF D8) .. EOI (FF D9)
        loop {
            let Some(start) = buf.windows(2).position(|w| w == [0xFF, 0xD8]) else {
                if buf.len() > 2 * 1024 * 1024 {
                    buf.clear();
                }
                break;
            };
            if start > 0 {
                buf.drain(..start);
            }
            let Some(end_rel) = buf[2..].windows(2).position(|w| w == [0xFF, 0xD9]) else {
                break;
            };
            let end = 2 + end_rel + 2;
            let frame: Vec<u8> = buf.drain(..end).collect();
            seq += 1;
            if let Ok(mut guard) = latest.lock() {
                *guard = Some((seq, frame));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_supported_stream_schemes() {
        assert!(validate_stream_url("rtmp://192.168.1.50/live/cam1").is_ok());
        assert!(validate_stream_url("rtsp://admin:pass@192.168.1.10/h264").is_ok());
        assert!(validate_stream_url("https://example.com/live/index.m3u8").is_ok());
        assert!(validate_stream_url("file:///etc/passwd").is_err());
        assert!(validate_stream_url("").is_err());
    }
}
