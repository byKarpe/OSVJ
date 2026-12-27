//! Grabación de la salida a MP4 usando `ffmpeg` como codificador.
//!
//! # Responsabilidad
//!
//! Capturar los frames RGBA que ya compone el motor y escribirlos a un MP4 H.264
//! sin bloquear la UI. `ffmpeg` recibe los frames por `stdin` en formato
//! `rawvideo`, así que no hace falta ninguna librería de codificación.
//!
//! # Reglas
//!
//! - Depende de `render-graph` y `video-io`.
//! - La escritura es síncrona sobre la tubería: si `ffmpeg` no consume, se
//!   detecta y se detiene la grabación en vez de congelar el render.
//! - Sin `ffmpeg` disponible no se puede grabar; se informa con un error claro.
//! - El archivo solo se considera válido al cerrar `stdin` y esperar a `ffmpeg`.

use render_graph::Frame;
use std::borrow::Cow;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Instant;

/// Argumentos de `ffmpeg` para codificar la tubería de frames.
#[must_use]
pub fn ffmpeg_args(width: u32, height: u32, fps: f32, output: &Path) -> Vec<String> {
    vec![
        "-y".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-f".to_owned(),
        "rawvideo".to_owned(),
        "-pixel_format".to_owned(),
        "rgba".to_owned(),
        "-video_size".to_owned(),
        format!("{width}x{height}"),
        "-framerate".to_owned(),
        format!("{fps:.3}"),
        "-i".to_owned(),
        "-".to_owned(),
        "-an".to_owned(),
        "-c:v".to_owned(),
        "libx264".to_owned(),
        "-preset".to_owned(),
        "veryfast".to_owned(),
        "-crf".to_owned(),
        "20".to_owned(),
        "-pix_fmt".to_owned(),
        "yuv420p".to_owned(),
        "-movflags".to_owned(),
        "+faststart".to_owned(),
        output.display().to_string(),
    ]
}

/// Grabador de una salida.
pub struct Recorder {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    path: Option<PathBuf>,
    width: u32,
    height: u32,
    fps: f32,
    started: Option<Instant>,
    frames: u64,
    error: Option<String>,
}

impl Recorder {
    /// Crea el grabador sin empezar.
    #[must_use]
    pub fn new() -> Self {
        Self {
            child: None,
            stdin: None,
            path: None,
            width: 0,
            height: 0,
            fps: 30.0,
            started: None,
            frames: 0,
            error: None,
        }
    }

    /// Empieza a grabar en `path` con el tamaño y ritmo indicados.
    pub fn start(&mut self, path: &Path, width: u32, height: u32, fps: f32) -> Result<(), String> {
        self.stop();
        if width == 0 || height == 0 {
            return Err("grabación: el lienzo está vacío".to_owned());
        }
        let ffmpeg = video_io::ffmpeg_path().ok_or_else(|| {
            "grabación: no se encontró ffmpeg (coloca ffmpeg.exe junto a OSVJ.exe)".to_owned()
        })?;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("grabación: no se pudo crear la carpeta: {e}"))?;
        }
        let fps = fps.clamp(1.0, 120.0);
        let args = ffmpeg_args(width, height, fps, path);
        let mut command = Command::new(&ffmpeg);
        command
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("grabación: no se pudo arrancar ffmpeg: {e}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "grabación: ffmpeg no aceptó la entrada".to_owned())?;
        self.child = Some(child);
        self.stdin = Some(stdin);
        self.path = Some(path.to_path_buf());
        self.width = width;
        self.height = height;
        self.fps = fps;
        self.started = Some(Instant::now());
        self.frames = 0;
        self.error = None;
        log::info!(
            "grabación: {} a {width}x{height} @ {fps:.0} fps",
            path.display()
        );
        Ok(())
    }

    /// ¿Está grabando?
    #[must_use]
    pub fn is_recording(&self) -> bool {
        self.stdin.is_some()
    }

    /// Ruta del archivo en curso.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Tiempo transcurrido desde el inicio.
    #[must_use]
    pub fn elapsed(&self) -> std::time::Duration {
        self.started
            .map_or(std::time::Duration::ZERO, |i| i.elapsed())
    }

    /// Frames escritos.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Ritmo configurado.
    #[must_use]
    pub fn fps(&self) -> f32 {
        self.fps
    }

    /// Último error.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Escribe un frame. Si el tamaño no coincide, se escala por vecino más próximo.
    ///
    /// El vídeo se mantiene a la duración real: si el render va por debajo de los
    /// FPS configurados, el frame se repite; si va por encima, se descartan las
    /// llamadas que no corresponden a un frame nuevo.
    pub fn push(&mut self, frame: &Frame) -> Result<(), String> {
        let started = self.started;
        let fps = f64::from(self.fps);
        let frames = self.frames;
        let Some(stdin) = self.stdin.as_mut() else {
            return Ok(());
        };
        let desired = started.map_or(0, |start| (start.elapsed().as_secs_f64() * fps) as u64);
        let copies = if frames == 0 {
            1
        } else {
            desired.saturating_sub(frames).min(30)
        };
        if copies == 0 {
            return Ok(());
        }
        let data: Cow<'_, [u8]> = if frame.width == self.width && frame.height == self.height {
            Cow::Borrowed(&frame.data)
        } else {
            Cow::Owned(resize_nearest(frame, self.width, self.height))
        };
        for _ in 0..copies {
            stdin
                .write_all(&data)
                .map_err(|e| format!("grabación: la tubería se cerró: {e}"))?;
            self.frames += 1;
        }
        Ok(())
    }

    /// Detiene la grabación y espera a que `ffmpeg` cierre el archivo.
    ///
    /// Devuelve la ruta del MP4 cuando termina correctamente.
    pub fn stop(&mut self) -> Option<PathBuf> {
        self.stdin.take();
        let mut child = self.child.take()?;
        let status = child.wait();
        let path = self.path.take();
        match status {
            Ok(status) if status.success() && self.frames > 0 => {
                log::info!(
                    "grabación: {} frames escritos en {}",
                    self.frames,
                    path.as_ref()
                        .map_or_else(String::new, |p| p.display().to_string())
                );
                if path.is_some() {
                    self.error = None;
                }
                path
            }
            Ok(status) => {
                self.error = Some(format!(
                    "grabación: ffmpeg terminó con {status} tras {} frames",
                    self.frames
                ));
                log::warn!("{}", self.error.as_deref().unwrap_or_default());
                None
            }
            Err(err) => {
                self.error = Some(format!("grabación: no se pudo cerrar ffmpeg: {err}"));
                None
            }
        }
    }
}

impl Default for Recorder {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Escala un frame RGBA por vecino más próximo (solo para tamaños distintos).
fn resize_nearest(frame: &Frame, width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0u8; (width as usize) * (height as usize) * 4];
    if frame.width == 0 || frame.height == 0 {
        return out;
    }
    let src_w = frame.width as usize;
    let src_h = frame.height as usize;
    for y in 0..height as usize {
        let sy = (y * src_h / height as usize).min(src_h - 1);
        for x in 0..width as usize {
            let sx = (x * src_w / width as usize).min(src_w - 1);
            let src = (sy * src_w + sx) * 4;
            let dst = (y * width as usize + x) * 4;
            out[dst..dst + 4].copy_from_slice(&frame.data[src..src + 4]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_encode_size_and_output() {
        let args = ffmpeg_args(1280, 720, 30.0, Path::new("salida.mp4"));
        let joined = args.join(" ");
        assert!(joined.contains("-f rawvideo"));
        assert!(joined.contains("-video_size 1280x720"));
        assert!(joined.contains("-framerate 30.000"));
        assert!(joined.ends_with("salida.mp4"));
        assert!(joined.contains("libx264"));
    }

    #[test]
    fn nearest_resize_keeps_geometry() {
        let frame = Frame::black(4, 2);
        let data = resize_nearest(&frame, 8, 4);
        assert_eq!(data.len(), 8 * 4 * 4);
    }
}
