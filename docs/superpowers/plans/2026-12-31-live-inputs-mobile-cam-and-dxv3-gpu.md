# Plan de Implementación: Motor GPU DXV3 + Capturadoras + NDI + RTMP + Cámara Móvil (iPhone Web & App Android)

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eliminar el stuttering de vídeo implementando reproducción DXV3 nativa en GPU (bloques DXT1/BC1 y DXT5/BC3 por WebGL2 + caché de lectura rápida en Rust) e incorporar entradas de vídeo en vivo profesionales: capturadoras externas USB/HDMI, NDI por red, RTMP (Pull y Push) y entrada de cámaras de teléfono (Web App WebRTC para iPhone/móviles + App nativa Android en Kotlin).

**Architecture:** El plan se divide en 5 fases independientes y verificables que comparten una abstracción unificada de **Fuentes en Vivo (`LiveSource`)** en el frontend Svelte y un subsistema modular en Rust (`crates/live-inputs` + ampliación de `desktop/src-tauri`). Cada fase deja la aplicación compilando, pasando `cargo test`, `cargo clippy -D warnings`, `svelte-check` y `npx tauri build --no-bundle` sin romper ninguna función existente.

**Tech Stack:** Rust 2024 (`osvj-dxv`, `tokio`, `axum` o `tungstenite`, `rcgen`, `libloading`), Tauri 2 (IPC binario `tauri::ipc::Response` / protocolo `dxv://`), Svelte 5 + TypeScript, WebGL2 (`WEBGL_compressed_texture_s3tc`), WebRTC (`RTCPeerConnection`), MediaDevices API (UVC/DirectShow), FFmpeg low-latency bridge, Android Kotlin + CameraX + WebRTC (`mobile/android-cam`).

---

## Diagnóstico Técnico (Por qué los vídeos tironen hoy y cómo DXV3 lo soluciona)

1. **Causa raíz actual del stuttering:**
   - `desktop/src/LiveComposite.svelte` y `desktop/src/MappedOutputCanvas.svelte` reproducen archivos MP4/H.264/H.265 mediante `<video>` de WebView2.
   - H.264/H.265 son códecs **inter-frame** (GOP largos de 30–250 fotogramas): saltar de clip, hacer loop, cambiar velocidad o mezclar 3–4 capas 1080p simultáneas satura el decodificador de vídeo y produce tirones.
   - **Hallazgo clave en el repositorio:** OSVJ **ya incluye** `crates/dxv` con codificador DXV3 (`encode_frame`), lector QuickTime sin dependencias (`MovVideo::open`) y decodificador de paquetes a bloques DXT (`decode_packet -> CompressedFrame { format: Bc1 | Bc3, data }`), **pero la interfaz Tauri no los reproduce** (de hecho `LiveComposite.svelte` los bloquea porque `<video>` HTML5 no entiende `DXD3`).
2. **Solución estilo Resolume Arena (DXV3 en GPU):**
   - Cada fotograma DXV3 es **intra-frame** (independiente) y contiene bloques comprimidos **BC1 (DXT1)** o **BC3 (DXT5 con alfa)**.
   - Rust lee el fotograma exacto en O(1) usando la tabla `samples` de `MovVideo`, descomprime solo la capa LZ ligera a bloques DXT crudos y los entrega en binario sin Base64 a WebView2.
   - WebGL2 sube esos bloques **directamente a la VRAM de la tarjeta gráfica** con `gl.compressedTexImage2D` (`WEBGL_compressed_texture_s3tc`). La GPU descomprime en hardware al muestrear el shader: **~0% CPU, 60 fps reales en múltiples capas, loops instantáneos, reversa y speed ramp sin tirones**.

---

## Global Constraints

- **Compatibilidad total:** No romper Studio, Mapeo, LED Wall Builder, LightShow 3D, MIDI ni los proyectos `.osvj` guardados.
- **CI Rust estricto:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` deben pasar en verde en cada fase.
- **UI en español y estética Mac Seamless UI:** Todas las nuevas vistas y controles siguen el diseño de `desktop/src/app.css` y los 6 temas existentes.
- **Sin dependencias propietarias redistribuidas:** NDI se carga dinámicamente si el usuario tiene *NDI Runtime* instalado; sin él, OSVJ funciona normalmente sin errores.
- **Seguridad de red local:** El servidor de cámara móvil y receptor RTMP escuchan solo cuando el usuario los activa, con token/clave de sesión en el QR.

## Review Focus (Casos límite que deben cubrirse con pruebas)

1. **Archivo `.mov` DXV3 corrupto o truncado / no-DXV:** `dxv_open` / `dxv_frame` debe devolver error limpio sin panic y hacer fallback a `<video>` normal.
2. **GPU sin extensión `WEBGL_compressed_texture_s3tc`:** `DxvGpuPlayer` debe detectar ausencia de la extensión y caer limpiamente a decodificación RGBA (`to_rgba_scaled`) sin pantalla negra.
3. **Desconexión en caliente de capturadora USB o caída de Wi-Fi del teléfono:** El clip debe mostrar estado "Reconectando…" sin congelar el compositor ni la ventana de salida HDMI.
4. **iOS Safari sin HTTPS en IP LAN:** `getUserMedia` falla en HTTP plano en iPhone; el servidor móvil debe ofrecer HTTPS local autofirmado + pantalla clara de confianza de certificado y diagnóstico.
5. **NDI Runtime ausente en Windows:** La app debe arrancar sin errores de DLL faltante y ofrecer detección automática + enlace oficial de descarga.

---

## Estructura de Archivos Planificada

### Fase 1: Motor de Reproducción GPU DXV3 (Cero Tirones)
- **Modify:** `crates/dxv/src/mov.rs` — añadir `MovVideo::read_sample(&self, file: &mut File, index: usize)` y duración total / FPS calculados.
- **Create:** `desktop/src-tauri/src/dxv_player.rs` — caché LRU de sesiones `MovVideo` abiertas, lectura prefetched de fotogramas y comando Tauri binario `dxv_get_frame` (`tauri::ipc::Response` con cabecera binaria de 20 bytes + bloques DXT) + `dxv_probe`.
- **Modify:** `desktop/src-tauri/src/main.rs` — registrar `DxvPlayerState`, `dxv_probe`, `dxv_get_frame`, `dxv_resolve_cached`.
- **Create:** `desktop/src/dxvGpu.ts` — reproductor WebGL2 con `WEBGL_compressed_texture_s3tc` (`COMPRESSED_RGB_S3TC_DXT1_EXT` / `COMPRESSED_RGBA_S3TC_DXT5_EXT`), doble buffer de precarga (frame `N+1`), reloj preciso (velocidad, reversa, ping-pong, In/Out, BPM sync, Cue Points) y fallback RGBA.
- **Modify:** `desktop/src/LiveComposite.svelte` y `desktop/src/MappedOutputCanvas.svelte` — integrar `<canvas>` WebGL2 para clips DXV3 (y auto-usar el `.mov` DXV3 en caché cuando un MP4 ya fue convertido) manteniendo `<video>` solo para archivos sin convertir.
- **Modify:** `desktop/src/App.svelte` — indicador `DXV3 GPU` en celdas convertidas + botón de conversión rápida en 1 clic desde el Inspector de Clip.

### Fase 2: Capturadoras Externas (USB-HDMI, Elgato, Blackmagic, Webcams)
- **Create:** `desktop/src/liveCapture.ts` — gestor singleton de `MediaStream` por `deviceId` (enumeración en caliente con `devicechange`, perfiles 1080p60 / 1080p30 / 720p60, liberación limpia cuando ninguna capa usa el dispositivo).
- **Modify:** `desktop/src/App.svelte` — nueva sección **Capturadoras / Cámaras** dentro de la pestaña `Fuentes` (lista automática de dispositivos USB/HDMI conectados, clic para asignar a celda como `kind: 'capture'`).
- **Modify:** `desktop/src/LiveComposite.svelte` y `desktop/src/MappedOutputCanvas.svelte` — soporte de `kind: 'capture'` enlazando el `MediaStream` compartido al elemento `<video>` del compositor y salida HDMI/Virtual sin duplicar la captura.

### Fase 3: Entradas RTMP (Pull y Push) + RTSP / HLS
- **Create:** `crates/live-inputs/Cargo.toml` y `crates/live-inputs/src/lib.rs` — nuevo crate del workspace con:
  - `rtmp.rs`: gestor de ingest **RTMP Pull** (`rtmp://`, `rtsp://`, `http://...m3u8`) y **RTMP Push Server** (`rtmp://0.0.0.0:1935/live/<key>`) apoyado en `ffmpeg` low-latency (`-fflags nobuffer -flags low_delay -f mp4 -movflags frag_keyframe+empty_moov+default_base_moof`) servido por un micro-servidor HTTP/WebSocket local en `127.0.0.1:<port>` (o MJPEG/fMP4 chunked para MSE).
- **Modify:** `Cargo.toml` y `desktop/src-tauri/Cargo.toml` — integrar `osvj-live-inputs`.
- **Modify:** `desktop/src-tauri/src/main.rs` — comandos `live_input_start_rtmp`, `live_input_stop`, `live_input_list`.
- **Modify:** `desktop/src/App.svelte`, `desktop/src/LiveComposite.svelte`, `desktop/src/MappedOutputCanvas.svelte` — UI para añadir URLs RTMP/RTSP o activar servidor RTMP local (copiar URL + clave para OBS/drones) y reproducirlos como clips `kind: 'stream'`.

### Fase 4: Entradas NDI (Red Local de Video Profesional)
- **Create:** `crates/live-inputs/src/ndi.rs` — loader dinámico en runtime (`libloading`) de `Processing.NDI.Lib.x64.dll` (busca en `NDI_RUNTIME_DIR_V6`, `NDI_RUNTIME_DIR_V5` y rutas estándar de Windows):
  - Descubrimiento de emisores NDI en red (`NDIlib_find_create_v2`, `NDIlib_find_get_current_sources`).
  - Receptor `NDIlib_recv_create_v3` (formato BGRA/RGBA) que vuelca el último frame a un ring buffer atómico servido vía IPC binario (`ndi_get_frame`) o WebSocket binario local hacia WebGL2/Canvas.
  - Estado claro `NdiRuntimeStatus { available, version, dll_path }` cuando la DLL no está instalada.
- **Modify:** `desktop/src-tauri/src/main.rs` — comandos `ndi_status`, `ndi_discover`, `ndi_connect`, `ndi_disconnect`, `ndi_get_frame`.
- **Modify:** `desktop/src/App.svelte`, `desktop/src/LiveComposite.svelte`, `desktop/src/MappedOutputCanvas.svelte` — sección **NDI en Red** en `Fuentes` + receptor de alta velocidad `kind: 'ndi'`.

### Fase 5: Entrada de Teléfono (iPhone Web App + App Nativa Android)
- **Create:** `crates/live-inputs/src/mobile_cam.rs` — servidor local HTTPS + WebSocket de señalización WebRTC (certificado TLS autofirmado generado con `rcgen` en `data_dir/certs/`, IP LAN detectada automáticamente, token de sesión).
- **Create:** `crates/live-inputs/assets/mobile-cam.html` — página web autocontenida y responsive para **iPhone (Safari) y cualquier móvil**:
  - Selección de cámara (trasera / frontal / ultra gran angular), resolución (720p/1080p), FPS (30/60), linterna, bloqueo de pantalla activa (`WakeLock`), indicador de latencia/bitrate y conexión **WebRTC directa** a OSVJ.
- **Create:** `desktop/src/mobileCamReceiver.ts` — receptor WebRTC (`RTCPeerConnection`) en OSVJ que acepta múltiples teléfonos simultáneos (Cámara Móvil 1, 2, 3…) y expone sus `MediaStream` al compositor.
- **Modify:** `desktop/src/App.svelte` — modal **Cámara Móvil (QR)** en `Fuentes` que muestra el código QR escaneable, la URL HTTPS local, la lista de teléfonos conectados y botón para asignar cada teléfono a una celda (`kind: 'mobile'`).
- **Create:** `mobile/android-cam/` — proyecto Android Studio (Kotlin + Gradle + CameraX + WebRTC):
  - Escáner QR para emparejar en 1 segundo con OSVJ.
  - Captura nativa con CameraX (soporte 60fps, zoom óptico, cambio de lentes, linterna, modo cine/horizontal).
  - Mismo protocolo de señalización WebSocket + WebRTC que la web de iPhone (y opción secundaria RTMP Push).

---

## Desglose de Tareas Detallado (Ejecución Fase por Fase)

### Fase 1 — Motor GPU DXV3 (Prioridad #1: resuelve el rendimiento y tirones)

- [ ] **Task 1.1: Lectura directa de samples y metadata en `crates/dxv`**
  - Añadir `MovVideo::fps(&self) -> f32`, `MovVideo::duration_secs(&self) -> f32` y `MovVideo::read_sample(&self, file: &mut File, index: usize) -> Result<Vec<u8>, String>`.
  - Escribir test unitario que codifica 3 frames RGBA -> `.mov` DXV3 -> reabre con `MovVideo::open` -> lee sample 1 y verifica `decode_packet` devuelve `Bc1`/`Bc3` válido.
  - Verificar con `cargo test -p osvj-dxv`.

- [ ] **Task 1.2: Caché de reproductor DXV3 + IPC binario en Tauri (`desktop/src-tauri/src/dxv_player.rs`)**
  - Implementar `DxvPlayerState` (LRU de hasta 16 archivos abiertos con `File` + `MovVideo` + último frame decodificado).
  - Exponer `dxv_probe(path)` -> `{ is_dxv, width, height, texture_width, texture_height, frames, fps, format, resolved_path }` (auto-detectando si existe versión DXV3 en caché para un `.mp4`).
  - Exponer `dxv_get_frame(path, frame_index)` -> `tauri::ipc::Response` binario `[u32 magic 'DXVG', u32 format (1=BC1, 3=BC3), u32 w, u32 h, u32 tex_w, u32 tex_h, ...bloques DXT]`.
  - Verificar con `cargo clippy --workspace --all-targets -- -D warnings`.

- [ ] **Task 1.3: Renderizador WebGL2 S3TC (`desktop/src/dxvGpu.ts`) e integración en `LiveComposite` y `MappedOutputCanvas`**
  - Crear `DxvGpuCanvas.svelte` / `DxvGpuController` con contexto WebGL2, carga de `WEBGL_compressed_texture_s3tc`, subida directa `gl.compressedTexImage2D`, shader de quad con soporte de alfa premultiplicado (DXT5) y fallback automático a RGBA si la GPU no soporta S3TC.
  - Conectar reloj del clip (`speed`, `bpmSync`, `playMode: loop/once/bounce`, `inPoint`, `outPoint`, `seekRequest`) al índice de fotograma exacto.
  - Integrar en `LiveComposite.svelte` y `MappedOutputCanvas.svelte` (compartiendo el canvas WebGL2 por capa para cero decodificación duplicada).
  - Verificar con `npm run check` y `npx tauri build --no-bundle`, y probar reproducción simultánea de 4 capas 1080p DXV3 a 60fps.

### Fase 2 — Capturadoras Externas (USB-HDMI / DirectShow / UVC)

- [ ] **Task 2.1: Gestor de capturadoras (`desktop/src/liveCapture.ts`)**
  - Enumerar cámaras y capturadoras (`videoinput`), escuchar `navigator.mediaDevices.ondevicechange`, abrir streams con `getUserMedia` (resolución configurable 720p/1080p, 30/60fps) y compartir el mismo `MediaStream` entre preview, live y salida mapeada.
- [ ] **Task 2.2: UI de Capturadoras en `Fuentes` y render en `LiveComposite` / `MappedOutputCanvas`**
  - Mostrar lista de capturadoras conectadas con botón «Actualizar dispositivos», asignar a celda como `kind: 'capture'`, y manejar reconexión si se desconecta el USB.

### Fase 3 — Entradas RTMP (Pull + Push) y RTSP

- [ ] **Task 3.1: Nuevo crate `crates/live-inputs` con puente RTMP/RTSP de baja latencia**
  - Crear `crates/live-inputs` con pruebas unitarias de validación de URLs (`rtmp://`, `rtsp://`, `http(s)://...m3u8`) y gestión de procesos `ffmpeg` con cierre limpio al salir (`Drop`).
  - Servidor local `127.0.0.1` sirviendo fMP4 fragmentado para MediaSource Extensions (MSE) en WebView2.
- [ ] **Task 3.2: Comandos Tauri + UI de Streams RTMP/RTSP en `Fuentes`**
  - Permitir añadir URLs RTMP Pull o iniciar un punto de recepción RTMP Push (`rtmp://<IP-LAN>:1935/live/osvj`) para recibir señal directa de OBS, cámaras IP o Larix.

### Fase 4 — Entradas NDI (Carga Dinámica Runtime)

- [ ] **Task 4.1: Bindings FFI seguros + loader dinámico NDI en `crates/live-inputs/src/ndi.rs`**
  - Cargar `Processing.NDI.Lib.x64.dll` con `libloading` sin romper compilación ni arranque si no existe.
  - Implementar descubrimiento de fuentes NDI y recepción de frames BGRA en hilo dedicado con ring buffer sin bloqueos.
- [ ] **Task 4.2: UI de NDI en `Fuentes` + render en `LiveComposite` / `MappedOutputCanvas`**
  - Lista de fuentes NDI descubiertas en red local, estado del NDI Runtime y render directo a canvas.

### Fase 5 — Cámara Móvil (iPhone Web App + App Nativa Android)

- [ ] **Task 5.1: Servidor HTTPS + Señalización WebRTC + Web App iPhone (`mobile_cam.rs` + `mobile-cam.html`)**
  - Generar certificado TLS autofirmado con `rcgen`, detectar IP LAN del equipo, servir `mobile-cam.html` optimizada para iOS Safari (selector de lentes, 720p/1080p, 30/60fps, linterna, WakeLock) y señalizar WebRTC por WebSocket.
- [ ] **Task 5.2: Receptor WebRTC y Modal QR en OSVJ (`mobileCamReceiver.ts` + `App.svelte`)**
  - Mostrar código QR escaneable en OSVJ, listar teléfonos conectados con latencia/estado y permitir arrastrar/asignar cada teléfono a una capa en vivo.
- [ ] **Task 5.3: App Nativa Android (`mobile/android-cam/`)**
  - Crear proyecto Android en Kotlin con CameraX (multi-lente, zoom, linterna, 60fps), lector QR y cliente WebRTC compatible con el servidor de señalización de OSVJ + documentación de compilación de APK.

---

## Orden Recomendado de Ejecución

1. **Fase 1 (DXV3 GPU)** — Mayor impacto inmediato en fluidez de todo el programa (resuelve los tirones hoy mismo).
2. **Fase 2 (Capturadoras externas)** — Rápida, nativa en Windows y sin dependencias externas.
3. **Fase 5.1–5.2 (Cámara Móvil WebRTC + QR para iPhone y Android vía navegador)** — Funciona al instante en iPhone y Android sin instalar nada primero.
4. **Fase 3 (RTMP Pull/Push)** y **Fase 4 (NDI Runtime)**.
5. **Fase 5.3 (App Nativa Android en Kotlin)**.
