//! Reloj monotónico, BPM, beat/bar y cuantización del transporte.
//!
//! # Responsabilidad
//!
//! Ser la única fuente de tiempo musical del producto. Convierte entre beats y
//! segundos sin acumular deriva y calcula el siguiente límite de cuantización.
//!
//! # Reglas
//!
//! - Depende solo de `diagnostics`.
//! - El reloj de la UI nunca sincroniza nada: la UI consulta este reloj.
//! - No se usa coma flotante acumulativa: la posición se recalcula siempre desde
//!   un ancla y un instante monotónico.

use project_model::Quantize;
use std::time::{Duration, Instant};

/// Tempo mínimo y máximo aceptados.
pub const MIN_BPM: f64 = 40.0;
/// Tempo mínimo y máximo aceptados.
pub const MAX_BPM: f64 = 240.0;

/// Reloj musical del producto.
#[derive(Debug, Clone)]
pub struct Transport {
    bpm: f64,
    playing: bool,
    anchor_beat: f64,
    anchor_time: Instant,
    taps: Vec<Instant>,
    quantize: Quantize,
    beats_per_bar: f64,
}

impl Transport {
    /// Crea un transporte parado en el beat 0.
    #[must_use]
    pub fn new(bpm: f64, quantize: Quantize) -> Self {
        Self {
            bpm: bpm.clamp(MIN_BPM, MAX_BPM),
            playing: false,
            anchor_beat: 0.0,
            anchor_time: Instant::now(),
            taps: Vec::new(),
            quantize,
            beats_per_bar: 4.0,
        }
    }

    /// Tempo actual en BPM.
    #[must_use]
    pub fn bpm(&self) -> f64 {
        self.bpm
    }

    /// Indica si el reloj avanza.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Cuantización activa.
    #[must_use]
    pub fn quantize(&self) -> Quantize {
        self.quantize
    }

    /// Segundos por beat.
    #[must_use]
    pub fn seconds_per_beat(&self) -> f64 {
        60.0 / self.bpm
    }

    /// Posición musical en beats.
    #[must_use]
    pub fn beat_at(&self, now: Instant) -> f64 {
        if !self.playing {
            return self.anchor_beat;
        }
        let elapsed = now
            .saturating_duration_since(self.anchor_time)
            .as_secs_f64();
        self.anchor_beat + elapsed / self.seconds_per_beat()
    }

    /// Posición musical ahora.
    #[must_use]
    pub fn beat(&self) -> f64 {
        self.beat_at(Instant::now())
    }

    /// Fase dentro del compás, 0 .. 1.
    #[must_use]
    pub fn bar_phase(&self) -> f32 {
        let beat = self.beat();
        let bar = (beat % self.beats_per_bar) / self.beats_per_bar;
        bar as f32
    }

    /// Cambia el tempo conservando la posición musical actual.
    pub fn set_bpm(&mut self, bpm: f64) {
        let bpm = bpm.clamp(MIN_BPM, MAX_BPM);
        let now = Instant::now();
        let beat = self.beat_at(now);
        self.anchor_beat = beat;
        self.anchor_time = now;
        self.bpm = bpm;
        self.taps.clear();
    }

    /// Cambia la cuantización.
    pub fn set_quantize(&mut self, quantize: Quantize) {
        self.quantize = quantize;
    }

    /// Arranca el reloj desde donde esté.
    pub fn play(&mut self) {
        if !self.playing {
            self.anchor_time = Instant::now();
            self.playing = true;
        }
    }

    /// Pausa el reloj congelando la posición.
    pub fn pause(&mut self) {
        if self.playing {
            let now = Instant::now();
            self.anchor_beat = self.beat_at(now);
            self.playing = false;
        }
    }

    /// Alterna reproducción.
    pub fn toggle(&mut self) {
        if self.playing {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Detiene y vuelve al inicio.
    pub fn stop(&mut self) {
        self.playing = false;
        self.anchor_beat = 0.0;
        self.anchor_time = Instant::now();
    }

    /// Siguiente límite de cuantización en beats, estrictamente posterior al
    /// beat actual. `None` si la cuantización está desactivada.
    #[must_use]
    pub fn next_boundary(&self, now: Instant) -> Option<f64> {
        let step = self.quantize.beats()?;
        let beat = self.beat_at(now);
        Some(((beat / step).floor() + 1.0) * step)
    }

    /// Tap tempo. Devuelve el BPM calculado cuando hay al menos dos toques.
    pub fn tap(&mut self, now: Instant) -> Option<f64> {
        if let Some(last) = self.taps.last()
            && now.saturating_duration_since(*last) > Duration::from_secs(3)
        {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 5 {
            self.taps.remove(0);
        }
        if self.taps.len() < 2 {
            return None;
        }
        let intervals: Vec<f64> = self
            .taps
            .windows(2)
            .map(|w| w[1].saturating_duration_since(w[0]).as_secs_f64())
            .filter(|s| *s > 0.05)
            .collect();
        if intervals.is_empty() {
            return None;
        }
        let mean = intervals.iter().sum::<f64>() / intervals.len() as f64;
        let bpm = (60.0 / mean).clamp(MIN_BPM, MAX_BPM);
        let now = Instant::now();
        self.anchor_beat = self.beat_at(now);
        self.anchor_time = now;
        self.bpm = bpm;
        Some(self.bpm)
    }

    /// Número de toques registrados para tap tempo.
    #[must_use]
    pub fn tap_count(&self) -> usize {
        self.taps.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn beat_advances_with_time() {
        let mut t = Transport::new(120.0, Quantize::Off);
        let start = Instant::now();
        t.play();
        assert!(approx(t.beat_at(start), 0.0, 0.01));
        assert!(approx(t.beat_at(start + Duration::from_secs(1)), 2.0, 0.01));
        assert!(approx(
            t.beat_at(start + Duration::from_millis(2500)),
            5.0,
            0.01
        ));
    }

    #[test]
    fn pause_freezes_position() {
        let mut t = Transport::new(120.0, Quantize::Off);
        t.play();
        std::thread::sleep(Duration::from_millis(120));
        let beat = t.beat();
        t.pause();
        std::thread::sleep(Duration::from_millis(30));
        assert!((t.beat() - beat).abs() < 0.05);
    }

    #[test]
    fn quantize_boundary_moves_forward() {
        let mut t = Transport::new(120.0, Quantize::Bar);
        t.play();
        let now = Instant::now();
        let boundary = t.next_boundary(now).unwrap();
        assert!(boundary > t.beat_at(now));
        assert!((boundary % 4.0).abs() < 1e-9);
    }

    #[test]
    fn changing_bpm_keeps_beat() {
        let mut t = Transport::new(120.0, Quantize::Off);
        t.play();
        std::thread::sleep(Duration::from_millis(20));
        let before = t.beat();
        t.set_bpm(60.0);
        let after = t.beat();
        assert!((before - after).abs() < 0.1);
        assert!((t.bpm() - 60.0).abs() < 1e-9);
    }

    #[test]
    fn tap_tempo_estimates_bpm() {
        let mut t = Transport::new(120.0, Quantize::Off);
        let base = Instant::now();
        let mut bpm = None;
        for i in 0..5 {
            bpm = t.tap(base + Duration::from_millis(500 * i));
        }
        let bpm = bpm.unwrap();
        assert!(approx(bpm, 120.0, 1.0), "bpm = {bpm}");
    }
}
