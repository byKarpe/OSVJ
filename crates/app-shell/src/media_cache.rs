//! Caché de medios decodificados y streams de vídeo activos.

use audio_engine::AudioEngine;
use dxv::CompressedFrame;
use media_library::{DecodedMedia, MediaError};
use project_model::MediaSource;
use render_graph::Frame;
use std::collections::HashMap;
use std::sync::Arc;
use video_io::{VideoEvent, VideoStream};

/// Resolución del stream de preview del navegador y de los monitores.
pub const PREVIEW_SIZE: (u32, u32) = (480, 270);

/// Stream de vídeo asociado a una capa.
pub struct VideoRuntime {
    stream: VideoStream,
    /// Clave del origen, para asociar la miniatura correcta.
    source_key: String,
    /// Motor que entrega los fotogramas (`"DXV"` o `"ffmpeg"`).
    backend: &'static str,
    /// Últimos contadores leídos del stream.
    last_sent: u64,
    last_dropped: u64,
    /// Último frame recibido, ya al tamaño de trabajo.
    pub last: Option<Frame>,
    /// Último frame DXV comprimido, si el vídeo usa DXV3.
    pub compressed: Option<CompressedFrame>,
    /// Primer frame recibido (para miniaturas).
    pub first: Option<Frame>,
    /// Motivo de fin, si terminó.
    pub ended: Option<String>,
}

/// Stream de preview independiente del navegador y de los monitores.
///
/// Mantiene su propio decodificador para que el clip seleccionado pueda verse
/// en vivo sin arrancar ni tocar el vídeo de una capa. Para orígenes que no son
/// vídeo solo guarda la clave: la UI usa la miniatura.
pub struct PreviewRuntime {
    stream: Option<VideoStream>,
    /// Clave del origen en preview, para no reiniciar el stream en cada frame.
    key: String,
    /// Número de generación del origen actual (sube al cambiar de origen).
    /// Solo lo consultan las pruebas: la UI usa la clave del origen.
    #[cfg_attr(not(test), allow(dead_code))]
    generation: u64,
    /// Último fotograma descomprimido, ya al tamaño del stream.
    rgba: Option<Frame>,
    /// Secuencia del último fotograma de preview (sube con cada fotograma nuevo).
    frame_seq: u64,
    /// Último fotograma DXV comprimido, si el stream usa DXV3.
    compressed: Option<CompressedFrame>,
    /// Motivo de fin del stream, si terminó.
    ended: Option<String>,
    /// Últimos contadores leídos del stream.
    last_sent: u64,
    last_dropped: u64,
}

/// Almacén de contenido decodificado.
pub struct MediaBank {
    size: (u32, u32),
    decoded: HashMap<String, Arc<DecodedMedia>>,
    errors: HashMap<String, String>,
    thumbs: HashMap<String, Frame>,
    videos: HashMap<usize, VideoRuntime>,
    preview: Option<PreviewRuntime>,
    preview_generation: u64,
    audio: AudioEngine,
    keep_rgba: bool,
    frames_delivered: u64,
    frames_dropped: u64,
}

impl MediaBank {
    /// Crea el almacén para una resolución de trabajo.
    #[must_use]
    pub fn new(size: (u32, u32)) -> Self {
        Self {
            size,
            decoded: HashMap::new(),
            errors: HashMap::new(),
            thumbs: HashMap::new(),
            videos: HashMap::new(),
            preview: None,
            preview_generation: 0,
            audio: AudioEngine::new(),
            keep_rgba: true,
            frames_delivered: 0,
            frames_dropped: 0,
        }
    }

    /// Resolución de trabajo.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Contenido ya decodificado de un origen.
    #[must_use]
    pub fn get(&self, source: &MediaSource) -> Option<&Arc<DecodedMedia>> {
        self.decoded.get(&source.cache_key())
    }

    /// Error de carga registrado para un origen.
    #[must_use]
    pub fn error(&self, source: &MediaSource) -> Option<&str> {
        self.errors.get(&source.cache_key()).map(String::as_str)
    }

    /// Carga (o reintenta) un origen no vídeo.
    pub fn ensure(&mut self, source: &MediaSource) -> Result<(), String> {
        if matches!(source, MediaSource::Video(_) | MediaSource::Audio(_)) {
            return Ok(());
        }
        let key = source.cache_key();
        if self.decoded.contains_key(&key) {
            return Ok(());
        }
        match media_library::load(source, self.size) {
            Ok(media) => {
                log::info!(
                    "medio cargado: {} ({} frames, {:.1} MB)",
                    source.display_name(),
                    media.frames.len(),
                    media.bytes() as f64 / 1_048_576.0
                );
                self.decoded.insert(key, Arc::new(media));
                self.errors.remove(&source.cache_key());
                Ok(())
            }
            Err(err) => {
                self.errors.insert(key, err.to_string());
                Err(err.to_string())
            }
        }
    }

    /// Carga todos los medios no vídeo del proyecto.
    pub fn ensure_all(&mut self, comp: &project_model::Composition) {
        let sources: Vec<MediaSource> = comp.media.iter().map(|m| m.source.clone()).collect();
        for source in sources {
            let _ = self.ensure(&source);
            let _ = self.thumb(&source);
        }
        for layer in &comp.layers {
            for clip in layer.clips.iter().flatten() {
                let _ = self.ensure(&clip.source);
            }
        }
    }

    /// Miniatura de un origen, si se puede generar.
    pub fn thumb(&mut self, source: &MediaSource) -> Option<Frame> {
        let key = source.cache_key();
        if let Some(frame) = self.thumbs.get(&key) {
            return Some(frame.clone());
        }
        if let MediaSource::Video(_) = source {
            // La miniatura llega cuando el vídeo se reproduce por primera vez.
            return None;
        }
        let size = (192, 108);
        let result = media_library::thumbnail(source, size);
        match result {
            Ok(frame) => {
                self.thumbs.insert(key, frame.clone());
                Some(frame)
            }
            Err(err) => {
                log::warn!("miniatura fallida para {}: {err}", source.display_name());
                None
            }
        }
    }

    /// Guarda una miniatura ya calculada (por ejemplo, primer frame de vídeo).
    pub fn put_thumb(&mut self, source: &MediaSource, frame: Frame) {
        self.thumbs.entry(source.cache_key()).or_insert(frame);
    }

    /// Arranca el vídeo de una capa.
    pub fn start_video(
        &mut self,
        layer: usize,
        source: &MediaSource,
        looping: bool,
        speed: f32,
    ) -> Result<(), String> {
        self.stop_video(layer);
        let MediaSource::Video(path) = source else {
            return Ok(());
        };
        let stream = video_io::start(path, self.size.0, self.size.1, looping, 60.0, speed)?;
        self.videos.insert(
            layer,
            VideoRuntime {
                backend: stream.backend_label(),
                stream,
                source_key: source.cache_key(),
                last_sent: 0,
                last_dropped: 0,
                last: None,
                compressed: None,
                first: None,
                ended: None,
            },
        );
        Ok(())
    }

    /// Detiene y libera el vídeo de una capa.
    pub fn stop_video(&mut self, layer: usize) {
        if let Some(mut runtime) = self.videos.remove(&layer) {
            runtime.stream.shutdown();
        }
    }

    /// Detiene todos los vídeos.
    pub fn stop_all_videos(&mut self) {
        let layers: Vec<usize> = self.videos.keys().copied().collect();
        for layer in layers {
            self.stop_video(layer);
        }
        self.audio.stop_all();
    }

    /// Arranca la pista de audio de una capa.
    pub fn start_audio(
        &mut self,
        layer: usize,
        source: &MediaSource,
        looping: bool,
        speed: f32,
        volume: f32,
    ) -> Result<(), String> {
        let MediaSource::Audio(path) = source else {
            return Ok(());
        };
        self.audio.play(layer, path, looping, speed, volume)
    }

    /// Detiene la pista de audio de una capa.
    pub fn stop_audio(&mut self, layer: usize) {
        self.audio.stop(layer);
    }

    /// Ajusta las pistas activas al estado del transporte y de las capas.
    pub fn sync_audio(&mut self, playing: bool, params: &[(usize, f32, f32)]) {
        self.audio.sync(playing, params);
    }

    /// Número de pistas de audio sonando.
    #[must_use]
    pub fn audio_count(&self) -> usize {
        self.audio.active_count()
    }

    /// Bandas de espectro del audio activo (graves a agudos).
    #[must_use]
    pub fn audio_bands(&self) -> [f32; 8] {
        self.audio.bands()
    }

    /// Nivel global del audio activo.
    #[must_use]
    pub fn audio_level(&self) -> f32 {
        self.audio.level()
    }

    /// Último error del motor de audio.
    #[must_use]
    pub fn audio_error(&self) -> Option<&str> {
        self.audio.last_error()
    }

    /// Vacía la caché decodificada (al cambiar de resolución o proyecto).
    pub fn clear(&mut self) {
        self.stop_all_videos();
        self.decoded.clear();
        self.errors.clear();
        self.thumbs.clear();
    }

    /// Procesa eventos pendientes de los stream de vídeo.
    ///
    /// Si el consumidor se ha quedado atrás, se queda **solo con el último
    /// fotograma** de cada capa: los intermedios se descartan sin copiarlos ni
    /// descomprimirlos. Así el coste por tick no depende del retraso acumulado.
    pub fn tick_videos(&mut self) {
        let mut new_thumbs = Vec::new();
        let keep_rgba = self.keep_rgba;
        let mut delivered = 0u64;
        let mut dropped = 0u64;

        for runtime in self.videos.values_mut() {
            let drained = drain_events(&runtime.stream.rx);
            if let Some(reason) = drained.ended {
                runtime.ended = Some(reason);
            }
            let newest_frame = drained.frame;
            let newest_compressed = drained.compressed;

            let (width, height) = (runtime.stream.width, runtime.stream.height);
            if let Some(data) = newest_frame
                && let Some(frame) = Frame::from_rgba(width, height, data)
            {
                delivered += 1;
                runtime.compressed = None;
                if runtime.first.is_none() {
                    let thumb = render_graph::resample_cover(&frame, 192, 108);
                    runtime.first = Some(frame.clone());
                    new_thumbs.push((runtime.source_key.clone(), thumb));
                }
                if let Some(old) = runtime.last.replace(frame) {
                    runtime.stream.recycle_frame(old.data);
                }
            }

            if let Some(frame) = newest_compressed {
                delivered += 1;
                let (w, h) = (frame.width, frame.height);
                let rgba = if runtime.first.is_none() || keep_rgba {
                    Some(frame.to_rgba())
                } else {
                    None
                };
                runtime.compressed = Some(frame);
                if let Some(rgba) = rgba
                    && let Some(decoded) = Frame::from_rgba(w, h, rgba)
                {
                    if runtime.first.is_none() {
                        let thumb = render_graph::resample_cover(&decoded, 192, 108);
                        runtime.first = Some(decoded.clone());
                        new_thumbs.push((runtime.source_key.clone(), thumb));
                    }
                    if keep_rgba {
                        if let Some(old) = runtime.last.replace(decoded) {
                            runtime.stream.recycle_frame(old.data);
                        }
                    } else {
                        // Libera la copia RGBA: la GPU usa la textura DXT
                        // comprimida y no hace falta descomprimir.
                        runtime.last = None;
                    }
                }
            }

            let stats = runtime.stream.stats();
            dropped += stats.dropped.saturating_sub(runtime.last_dropped);
            runtime.last_sent = stats.sent;
            runtime.last_dropped = stats.dropped;
        }

        self.frames_delivered = self.frames_delivered.saturating_add(delivered);
        self.frames_dropped = self.frames_dropped.saturating_add(dropped);
        for (key, frame) in new_thumbs {
            self.thumbs.entry(key).or_insert(frame);
        }

        self.tick_preview();
    }

    /// Fotogramas de vídeo entregados a la composición desde el arranque.
    #[must_use]
    pub fn frames_delivered(&self) -> u64 {
        self.frames_delivered
    }

    /// Fotogramas de vídeo descartados por ir el consumidor lento.
    #[must_use]
    pub fn frames_dropped(&self) -> u64 {
        self.frames_dropped
    }

    /// Motor del vídeo activo en una capa.
    #[must_use]
    pub fn video_backend(&self, layer: usize) -> Option<&'static str> {
        self.videos.get(&layer).map(|v| v.backend)
    }

    /// Indica si hace falta conservar copias RGBA de los vídeos.
    ///
    /// La GPU puede muestrear texturas DXT comprimidas sin descomprimirlas en
    /// CPU. Cuando la composición necesita píxeles (grabación, mapeo de salidas
    /// o ausencia de GPU) se activa esta opción.
    pub fn set_keep_rgba(&mut self, keep: bool) {
        if self.keep_rgba && !keep {
            for runtime in self.videos.values_mut() {
                runtime.last = None;
            }
        }
        self.keep_rgba = keep;
    }

    /// Descomprime a RGBA el fotograma DXV actual de cada capa, si falta.
    pub fn ensure_video_rgba(&mut self) {
        for runtime in self.videos.values_mut() {
            if runtime.last.is_some() {
                continue;
            }
            let Some(frame) = runtime.compressed.as_ref() else {
                continue;
            };
            let (w, h) = (frame.width, frame.height);
            if let Some(decoded) = Frame::from_rgba(w, h, frame.to_rgba()) {
                runtime.last = Some(decoded);
            }
        }
    }

    /// Último frame DXV comprimido de una capa.
    #[must_use]
    pub fn video_compressed(&self, layer: usize) -> Option<&CompressedFrame> {
        self.videos.get(&layer).and_then(|v| v.compressed.as_ref())
    }

    /// Último frame de vídeo de una capa.
    #[must_use]
    pub fn video_frame(&self, layer: usize) -> Option<&Frame> {
        self.videos.get(&layer).and_then(|v| v.last.as_ref())
    }

    /// Indica si la capa tiene vídeo activo.
    #[must_use]
    pub fn has_video(&self, layer: usize) -> bool {
        self.videos.contains_key(&layer)
    }

    /// Fija el origen del preview independiente.
    ///
    /// Con `None` detiene el stream y lo deja limpio. Con un origen que no es
    /// vídeo solo se guarda la clave (la UI dibuja su miniatura). Repetir el
    /// mismo origen no reinicia nada, ni siquiera si el stream falló al
    /// arrancar: así un fallo no lanza `ffmpeg` en cada frame.
    pub fn set_preview(&mut self, source: Option<&MediaSource>) -> Result<(), String> {
        let Some(source) = source else {
            self.stop_preview();
            return Ok(());
        };
        let key = source.cache_key();
        if self
            .preview
            .as_ref()
            .is_some_and(|preview| preview.key == key)
        {
            return Ok(());
        }

        self.stop_preview();
        self.preview_generation = self.preview_generation.saturating_add(1);
        let mut preview = PreviewRuntime {
            stream: None,
            key,
            generation: self.preview_generation,
            rgba: None,
            frame_seq: 0,
            compressed: None,
            ended: None,
            last_sent: 0,
            last_dropped: 0,
        };

        let result = match source {
            MediaSource::Video(path) => {
                match video_io::start(path, PREVIEW_SIZE.0, PREVIEW_SIZE.1, true, 30.0, 1.0) {
                    Ok(stream) => {
                        preview.stream = Some(stream);
                        Ok(())
                    }
                    // La clave se conserva: el siguiente tick con el mismo
                    // origen no vuelve a intentar arrancar el decodificador.
                    Err(err) => Err(err),
                }
            }
            _ => Ok(()),
        };
        self.preview = Some(preview);
        result
    }

    /// Detiene y libera el stream de preview.
    pub fn stop_preview(&mut self) {
        if let Some(mut preview) = self.preview.take()
            && let Some(stream) = preview.stream.as_mut()
        {
            stream.shutdown();
        }
    }

    /// Último fotograma del preview, si hay uno disponible.
    #[must_use]
    pub fn preview_frame(&self) -> Option<&Frame> {
        self.preview
            .as_ref()
            .and_then(|preview| preview.rgba.as_ref())
    }

    /// Secuencia del último fotograma de preview; 0 si no hay ninguno.
    #[must_use]
    pub fn preview_frame_seq(&self) -> u64 {
        self.preview.as_ref().map_or(0, |preview| preview.frame_seq)
    }

    /// Motor del preview activo (`"DXV"` o `"ffmpeg"`), si hay stream.
    #[must_use]
    pub fn preview_backend(&self) -> Option<&'static str> {
        self.preview
            .as_ref()
            .and_then(|preview| preview.stream.as_ref().map(VideoStream::backend_label))
    }

    /// Si el preview tiene un stream vivo (no terminado ni con error).
    ///
    /// A diferencia de `preview_backend`, devuelve `false` cuando el stream
    /// terminó con error y el objeto sobrevivió: no hay fotogramas nuevos.
    #[must_use]
    pub fn preview_animating(&self) -> bool {
        self.preview
            .as_ref()
            .is_some_and(|p| p.stream.is_some() && p.ended.is_none())
    }

    /// Clave del origen en preview (solo para pruebas).
    #[cfg(test)]
    #[must_use]
    pub fn preview_source_key(&self) -> Option<&str> {
        self.preview.as_ref().map(|preview| preview.key.as_str())
    }

    /// Generación del origen en preview; 0 si no hay preview (solo pruebas).
    #[cfg(test)]
    #[must_use]
    pub fn preview_generation(&self) -> u64 {
        self.preview
            .as_ref()
            .map_or(0, |preview| preview.generation)
    }

    /// Drena el stream de preview quedándose solo con su último fotograma.
    fn tick_preview(&mut self) {
        let Some(preview) = self.preview.as_mut() else {
            return;
        };
        if preview.ended.is_some() {
            return;
        }
        let Some(stream) = preview.stream.as_ref() else {
            return;
        };
        let drained = drain_events(&stream.rx);
        if let Some(reason) = drained.ended {
            log::info!("preview terminado: {reason}");
            preview.ended = Some(reason);
        }

        if let Some(data) = drained.frame
            && let Some(frame) = Frame::from_rgba(stream.width, stream.height, data)
        {
            preview.compressed = None;
            if let Some(old) = preview.rgba.replace(frame) {
                stream.recycle_frame(old.data);
            }
            preview.frame_seq = preview.frame_seq.wrapping_add(1);
        }

        if let Some(frame) = drained.compressed {
            preview.compressed = Some(frame);
            // Para la previa basta un tamaño pequeño: decodificar directamente
            // a 480×270 evita descomprimir DXV 4K completo cada fotograma.
            let (pw, ph) = PREVIEW_SIZE;
            let decoded = preview
                .compressed
                .as_ref()
                .and_then(|frame| Frame::from_rgba(pw, ph, frame.to_rgba_scaled(pw, ph)));
            if let Some(decoded) = decoded
                && let Some(old) = preview.rgba.replace(decoded)
            {
                stream.recycle_frame(old.data);
            }
            preview.frame_seq = preview.frame_seq.wrapping_add(1);
        }

        let stats = stream.stats();
        preview.last_sent = stats.sent;
        preview.last_dropped = stats.dropped;
    }

    /// Número de medios decodificados en memoria.
    #[must_use]
    pub fn decoded_count(&self) -> usize {
        self.decoded.len()
    }

    /// Memoria estimada de los medios decodificados.
    #[must_use]
    pub fn decoded_bytes(&self) -> usize {
        self.decoded.values().map(|m| m.bytes()).sum()
    }
}

impl Default for MediaBank {
    fn default() -> Self {
        Self::new((960, 540))
    }
}

impl Drop for MediaBank {
    fn drop(&mut self) {
        self.stop_all_videos();
        let _ = self.set_preview(None);
    }
}

/// Convierte un error de medio en texto para la barra de estado.
#[must_use]
pub fn describe_error(err: &MediaError) -> String {
    err.to_string()
}

/// Eventos ya drenados de una cola de vídeo.
struct DrainedEvents {
    frame: Option<Vec<u8>>,
    compressed: Option<CompressedFrame>,
    ended: Option<String>,
}

/// Vacía la cola y se queda solo con el fotograma más reciente.
///
/// Los fotogramas intermedios se sueltan aquí: convertirlos o descomprimirlos
/// cuando ya hay uno posterior sería trabajo perdido y memoria de más.
fn drain_events(rx: &std::sync::mpsc::Receiver<VideoEvent>) -> DrainedEvents {
    let mut out = DrainedEvents {
        frame: None,
        compressed: None,
        ended: None,
    };
    while let Ok(event) = rx.try_recv() {
        match event {
            VideoEvent::Frame(data) => {
                out.compressed = None;
                out.frame = Some(data);
            }
            VideoEvent::Compressed(frame) => {
                out.frame = None;
                out.compressed = Some(frame);
            }
            VideoEvent::Ended(reason) => out.ended = Some(reason),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drain_keeps_only_the_newest_frame() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(VideoEvent::Frame(vec![1, 1, 1, 1])).unwrap();
        tx.send(VideoEvent::Frame(vec![2, 2, 2, 2])).unwrap();
        tx.send(VideoEvent::Ended("fin".to_owned())).unwrap();

        let drained = drain_events(&rx);

        assert_eq!(drained.frame.as_deref(), Some(&[2u8, 2, 2, 2][..]));
        assert!(drained.compressed.is_none());
        assert_eq!(drained.ended.as_deref(), Some("fin"));
    }

    #[test]
    fn preview_without_source_is_none() {
        let mut bank = MediaBank::new((320, 180));
        bank.set_preview(None).expect("limpiar preview");
        assert!(bank.preview_frame().is_none());
        assert!(bank.preview_backend().is_none());
        assert!(bank.preview_source_key().is_none());
    }

    #[test]
    fn preview_animating_without_source_is_false() {
        let bank = MediaBank::new((320, 180));
        assert!(!bank.preview_animating());
    }

    #[test]
    fn preview_does_not_restart_for_the_same_source() {
        let mut bank = MediaBank::new((320, 180));
        let image = MediaSource::Image("C:/a.png".into());
        bank.set_preview(Some(&image)).expect("preview de imagen");
        let first_key = bank.preview_source_key().expect("clave").to_owned();
        let first_generation = bank.preview_generation();
        bank.set_preview(Some(&image)).expect("misma imagen");
        assert_eq!(bank.preview_source_key(), Some(first_key.as_str()));
        assert_eq!(bank.preview_generation(), first_generation);
    }

    #[test]
    fn preview_changes_key_and_generation_with_the_source() {
        let mut bank = MediaBank::new((320, 180));
        bank.set_preview(Some(&MediaSource::Image("C:/a.png".into())))
            .expect("a");
        let first_generation = bank.preview_generation();
        bank.set_preview(Some(&MediaSource::Image("C:/b.png".into())))
            .expect("b");
        assert_eq!(bank.preview_source_key(), Some("image:C:/b.png"));
        assert!(bank.preview_generation() > first_generation);
    }

    #[test]
    fn preview_stops_and_clears() {
        let mut bank = MediaBank::new((320, 180));
        bank.set_preview(Some(&MediaSource::Image("C:/a.png".into())))
            .expect("a");
        bank.set_preview(None).expect("parar");
        assert!(bank.preview_source_key().is_none());
        assert!(bank.preview_frame().is_none());
        assert!(bank.preview_backend().is_none());
        // Parar dos veces seguidas no debe fallar ni reventar.
        bank.set_preview(None).expect("parar sin preview");
    }

    #[test]
    fn preview_keeps_the_key_when_the_stream_fails_to_start() {
        let mut bank = MediaBank::new((320, 180));
        let video = MediaSource::Video("C:/no-existe-osvj-preview.mp4".into());
        assert!(
            bank.set_preview(Some(&video)).is_err(),
            "una ruta inexistente no debe arrancar el stream"
        );
        assert_eq!(bank.preview_source_key(), Some(video.cache_key().as_str()));
        let generation = bank.preview_generation();
        // El mismo origen no vuelve a intentar arrancar ffmpeg en cada frame.
        bank.set_preview(Some(&video)).expect("no reintenta");
        assert_eq!(bank.preview_generation(), generation);
    }

    #[test]
    fn preview_plays_a_dxv_video() {
        let path = std::env::temp_dir().join(format!(
            "osvj-preview-dxv-{}-{:?}.mov",
            std::process::id(),
            std::thread::current().id()
        ));
        let (width, height) = (64u32, 32u32);
        let mut writer = dxv::MovWriter::create(&path, width, height, 30.0).expect("crear mov");
        for shade in [30u8, 120, 220] {
            let mut rgba = vec![shade; (width * height * 4) as usize];
            for pixel in rgba.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
            let packet = dxv::encode_frame(&rgba, width, height, false);
            writer.push(&packet).expect("añadir fotograma");
        }
        writer.finish().expect("cerrar mov");

        let mut bank = MediaBank::new((320, 180));
        let source = MediaSource::Video(path.clone());
        bank.set_preview(Some(&source)).expect("abrir preview");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut got_frame = false;
        while std::time::Instant::now() < deadline {
            bank.tick_videos();
            if bank.preview_frame().is_some() {
                got_frame = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let backend = bank.preview_backend();
        bank.set_preview(None).expect("parar preview");
        let _ = std::fs::remove_file(&path);

        assert!(got_frame, "el preview no entregó ningún fotograma");
        assert_eq!(backend, Some("DXV"));
        assert!(bank.preview_backend().is_none());
        assert!(bank.preview_frame().is_none());
    }

    #[test]
    fn drain_uses_the_last_event_type() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(VideoEvent::Frame(vec![0, 0, 0, 0])).unwrap();
        tx.send(VideoEvent::Compressed(CompressedFrame {
            width: 4,
            height: 4,
            format: dxv::DxtFormat::Bc1,
            data: vec![7; 8],
            texture_width: 4,
            texture_height: 4,
        }))
        .unwrap();

        let drained = drain_events(&rx);

        assert!(drained.frame.is_none());
        let compressed = drained.compressed.expect("fotograma comprimido");
        assert_eq!(compressed.format, dxv::DxtFormat::Bc1);
    }
}
