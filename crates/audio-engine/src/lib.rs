//! Motor de audio: reproducción de pistas sincronizada con el transporte y
//! análisis de espectro en tiempo real.
//!
//! # Responsabilidad
//!
//! Reproducir ficheros de audio (MP3, WAV, FLAC, OGG) en paralelo con la
//! composición visual, con una pista por capa, volumen y velocidad ajustables.
//! Cada pista se envuelve en un analizador que calcula ocho bandas de espectro
//! y un nivel global sin bloquear el hilo de UI.
//!
//! # Reglas
//!
//! - Depende de `rodio` y `rustfft`.
//! - Si no hay dispositivo de salida, el motor queda en silencio y el resto del
//!   producto sigue funcionando.
//! - Nunca se bloquea el hilo de UI: `rodio` mezcla en su propio hilo de audio.

use rodio::{ChannelCount, Decoder, OutputStream, OutputStreamBuilder, SampleRate, Sink, Source};
use rustfft::Fft;
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Número de bandas del analizador.
pub const BANDS: usize = 8;

const FFT_SIZE: usize = 1024;
const HOP: usize = 512;

/// Estado compartido del análisis.
#[derive(Debug, Clone, Copy, Default)]
struct Analysis {
    bands: [f32; BANDS],
    level: f32,
}

/// Envuelve una fuente de audio y calcula su espectro mientras suena.
struct AnalyzerSource<S> {
    inner: S,
    analysis: Arc<Mutex<Analysis>>,
    channels: u16,
    sample_rate: u32,
    mono: Vec<f32>,
    channel_sum: f32,
    channel_index: u16,
    fft: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex<f32>>,
    window: Vec<f32>,
}

impl<S: Source> AnalyzerSource<S> {
    fn new(inner: S, analysis: Arc<Mutex<Analysis>>) -> Self {
        let channels = inner.channels().max(1);
        let sample_rate = inner.sample_rate().max(8_000);
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let window = (0..FFT_SIZE)
            .map(|i| {
                let phase = std::f32::consts::TAU * i as f32 / (FFT_SIZE - 1) as f32;
                0.5 - 0.5 * phase.cos()
            })
            .collect();
        Self {
            inner,
            analysis,
            channels,
            sample_rate,
            mono: Vec::with_capacity(FFT_SIZE),
            channel_sum: 0.0,
            channel_index: 0,
            fft,
            scratch: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            window,
        }
    }

    fn feed(&mut self, sample: f32) {
        self.channel_sum += sample;
        self.channel_index += 1;
        if self.channel_index < self.channels {
            return;
        }
        let mono = self.channel_sum / f32::from(self.channels);
        self.channel_sum = 0.0;
        self.channel_index = 0;
        self.mono.push(mono);
        if self.mono.len() >= FFT_SIZE {
            self.analyze();
            self.mono.drain(..HOP);
        }
    }

    fn analyze(&mut self) {
        let rms = (self.mono.iter().map(|s| s * s).sum::<f32>() / FFT_SIZE as f32).sqrt();
        for (slot, (sample, window)) in self
            .scratch
            .iter_mut()
            .zip(self.mono.iter().zip(&self.window))
        {
            *slot = Complex::new(sample * window, 0.0);
        }
        self.fft.process(&mut self.scratch);

        let mut bands = [0.0_f32; BANDS];
        let nyquist = self.sample_rate as f32 * 0.5;
        let min_freq = 40.0_f32;
        let max_freq = nyquist.min(18_000.0);
        let ratio = (max_freq / min_freq).powf(1.0 / BANDS as f32);
        for (index, band) in bands.iter_mut().enumerate() {
            let low = min_freq * ratio.powi(index as i32);
            let high = min_freq * ratio.powi(index as i32 + 1);
            let bin_low = ((low / nyquist) * FFT_SIZE as f32 * 0.5).floor() as usize;
            let bin_high = (((high / nyquist) * FFT_SIZE as f32 * 0.5).ceil() as usize)
                .min(FFT_SIZE / 2)
                .max(bin_low + 1);
            let mut power = 0.0;
            let mut count = 0;
            for bin in self.scratch.iter().take(bin_high).skip(bin_low) {
                power += bin.norm_sqr();
                count += 1;
            }
            let magnitude = (power / count.max(1) as f32).sqrt() / (FFT_SIZE as f32 * 0.5);
            *band = (magnitude * 6.0).min(1.0).sqrt();
        }

        let level = (rms * 2.5).clamp(0.0, 1.0);
        if let Ok(mut analysis) = self.analysis.lock() {
            for (band, new) in analysis.bands.iter_mut().zip(bands) {
                *band = *band * 0.55 + new * 0.45;
            }
            analysis.level = analysis.level * 0.55 + level * 0.45;
        }
    }
}

impl<S: Source> Iterator for AnalyzerSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.inner.next()?;
        self.feed(sample);
        Some(sample)
    }
}

impl<S: Source> Source for AnalyzerSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        self.inner.total_duration()
    }
}

/// Reproductor de audio por capa.
pub struct AudioEngine {
    stream: Option<OutputStream>,
    sinks: HashMap<usize, Sink>,
    analysis: Arc<Mutex<Analysis>>,
    playing: bool,
    last_error: Option<String>,
}

impl AudioEngine {
    /// Crea el motor. El dispositivo se abre de forma perezosa al primer clip.
    #[must_use]
    pub fn new() -> Self {
        Self {
            stream: None,
            sinks: HashMap::new(),
            analysis: Arc::new(Mutex::new(Analysis::default())),
            playing: true,
            last_error: None,
        }
    }

    /// Abre el dispositivo si hace falta.
    fn stream(&mut self) -> Result<&OutputStream, String> {
        if self.stream.is_none() {
            match OutputStreamBuilder::open_default_stream() {
                Ok(mut stream) => {
                    stream.log_on_drop(false);
                    self.stream = Some(stream);
                    log::info!("audio: dispositivo de salida abierto");
                }
                Err(err) => {
                    let text = format!("sin dispositivo de audio: {err}");
                    self.last_error = Some(text.clone());
                    log::warn!("{text}");
                    return Err(text);
                }
            }
        }
        self.stream
            .as_ref()
            .ok_or_else(|| "sin dispositivo de audio".to_owned())
    }

    /// Arranca (o reinicia) la pista de una capa.
    pub fn play(
        &mut self,
        layer: usize,
        path: &Path,
        looping: bool,
        speed: f32,
        volume: f32,
    ) -> Result<(), String> {
        self.stop(layer);
        let file = File::open(path).map_err(|e| format!("no se pudo abrir el audio: {e}"))?;
        let decoder = Decoder::try_from(BufReader::new(file))
            .map_err(|e| format!("no se pudo decodificar el audio: {e}"))?;
        let stream = self.stream()?;
        let sink = Sink::connect_new(stream.mixer());
        if looping {
            let source = AnalyzerSource::new(decoder.repeat_infinite(), self.analysis.clone());
            sink.append(source);
        } else {
            let source = AnalyzerSource::new(decoder, self.analysis.clone());
            sink.append(source);
        }
        sink.set_speed(speed.clamp(0.1, 4.0));
        sink.set_volume(volume.clamp(0.0, 1.0));
        sink.play();
        self.sinks.insert(layer, sink);
        self.last_error = None;
        log::info!("audio: capa {} reproduce {}", layer + 1, path.display());
        Ok(())
    }

    /// Detiene la pista de una capa.
    pub fn stop(&mut self, layer: usize) {
        if let Some(sink) = self.sinks.remove(&layer) {
            sink.stop();
        }
    }

    /// Detiene todas las pistas.
    pub fn stop_all(&mut self) {
        for (_, sink) in self.sinks.drain() {
            sink.stop();
        }
    }

    /// Ajusta volumen, velocidad y estado de reproducción.
    ///
    /// `params` contiene `(capa, volumen, velocidad)` para las capas con audio
    /// activo. Las pistas que ya no aparecen se pausan.
    pub fn sync(&mut self, playing: bool, params: &[(usize, f32, f32)]) {
        self.playing = playing;
        for (layer, sink) in &self.sinks {
            let param = params.iter().find(|(l, _, _)| l == layer);
            match param {
                Some((_, volume, speed)) => {
                    sink.set_volume(volume.clamp(0.0, 1.0));
                    sink.set_speed(speed.clamp(0.1, 4.0));
                    if playing {
                        sink.play();
                    } else {
                        sink.pause();
                    }
                }
                None => sink.pause(),
            }
        }
    }

    /// Bandas de espectro normalizadas (graves a agudos).
    #[must_use]
    pub fn bands(&self) -> [f32; BANDS] {
        let mut analysis = self
            .analysis
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !self.playing || self.sinks.is_empty() {
            for band in &mut analysis.bands {
                *band *= 0.82;
            }
            analysis.level *= 0.82;
        }
        analysis.bands
    }

    /// Nivel global 0 .. 1.
    #[must_use]
    pub fn level(&self) -> f32 {
        let mut analysis = self
            .analysis
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !self.playing || self.sinks.is_empty() {
            analysis.level *= 0.82;
        }
        analysis.level
    }

    /// Número de pistas sonando.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.sinks.len()
    }

    /// Último error de audio, si lo hubo.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}
