# Rendimiento de vídeo y DXV3 — Plan de implementación

**Objetivo:** que reproducir vídeo no dispare la CPU ni la RAM, que el FPS mostrado sea el real y que la optimización DXV3 funcione sola, sea visible y no interfiera con una sesión en vivo.

**Arquitectura:** la ruta ffmpeg deja de duplicar fotogramas, no reescala hacia arriba, no bloquea la interfaz al parar y recicla buffers; la caché drena la cola y se queda solo con el último fotograma. La conversión DXV3 se lanza en segundo plano cuando no hay nada en pantalla, con progreso, reintento y aviso de fallo. La barra inferior muestra FPS de interfaz, FPS de vídeo y descartes.

**Tech stack:** Rust 2024, eframe/egui 0.38, wgpu 30, ffmpeg incluido, crate `dxv` propio.

**Spec:** `docs/SPEC.md` §4.2 (códecs), §6 (tiempo real) y `docs/PERF-BUDGET.md` §1.

## Restricciones globales

- Marca `OpenSource VJ` / `OSVJ`, extensión `.osvj`, interfaz y documentos en español.
- Nada se reproduce solo al arrancar; el usuario decide qué lanzar.
- GPU obligatoria para componer cuando exista adaptador; CPU solo como respaldo.
- Windows de doble clic, sin instalación: `ffmpeg` va dentro de `dist\ffmpeg`.
- No se acepta una mejora que rompa el autodiagnóstico (`--selftest`).

## Enfoque de revisión

- Un clip que se vuelve a disparar no debe encadenar procesos ffmpeg ni multiplicar la RAM.
- Un ProRes 1080p de 100 Mbps no debe poder saturar la CPU mientras se reproduce.
- Si la conversión falla, el usuario debe verlo y poder reintentar; nunca un fallo silencioso.
- Con el transporte parado y sin clips activos, la app no debe repintar ni decodificar de más.
- El FPS mostrado debe corresponder a fotogramas entregados, no a repintados de la interfaz.

---

### Tarea 1: Streams de vídeo eficientes y medibles (`crates/video-io`)

**Archivos:** `crates/video-io/src/lib.rs`

**Interfaces:**
- `pub struct StreamStats { pub sent: u64, pub dropped: u64 }` (copia de contadores atómicos).
- `impl VideoStream { pub fn stats(&self) -> StreamStats; pub fn backend_label(&self) -> &'static str; }`
- `StreamStats` acumulado por stream; `backend_label()` devuelve `"DXV"` o `"ffmpeg"`.

- [x] Contadores `Arc<StreamStatsAtomic>` en ambos hilos: `sent` al entregar, `dropped` cuando el receptor está lleno (DXV, `try_send`).
- [x] Filtro ffmpeg sin duplicar FPS y sin ampliar: `scale=w='min(iw,W)':h='min(ih,H)':force_original_aspect_ratio=decrease,pad=W:H:...` y sin `fps=`.
- [x] Canal de reciclaje de buffers: el consumidor devuelve el `Vec<u8>` viejo y el hilo ffmpeg lo reutiliza (cero reservas por fotograma cuando hay buffer libre).
- [x] `shutdown()` mata el proceso y **no** hace `join` en el hilo llamante: el `JoinHandle` se suelta en un hilo de limpieza.
- [x] Tests: filtro sin `fps=` y con `min(iw`; `backend_label()` de un `.mov` DXV de prueba.

### Tarea 2: Caché de vídeo con drenaje y etiquetas (`crates/app-shell/src/media_cache.rs`)

**Archivos:** `crates/app-shell/src/media_cache.rs`

**Interfaces:**
- `VideoRuntime { looping, speed, backend: &'static str, last_stats: StreamStats, ... }`
- `MediaBank { frames_delivered: u64, frames_dropped: u64, ... }`
- `pub fn video_stats(&self) -> (u64, u64)` y `pub fn video_backend(&self, layer: usize) -> Option<&'static str>`.

- [x] `tick_videos()` drena cada cola y procesa **solo** el último `Frame`/`Compressed`; los anteriores se descartan sin `to_rgba` ni copias.
- [x] Suma `sent`/`dropped` de cada stream a los contadores globales al cerrar cada tick.
- [x] `start_video()` guarda `looping`, `speed` y `backend`; recicla el `Vec` del frame anterior.
- [x] Test: dos frames seguidos en cola dejan `last` con el segundo y `first` con el primero.

### Tarea 3: Convertidor DXV3 fiable y no intrusivo (`crates/app-shell/src/convert.rs`, `app.rs`)

**Archivos:** `crates/app-shell/src/convert.rs`, `crates/app-shell/src/app.rs`

**Interfaces:**
- `Converter::set_idle(bool)`, `Converter::is_idle()`, `Converter::failed(&self) -> &[PathBuf]`.
- `OsvjApp { dxv_checked: HashMap<PathBuf, bool>, dxv_failed: HashSet<PathBuf>, next_dxv_sweep: Instant, video_fps: f32, ... }`.

- [x] Altura por defecto **720**; `1080` sigue disponible en Ajustes.
- [x] Barrido cada 2 s: si no hay nada animado, no se está grabando y la cola está vacía, encola el primer vídeo de la biblioteca que no sea DXV, no esté ya convertido y no haya fallado. Resultado memorizado en `dxv_checked`.
- [x] La conversión se pausa mientras hay clip animado o grabación (`set_idle`), y se reanuda sola al parar.
- [x] Fallo visible: `log::warn!`, estado persistente y lista de fallidos con botón «Reintentar».
- [x] «Optimizar ahora» para el medio seleccionado, aunque el barrido esté en pausa.
- [x] Al terminar, se sustituye el origen en biblioteca y clips y se registra `log::info!`.
- [x] Tests: `default_dxv_height() == 720`; un vídeo ya DXV no se encola; un fallo no se reintenta en bucle.

### Tarea 4: Interfaz honesta (`crates/app-shell/src/ui.rs`)

**Archivos:** `crates/app-shell/src/ui.rs`, `crates/app-shell/src/app.rs` (contadores)

- [x] Barra inferior: `UI 60 · VÍDEO 30 · 12 descartes`, con color según FPS real de vídeo.
- [x] Cabecera: la insignia de FPS pasa a `60 FPS UI`.
- [x] Detalles de capa: etiqueta `DXV·GPU` o `ffmpeg·CPU` junto al clip activo.
- [x] Ajustes: altura objetivo con nota «720 recomendado», cola, fallidos y botón de reintento.

### Tarea 5: Documentación, versión y paquete

- [x] `Cargo.toml` a `0.6.0`; `dist/NOVEDADES-v0.6.txt`; README, QUICKSTART, SPEC, ARCHITECTURE y PERF-BUDGET al día.
- [x] `cargo fmt`, `clippy -D warnings`, tests de todo el workspace.
- [x] Recompilar `dist\OSVJ.exe`, `--selftest` con código 0, rehacer `OSVJ-0.6-win64.zip` desde `dist\*` y verificar en extracción limpia.
