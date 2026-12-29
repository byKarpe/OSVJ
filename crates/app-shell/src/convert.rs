//! Conversión integrada de vídeo a DXV3 en segundo plano.
//!
//! La interfaz lanza el trabajo y sigue el progreso sin bloquear. El archivo
//! resultante es un `.mov` con texturas DXT1/DXT5 que reproduce el `ffmpeg`
//! incluido y, por tanto, OSVJ. Los trabajos se encolan para no saturar la CPU
//! cuando se importan varios vídeos a la vez.

use crate::i18n::t;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Espacio mínimo libre antes de lanzar una conversión (1,5 GB).
const MIN_FREE_BYTES: u64 = 1_500_000_000;

/// Busca el primer ancestro existente y consulta su espacio libre.
fn free_space_for(path: &Path) -> Option<u64> {
    let mut current = Some(path);
    while let Some(candidate) = current {
        if candidate.exists() {
            return crate::resources::free_space(candidate);
        }
        current = candidate.parent();
    }
    None
}

/// Resultado de un trabajo terminado.
pub struct JobOutcome {
    /// Archivo original.
    pub input: PathBuf,
    /// Archivo DXV3 generado (o que se intentó generar).
    pub output: PathBuf,
    /// `true` si la conversión la lanzó la importación automática.
    pub auto: bool,
    /// Texto de éxito o error.
    pub result: Result<String, String>,
}

struct Pending {
    input: PathBuf,
    output: PathBuf,
    fps: f32,
    dxt5: bool,
    target: Option<(u32, u32)>,
    auto: bool,
}

/// Trabajo de conversión activo o último resultado.
pub struct Converter {
    /// Fotogramas por segundo de salida.
    pub fps: f32,
    /// Conservar alfa (DXT5) al convertir.
    pub dxt5: bool,
    /// Altura máxima del DXV3 resultante; 0 conserva el tamaño original.
    pub max_height: u32,
    /// Hay una conversión en curso.
    pub running: bool,
    /// Se permite arrancar trabajo nuevo (falso durante una sesión en vivo).
    idle: bool,
    /// Fotogramas escritos hasta ahora.
    pub progress: Arc<AtomicU64>,
    /// Archivo de entrada del trabajo actual.
    pub input: Option<PathBuf>,
    /// Archivo de salida del trabajo actual.
    pub output: Option<PathBuf>,
    started: Option<Instant>,
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<JobOutcome>>>,
    thread: Option<std::thread::JoinHandle<()>>,
    queue: VecDeque<Pending>,
}

impl Default for Converter {
    fn default() -> Self {
        Self {
            fps: 60.0,
            dxt5: false,
            max_height: 720,
            running: false,
            idle: true,
            progress: Arc::new(AtomicU64::new(0)),
            input: None,
            output: None,
            started: None,
            cancel: Arc::new(AtomicBool::new(false)),
            result: Arc::new(Mutex::new(None)),
            thread: None,
            queue: VecDeque::new(),
        }
    }
}

impl Converter {
    /// Tamaño máximo de salida a partir de la altura configurada.
    fn target(&self) -> Option<(u32, u32)> {
        (self.max_height > 0).then_some((16_384, self.max_height.max(180)))
    }

    /// Arranca una conversión. Devuelve error solo si no se puede ni empezar.
    pub fn start(&mut self, input: PathBuf, output: PathBuf) -> Result<(), String> {
        self.enqueue(input, output, self.fps, self.dxt5, self.target())
    }

    /// Encola una conversión manual de un vídeo concreto con los ajustes actuales.
    ///
    /// El resultado se añade a la biblioteca en lugar de sustituir al original.
    pub fn enqueue_manual(&mut self, input: PathBuf, output: PathBuf) -> Result<(), String> {
        let target = self.target();
        self.push(input, output, self.fps, self.dxt5, target, false)
    }

    /// Encola una conversión manual (se añade a la biblioteca al terminar).
    #[allow(dead_code)]
    pub fn enqueue(
        &mut self,
        input: PathBuf,
        output: PathBuf,
        fps: f32,
        dxt5: bool,
        target: Option<(u32, u32)>,
    ) -> Result<(), String> {
        self.push(input, output, fps, dxt5, target, false)
    }

    /// Encola una conversión automática (sustituye el vídeo original).
    pub fn enqueue_auto(&mut self, input: PathBuf, output: PathBuf) -> Result<(), String> {
        let target = self.target();
        self.push(input, output, self.fps, self.dxt5, target, true)
    }

    fn push(
        &mut self,
        input: PathBuf,
        output: PathBuf,
        fps: f32,
        dxt5: bool,
        target: Option<(u32, u32)>,
        auto: bool,
    ) -> Result<(), String> {
        if video_io::ffmpeg_path().is_none() {
            return Err(t("ffmpeg no encontrado").to_owned());
        }
        if let Some(free) = free_space_for(&output)
            && free < MIN_FREE_BYTES
        {
            return Err(crate::trf!(
                "espacio insuficiente en disco ({:.1} GB libres); DXV3 ocupa bastante más que el original",
                free as f64 / 1_000_000_000.0
            ));
        }
        self.queue.push_back(Pending {
            input,
            output,
            fps: fps.clamp(1.0, 240.0),
            dxt5,
            target,
            auto,
        });
        self.start_next();
        Ok(())
    }

    /// Número de trabajos esperando (sin contar el activo).
    #[must_use]
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Permite o pausa el arranque de trabajos nuevos.
    ///
    /// Se pausa mientras hay una sesión en vivo (transporte sonando o
    /// grabación): convertir consume CPU y no debe robar fotogramas al show.
    pub fn set_idle(&mut self, idle: bool) {
        let was_idle = self.idle;
        self.idle = idle;
        if idle && !was_idle {
            self.start_next();
        }
    }

    /// Indica si se permite arrancar trabajo nuevo.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// Cancela el trabajo en curso y vacía la cola.
    pub fn cancel(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.queue.clear();
    }

    fn start_next(&mut self) {
        if self.running || !self.idle {
            return;
        }
        let Some(job) = self.queue.pop_front() else {
            return;
        };
        let Some(ffmpeg) = video_io::ffmpeg_path() else {
            return;
        };
        self.running = true;
        self.progress.store(0, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.result = Arc::new(Mutex::new(None));
        self.started = Some(Instant::now());
        self.input = Some(job.input.clone());
        self.output = Some(job.output.clone());

        let progress = Arc::clone(&self.progress);
        let cancel = Arc::clone(&self.cancel);
        let result = Arc::clone(&self.result);
        let input = job.input.clone();
        let output = job.output.clone();
        let auto = job.auto;
        let handle = std::thread::Builder::new()
            .name(t("osvj-dxv").to_owned())
            .spawn(move || {
                let outcome = dxv::convert_resized(
                    &ffmpeg,
                    &input,
                    &output,
                    job.fps,
                    job.dxt5,
                    job.target,
                    &cancel,
                    |frames| progress.store(frames, Ordering::Relaxed),
                )
                .map(|summary| {
                    crate::trf!(
                        "DXV3 listo: {} · {}×{} · {} fotogramas · {:.1} MB",
                        output.display(),
                        summary.width,
                        summary.height,
                        summary.frames,
                        summary.bytes as f64 / 1_048_576.0
                    )
                });
                if let Ok(mut slot) = result.lock() {
                    *slot = Some(JobOutcome {
                        input,
                        output,
                        auto,
                        result: outcome,
                    });
                }
            });
        match handle {
            Ok(handle) => self.thread = Some(handle),
            Err(err) => {
                self.running = false;
                self.started = None;
                if let Ok(mut slot) = self.result.lock() {
                    *slot = Some(JobOutcome {
                        input: job.input,
                        output: job.output,
                        auto,
                        result: Err(crate::trf!("no se pudo crear el hilo de conversión: {err}")),
                    });
                }
            }
        }
    }

    /// Recoge el resultado cuando el hilo termina y arranca el siguiente.
    pub fn poll(&mut self) -> Option<JobOutcome> {
        if !self.running {
            return None;
        }
        let outcome = self.result.lock().ok().and_then(|mut slot| slot.take());
        if outcome.is_some() {
            self.running = false;
            self.thread = None;
            self.started = None;
            self.start_next();
        }
        outcome
    }

    /// Segundos transcurridos desde el inicio.
    #[must_use]
    pub fn elapsed(&self) -> f64 {
        self.started
            .map_or(0.0, |start| start.elapsed().as_secs_f64())
    }
}
