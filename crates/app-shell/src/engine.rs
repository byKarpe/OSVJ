//! Motor de ejecución: disparos cuantizados, selección de frame por clip y
//! composición de capas.
//!
//! Este módulo no conoce egui. `--render-test` lo usa sin ventana.

use crate::media_cache::MediaBank;
use effects::apply_chain;
use project_model::{Clip, Composition, LfoTarget, MediaSource};
use render_graph::{Blend, Frame, Transform, draw_layer};
use std::borrow::Cow;
use std::time::Instant;
use transport::Transport;

/// Disparo pendiente de cuantización.
#[derive(Debug, Clone)]
pub struct Pending {
    /// Beat en el que debe aplicarse.
    pub at: f64,
    /// Capa destino.
    pub layer: usize,
    /// Columna destino.
    pub column: usize,
}

/// Estado efímero de reproducción. No se serializa.
#[derive(Debug, Default, Clone)]
pub struct Runtime {
    /// Columna activa por capa.
    pub active: Vec<Option<usize>>,
    /// Instante de inicio del clip activo por capa.
    pub started: Vec<Option<Instant>>,
    /// Instante de inicio de la transición de entrada por capa.
    pub fades: Vec<Option<Instant>>,
    /// Disparos esperando el siguiente límite musical.
    pub pending: Vec<Pending>,
    /// Capa en solo, si hay alguna.
    pub solo: Option<usize>,
    /// Siguiente beat del piloto automático.
    pub autopilot_next: Option<f64>,
    /// Última columna disparada por el piloto automático.
    pub autopilot_last: Option<usize>,
    /// Semilla del generador pseudoaleatorio del piloto automático.
    pub autopilot_seed: u64,
}

impl Runtime {
    /// Estado vacío para un número de capas.
    #[must_use]
    pub fn new(layers: usize) -> Self {
        Self {
            active: vec![None; layers],
            started: vec![None; layers],
            fades: vec![None; layers],
            pending: Vec::new(),
            solo: None,
            autopilot_next: None,
            autopilot_last: None,
            autopilot_seed: 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// Ajusta el estado al número de capas actual.
    pub fn resize(&mut self, layers: usize) {
        self.active.resize(layers, None);
        self.started.resize(layers, None);
        self.fades.resize(layers, None);
        self.pending.retain(|p| p.layer < layers);
        if self.solo.is_some_and(|s| s >= layers) {
            self.solo = None;
        }
    }

    /// Borra los disparos en espera.
    pub fn clear_pending(&mut self) {
        self.pending.clear();
    }

    /// Indica si hay disparos esperando.
    #[must_use]
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }
}

/// Activa un clip en una capa (sin cuantización).
pub fn activate(
    comp: &Composition,
    runtime: &mut Runtime,
    bank: &mut MediaBank,
    layer: usize,
    column: usize,
    now: Instant,
) -> Option<String> {
    let clip = comp.clip(layer, column)?;
    if layer >= runtime.active.len() {
        return None;
    }
    // Un mismo disparo repetido en el mismo instante (rebotes de la interfaz,
    // MIDI que repite, piloto automático) no debe reiniciar el vídeo: cada
    // reinicio mata y relanza ffmpeg y provoca un pico de CPU.
    if runtime.active[layer] == Some(column)
        && runtime.started[layer].is_some_and(|started| {
            now.saturating_duration_since(started) < std::time::Duration::from_millis(150)
        })
    {
        return None;
    }
    runtime.active[layer] = Some(column);
    runtime.started[layer] = Some(now);
    if let Some(slot) = runtime.fades.get_mut(layer) {
        *slot = (comp
            .layers
            .get(layer)
            .is_some_and(|l| l.transition.duration > 0.001))
        .then_some(now);
    }
    bank.stop_video(layer);
    bank.stop_audio(layer);

    match &clip.source {
        MediaSource::Video(_) => {
            if let Err(err) = bank.start_video(layer, &clip.source, clip.loop_play, clip.speed) {
                log::error!("vídeo: {err}");
                // No dejar la capa marcada como activa si no hay nada que mostrar.
                runtime.active[layer] = None;
                runtime.started[layer] = None;
                if let Some(slot) = runtime.fades.get_mut(layer) {
                    *slot = None;
                }
                return Some(err);
            }
        }
        MediaSource::Audio(_) => {
            let volume = comp
                .layers
                .get(layer)
                .map_or(1.0, |l| {
                    l.opacity
                        * comp.master_opacity
                        * crossfader_factor(l.crossfade, comp.crossfader)
                })
                .clamp(0.0, 1.0);
            if let Err(err) =
                bank.start_audio(layer, &clip.source, clip.loop_play, clip.speed, volume)
            {
                log::error!("audio: {err}");
                runtime.active[layer] = None;
                runtime.started[layer] = None;
                if let Some(slot) = runtime.fades.get_mut(layer) {
                    *slot = None;
                }
                return Some(err);
            }
        }
        _ => {}
    }
    None
}

/// Dispara una celda respetando la cuantización.
pub fn trigger_cell(
    comp: &Composition,
    transport: &Transport,
    runtime: &mut Runtime,
    bank: &mut MediaBank,
    layer: usize,
    column: usize,
    now: Instant,
) -> Option<String> {
    comp.clip(layer, column)?;
    runtime.pending.retain(|p| p.layer != layer);

    if let Some(at) = transport
        .next_boundary(now)
        .filter(|_| transport.is_playing())
    {
        runtime.pending.push(Pending { at, layer, column });
        None
    } else {
        activate(comp, runtime, bank, layer, column, now)
    }
}

/// Dispara una columna completa.
pub fn trigger_column(
    comp: &Composition,
    transport: &Transport,
    runtime: &mut Runtime,
    bank: &mut MediaBank,
    column: usize,
    now: Instant,
) -> Option<String> {
    let mut first_error = None;
    for layer in 0..comp.layers.len() {
        if comp.clip(layer, column).is_some()
            && let Some(err) = trigger_cell(comp, transport, runtime, bank, layer, column, now)
            && first_error.is_none()
        {
            first_error = Some(err);
        }
    }
    first_error
}

/// Aplica de inmediato todos los disparos en cola.
///
/// Se usa al pausar el transporte: un disparo que esperaba el siguiente tiempo
/// fuerte no debe perderse.
pub fn fire_pending_now(
    comp: &Composition,
    runtime: &mut Runtime,
    bank: &mut MediaBank,
    now: Instant,
) -> Vec<String> {
    let pending = std::mem::take(&mut runtime.pending);
    let mut errors = Vec::new();
    for item in pending {
        if let Some(err) = activate(comp, runtime, bank, item.layer, item.column, now) {
            errors.push(err);
        }
    }
    errors
}

/// Aplica los disparos cuyo instante musical ya ha llegado.
pub fn fire_due(
    comp: &Composition,
    transport: &Transport,
    runtime: &mut Runtime,
    bank: &mut MediaBank,
    now: Instant,
) -> Vec<String> {
    if runtime.pending.is_empty() {
        return Vec::new();
    }
    let beat = transport.beat_at(now);
    let mut due = Vec::new();
    let mut remaining = Vec::with_capacity(runtime.pending.len());
    for pending in runtime.pending.drain(..) {
        if pending.at <= beat + 1e-6 {
            due.push(pending);
        } else {
            remaining.push(pending);
        }
    }
    runtime.pending = remaining;

    let mut errors = Vec::new();
    for pending in due {
        if let Some(err) = activate(comp, runtime, bank, pending.layer, pending.column, now) {
            errors.push(err);
        }
    }
    errors
}

/// Detiene una capa.
pub fn clear_layer(runtime: &mut Runtime, bank: &mut MediaBank, layer: usize) {
    if let Some(slot) = runtime.active.get_mut(layer) {
        *slot = None;
    }
    if let Some(slot) = runtime.started.get_mut(layer) {
        *slot = None;
    }
    if let Some(slot) = runtime.fades.get_mut(layer) {
        *slot = None;
    }
    runtime.pending.retain(|p| p.layer != layer);
    bank.stop_video(layer);
    bank.stop_audio(layer);
}

/// Detiene todas las capas.
pub fn clear_all(runtime: &mut Runtime, bank: &mut MediaBank) {
    for i in 0..runtime.active.len() {
        clear_layer(runtime, bank, i);
    }
}

fn source_frame<'a>(
    clip: &Clip,
    elapsed: f32,
    bank: &'a MediaBank,
    layer: usize,
) -> Option<Cow<'a, Frame>> {
    match &clip.source {
        MediaSource::Builtin(kind) => Some(Cow::Owned(media_library::generate_builtin_with_bands(
            *kind,
            media_library::BUILTIN_WIDTH,
            media_library::BUILTIN_HEIGHT,
            elapsed,
            &bank.audio_bands(),
        ))),
        MediaSource::Video(_) => bank.video_frame(layer).map(Cow::Borrowed),
        MediaSource::Audio(_) => None,
        MediaSource::Image(_) | MediaSource::Animated(_) | MediaSource::Sequence { .. } => {
            let decoded = bank.get(&clip.source)?;
            if decoded.frames.is_empty() {
                return None;
            }
            if decoded.frames.len() == 1 {
                return Some(Cow::Borrowed(&decoded.frames[0]));
            }
            let total: u32 = decoded.delays_ms.iter().sum::<u32>().max(1);
            let elapsed_ms = (elapsed.max(0.0) * 1000.0) as u32;
            if !clip.loop_play && elapsed_ms >= total {
                return decoded.frames.last().map(Cow::Borrowed);
            }
            let t_ms = elapsed_ms % total;
            let mut acc = 0u32;
            for (index, delay) in decoded.delays_ms.iter().enumerate() {
                acc += (*delay).max(1);
                if t_ms < acc {
                    return decoded.frames.get(index).map(Cow::Borrowed);
                }
            }
            decoded.frames.last().map(Cow::Borrowed)
        }
    }
}

/// Aplica la máscara de una capa al alfa de su frame.
fn apply_mask(frame: &mut Frame, mask: &project_model::MaskConfig) {
    let w = frame.width as f32;
    let h = frame.height as f32;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let cx = mask.x.clamp(0.0, 1.0) * w;
    let cy = mask.y.clamp(0.0, 1.0) * h;
    let rx = (mask.size.clamp(0.05, 1.5) * w * 0.5).max(1.0);
    let ry = (mask.size.clamp(0.05, 1.5) * h * 0.5).max(1.0);
    let feather = mask.feather.clamp(0.0, 0.9);
    let ellipse = mask.shape == project_model::MaskShape::Ellipse;
    let invert = mask.invert;

    for (row, line) in frame
        .data
        .chunks_exact_mut((frame.width as usize) * 4)
        .enumerate()
    {
        let ny = ((row as f32 + 0.5) - cy) / ry;
        for (col, px) in line.chunks_exact_mut(4).enumerate() {
            let nx = ((col as f32 + 0.5) - cx) / rx;
            let distance = if ellipse {
                (nx * nx + ny * ny).sqrt()
            } else {
                nx.abs().max(ny.abs())
            };
            let mut visible = if feather > 0.0 {
                ((1.0 - distance) / feather).clamp(0.0, 1.0)
            } else if distance <= 1.0 {
                1.0
            } else {
                0.0
            };
            visible = visible * visible * (3.0 - 2.0 * visible);
            if invert {
                visible = 1.0 - visible;
            }
            px[3] = (f32::from(px[3]) * visible) as u8;
        }
    }
}

/// Factor de opacidad que impone el crossfader a una capa.
#[must_use]
pub fn crossfader_factor(side: project_model::CrossfaderSide, crossfader: f32) -> f32 {
    match side {
        project_model::CrossfaderSide::A => 1.0 - crossfader.clamp(0.0, 1.0),
        project_model::CrossfaderSide::B => crossfader.clamp(0.0, 1.0),
        project_model::CrossfaderSide::Off => 1.0,
    }
}

/// Capa ya procesada (decodificada, con efectos y máscara) lista para mezclar.
pub struct PreparedLayer<'a> {
    /// Imagen de la capa en este fotograma, si ya está en RGBA.
    pub frame: Option<Cow<'a, Frame>>,
    /// Textura DXV comprimida (DXT1/DXT5) para subir directamente a la GPU.
    pub compressed: Option<&'a dxv::CompressedFrame>,
    /// Transformación ya animada por el LFO.
    pub transform: Transform,
    /// Opacidad final (capa, máster, crossfader, transición y LFO).
    pub opacity: f32,
    /// Modo de mezcla.
    pub blend: project_model::BlendMode,
}

impl PreparedLayer<'_> {
    /// Dimensiones visibles de la capa.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        if let Some(frame) = &self.frame {
            (frame.width, frame.height)
        } else if let Some(compressed) = self.compressed {
            (compressed.width, compressed.height)
        } else {
            (0, 0)
        }
    }

    /// Dimensiones de la textura que se sube a la GPU.
    #[must_use]
    pub fn texture_size(&self) -> (u32, u32) {
        if let Some(frame) = &self.frame {
            (frame.width, frame.height)
        } else if let Some(compressed) = self.compressed {
            (compressed.texture_width, compressed.texture_height)
        } else {
            (0, 0)
        }
    }

    /// Copia RGBA bajo demanda (solo para la ruta de CPU).
    fn rgba_frame(&self) -> Option<Cow<'_, Frame>> {
        if let Some(frame) = &self.frame {
            return Some(Cow::Borrowed(frame.as_ref()));
        }
        let compressed = self.compressed?;
        Frame::from_rgba(compressed.width, compressed.height, compressed.to_rgba()).map(Cow::Owned)
    }
}

/// Prepara las capas activas aplicando efectos y máscaras, sin mezclarlas.
///
/// Separar la preparación permite que la mezcla final la haga la GPU sin
/// duplicar la decodificación ni los efectos.
pub fn prepare_layers<'a>(
    comp: &Composition,
    runtime: &Runtime,
    bank: &'a MediaBank,
    now: Instant,
    beat: f64,
    need_rgba: bool,
) -> Vec<PreparedLayer<'a>> {
    let mut prepared = Vec::with_capacity(comp.layers.len());

    for (index, layer) in comp.layers.iter().enumerate() {
        if !layer.visible {
            continue;
        }
        if let Some(solo) = runtime.solo
            && solo != index
        {
            continue;
        }
        let Some(column) = runtime.active.get(index).copied().flatten() else {
            continue;
        };
        let Some(clip) = layer.clips.get(column).and_then(Option::as_ref) else {
            continue;
        };
        let started = runtime.started.get(index).copied().flatten().unwrap_or(now);
        let elapsed =
            now.saturating_duration_since(started).as_secs_f32() * clip.speed.clamp(0.0, 8.0);

        let mut compressed: Option<&dxv::CompressedFrame> = None;
        let mut frame: Option<Cow<'a, Frame>> = match &clip.source {
            MediaSource::Video(_) => {
                let encoded = bank.video_compressed(index);
                if !need_rgba && let Some(encoded) = encoded {
                    compressed = Some(encoded);
                    None
                } else {
                    let frame = bank.video_frame(index).map(Cow::Borrowed);
                    if frame.is_none() {
                        compressed = encoded;
                    }
                    frame
                }
            }
            _ => source_frame(clip, elapsed, bank, index),
        };
        if frame.is_none() && compressed.is_none() {
            continue;
        }

        let lfo_value = layer.lfo.value(beat);
        let fade = transition_factor(runtime, index, layer.transition, now);
        let mut opacity = (layer.opacity.clamp(0.0, 1.0)
            * comp.master_opacity.clamp(0.0, 1.0)
            * crossfader_factor(layer.crossfade, comp.crossfader)
            * fade)
            .clamp(0.0, 1.0);
        if layer.lfo.target == LfoTarget::Opacity {
            let depth = layer.lfo.depth.clamp(0.0, 1.0);
            opacity *= 1.0 - depth + depth * (0.5 + 0.5 * lfo_value);
        }
        if opacity <= 0.0 {
            continue;
        }

        let mut transform = Transform {
            x: layer.transform.x,
            y: layer.transform.y,
            scale: layer.transform.scale.clamp(0.05, 8.0),
            rotation_deg: layer.transform.rotation,
        };
        match layer.lfo.target {
            LfoTarget::Scale => {
                transform.scale =
                    (transform.scale * (1.0 + layer.lfo.depth * 0.5 * lfo_value)).max(0.05);
            }
            LfoTarget::Rotation => {
                transform.rotation_deg += layer.lfo.depth * 180.0 * lfo_value;
            }
            _ => {}
        }

        let effect_slot = match layer.lfo.target {
            LfoTarget::Effect1 => Some(0),
            LfoTarget::Effect2 => Some(1),
            _ => None,
        };
        let has_effects = layer.effects.iter().any(|e| e.enabled);
        let has_mask = layer.mask.shape != project_model::MaskShape::Off;
        if (has_effects || has_mask || (need_rgba && frame.is_none()))
            && let Some(owned) = materialize(frame.take(), compressed.take())
        {
            frame = Some(Cow::Owned(owned));
        }
        if has_effects && let Some(owned) = frame.as_mut() {
            let owned = owned.to_mut();
            if let Some(slot) = effect_slot {
                let mut chain = layer.effects.clone();
                if let Some(effect) = chain.get_mut(slot) {
                    effect.amount =
                        (effect.amount + layer.lfo.depth * 0.5 * lfo_value).clamp(0.0, 1.0);
                }
                apply_chain(owned, &chain);
            } else {
                apply_chain(owned, &layer.effects);
            }
        }

        if has_mask && let Some(owned) = frame.as_mut() {
            apply_mask(owned.to_mut(), &layer.mask);
        }

        prepared.push(PreparedLayer {
            frame,
            compressed,
            transform,
            opacity,
            blend: layer.blend,
        });
    }

    prepared
}

/// Convierte una textura DXV a RGBA cuando alguna operación exige píxeles.
fn materialize(
    frame: Option<Cow<'_, Frame>>,
    compressed: Option<&dxv::CompressedFrame>,
) -> Option<Frame> {
    if let Some(frame) = frame {
        return Some(frame.into_owned());
    }
    let compressed = compressed?;
    Frame::from_rgba(compressed.width, compressed.height, compressed.to_rgba())
}

/// Mezcla capas ya preparadas sobre `out` (ruta de CPU).
pub fn compose_prepared(layers: &[PreparedLayer<'_>], out: &mut Frame) {
    out.fill([0, 0, 0, 255]);
    for layer in layers {
        let blend = match layer.blend {
            project_model::BlendMode::Normal => Blend::Normal,
            project_model::BlendMode::Add => Blend::Add,
            project_model::BlendMode::Multiply => Blend::Multiply,
            project_model::BlendMode::Screen => Blend::Screen,
            project_model::BlendMode::Darken => Blend::Darken,
            project_model::BlendMode::Lighten => Blend::Lighten,
            project_model::BlendMode::Overlay => Blend::Overlay,
            project_model::BlendMode::Difference => Blend::Difference,
            project_model::BlendMode::Exclusion => Blend::Exclusion,
            project_model::BlendMode::ColorDodge => Blend::ColorDodge,
            project_model::BlendMode::ColorBurn => Blend::ColorBurn,
            project_model::BlendMode::HardLight => Blend::HardLight,
            project_model::BlendMode::SoftLight => Blend::SoftLight,
        };
        if let Some(frame) = layer.rgba_frame() {
            draw_layer(out, &frame, layer.transform, layer.opacity, blend);
        }
    }
}

/// Compone todas las capas activas sobre `out`.
pub fn compose(
    comp: &Composition,
    runtime: &Runtime,
    bank: &MediaBank,
    now: Instant,
    beat: f64,
    out: &mut Frame,
) {
    let layers = prepare_layers(comp, runtime, bank, now, beat, true);
    compose_prepared(&layers, out);
}

fn transition_factor(
    runtime: &Runtime,
    layer: usize,
    transition: project_model::TransitionConfig,
    now: Instant,
) -> f32 {
    let Some(start) = runtime.fades.get(layer).copied().flatten() else {
        return 1.0;
    };
    let duration = transition.duration.clamp(0.0, 10.0);
    if duration <= 0.001 {
        return 1.0;
    }
    transition
        .easing
        .apply(now.saturating_duration_since(start).as_secs_f32() / duration)
}

/// Avanza el piloto automático si el reloj alcanzó el siguiente límite.
///
/// Devuelve la columna disparada, si la hubo.
pub fn tick_autopilot(
    comp: &Composition,
    transport: &Transport,
    runtime: &mut Runtime,
    bank: &mut MediaBank,
    now: Instant,
) -> Option<(usize, Option<String>)> {
    if !comp.autopilot.enabled || !transport.is_playing() {
        runtime.autopilot_next = None;
        return None;
    }
    let interval = comp.autopilot.interval_beats.clamp(1.0, 256.0);
    let beat = transport.beat_at(now);
    let next = match runtime.autopilot_next {
        Some(next) => next,
        None => {
            runtime.autopilot_next = Some(((beat / interval).floor() + 1.0) * interval);
            return None;
        }
    };
    if beat + 1e-6 < next {
        return None;
    }

    let column = match comp.autopilot.mode {
        project_model::AutopilotMode::Sequential => runtime
            .autopilot_last
            .map_or(0, |last| (last + 1) % project_model::COLUMNS),
        project_model::AutopilotMode::Random => {
            runtime.autopilot_seed = runtime
                .autopilot_seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((runtime.autopilot_seed >> 33) as usize) % project_model::COLUMNS
        }
    };
    runtime.autopilot_last = Some(column);
    let mut upcoming = next;
    while upcoming <= beat + 1e-6 {
        upcoming += interval;
    }
    runtime.autopilot_next = Some(upcoming);

    let error = trigger_column(comp, transport, runtime, bank, column, now);
    Some((column, error))
}

/// Renderiza todas las salidas configuradas.
pub fn render_outputs(comp: &Composition, comp_frame: &Frame, canvases: &mut Vec<Frame>) {
    if canvases.len() < comp.outputs.len() {
        canvases.resize_with(comp.outputs.len(), || Frame::black(2, 2));
    }
    for (index, output) in comp.outputs.iter().enumerate() {
        output_mapping::render_output_into(comp_frame, output, &mut canvases[index]);
        if let Some(effect) = &output.effect {
            effects::apply(&mut canvases[index], effect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use project_model::{Clip, Composition, MediaSource, Quantize};

    #[test]
    fn trigger_applies_immediately_when_stopped() {
        let comp = Composition::demo();
        let mut transport = Transport::new(120.0, Quantize::Bar);
        let mut runtime = Runtime::new(comp.layers.len());
        let mut bank = MediaBank::new((64, 36));
        let now = Instant::now();
        trigger_cell(&comp, &transport, &mut runtime, &mut bank, 0, 2, now);
        assert_eq!(runtime.active[0], Some(2));
        assert!(!runtime.has_pending());
        let _ = &mut transport;
    }

    #[test]
    fn quantized_trigger_waits_for_bar() {
        let comp = Composition::demo();
        let mut transport = Transport::new(120.0, Quantize::Bar);
        transport.play();
        let mut runtime = Runtime::new(comp.layers.len());
        let mut bank = MediaBank::new((64, 36));
        let now = Instant::now();
        trigger_cell(&comp, &transport, &mut runtime, &mut bank, 1, 3, now);
        assert!(runtime.has_pending());
        assert_eq!(runtime.active[1], None);
    }

    #[test]
    fn pending_trigger_is_applied_when_transport_pauses() {
        let comp = Composition::demo();
        let mut transport = Transport::new(120.0, Quantize::Bar);
        transport.play();
        let mut runtime = Runtime::new(comp.layers.len());
        let mut bank = MediaBank::new((64, 36));
        let now = Instant::now();
        trigger_cell(&comp, &transport, &mut runtime, &mut bank, 1, 3, now);
        assert!(runtime.has_pending());
        transport.pause();
        fire_pending_now(&comp, &mut runtime, &mut bank, now);
        assert!(!runtime.has_pending());
        assert_eq!(runtime.active[1], Some(3));
    }

    #[test]
    fn failed_video_does_not_leave_layer_active() {
        let mut comp = Composition::empty("x");
        comp.layers[0].clips[0] = Some(Clip::new(MediaSource::Video(std::path::PathBuf::from(
            "C:/no/existe/osvj-test-video.mp4",
        ))));
        let mut runtime = Runtime::new(comp.layers.len());
        let mut bank = MediaBank::new((64, 36));
        let now = Instant::now();
        let error = activate(&comp, &mut runtime, &mut bank, 0, 0, now);
        assert!(error.is_some());
        assert_eq!(runtime.active[0], None);
    }

    #[test]
    fn compose_without_clips_is_black() {
        let comp = Composition::empty("x");
        let runtime = Runtime::new(comp.layers.len());
        let bank = MediaBank::new((32, 18));
        let mut out = Frame::black(32, 18);
        compose(&comp, &runtime, &bank, Instant::now(), 0.0, &mut out);
        assert_eq!(out.get_clamped(4, 4), [0, 0, 0, 255]);
    }

    #[test]
    fn compose_builtin_layer_produces_color() {
        let mut comp = Composition::empty("x");
        comp.set_clip(
            0,
            0,
            Some(Clip::new(MediaSource::Builtin(
                project_model::BuiltinVisual::Plasma,
            ))),
        );
        let mut runtime = Runtime::new(comp.layers.len());
        runtime.active[0] = Some(0);
        runtime.started[0] = Some(Instant::now());
        let bank = MediaBank::new((64, 36));
        let mut out = Frame::black(64, 36);
        compose(&comp, &runtime, &bank, Instant::now(), 0.0, &mut out);
        let px = out.get_clamped(32, 18);
        assert!(u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2]) > 0);
    }

    #[test]
    fn mask_clears_corners_and_can_invert() {
        let mask = project_model::MaskConfig {
            shape: project_model::MaskShape::Ellipse,
            size: 0.6,
            feather: 0.0,
            invert: false,
            x: 0.5,
            y: 0.5,
        };
        let mut frame = Frame::black(64, 64);
        frame.fill([255, 255, 255, 255]);
        apply_mask(&mut frame, &mask);
        assert_eq!(frame.get_clamped(0, 0)[3], 0);
        assert_eq!(frame.get_clamped(32, 32)[3], 255);

        let mut inverted = Frame::black(64, 64);
        inverted.fill([255, 255, 255, 255]);
        let mask = project_model::MaskConfig {
            invert: true,
            ..mask
        };
        apply_mask(&mut inverted, &mask);
        assert_eq!(inverted.get_clamped(0, 0)[3], 255);
        assert_eq!(inverted.get_clamped(32, 32)[3], 0);
    }

    #[test]
    fn crossfader_maps_sides() {
        use project_model::CrossfaderSide;
        assert!((crossfader_factor(CrossfaderSide::A, 0.0) - 1.0).abs() < 1e-6);
        assert!((crossfader_factor(CrossfaderSide::A, 1.0)).abs() < 1e-6);
        assert!((crossfader_factor(CrossfaderSide::B, 1.0) - 1.0).abs() < 1e-6);
        assert!((crossfader_factor(CrossfaderSide::Off, 0.3) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn transition_factor_goes_from_zero_to_one() {
        let now = Instant::now();
        let mut runtime = Runtime::new(1);
        runtime.fades[0] = Some(now);
        let transition = project_model::TransitionConfig {
            duration: 1.0,
            easing: project_model::Easing::Linear,
        };
        assert!(transition_factor(&runtime, 0, transition, now).abs() < 1e-6);
        assert!(
            (transition_factor(
                &runtime,
                0,
                transition,
                now + std::time::Duration::from_millis(500)
            ) - 0.5)
                .abs()
                < 0.02
        );
        assert!(
            (transition_factor(
                &runtime,
                0,
                transition,
                now + std::time::Duration::from_secs(2)
            ) - 1.0)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn autopilot_triggers_a_column_on_boundary() {
        let mut comp = Composition::demo();
        comp.autopilot.enabled = true;
        comp.autopilot.interval_beats = 1.0;
        let mut transport = Transport::new(120.0, Quantize::Bar);
        transport.play();
        let mut runtime = Runtime::new(comp.layers.len());
        runtime.autopilot_next = Some(0.0);
        let mut bank = MediaBank::new((32, 18));
        let result = tick_autopilot(&comp, &transport, &mut runtime, &mut bank, Instant::now());
        assert!(result.is_some());
        assert!(runtime.autopilot_next.is_some_and(|next| next > 0.0));
    }
}
