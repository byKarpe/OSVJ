# Changelog — OpenSource VJ (OSVJ)

## v1.2.0 (LightShow 3D Stage Designer, Chauvet DJ Xpress USB DMX y Multiplataforma)

### Diseñador de Escenario 3D en LightShow (`Escenario 3D`)
- **Constructor de Truss por metros (opcional y configurable antes de añadir):** creá puentes horizontales, torres/tótems verticales, arcos 3D y cabinas DJ indicando largo, altura, posición `X/Z` y rotación `Y` en metros, más presets rápidos (`Club 8m`, `Festival`, `Tótems Chauvet`, `Vacío`).
- **Drag-and-drop de fixtures al escenario 3D:** arrastrá fixtures ya parcheados directo al escenario con **Imán a Truss (Snap)** opcional y mové luces colocadas arrastrándolas en 3D.
- **Menú contextual DMX con clic derecho sobre cualquier móvil / luz 3D:** cambiá **Universo DMX**, **Dirección DMX** (`1–512` + botón automático **`Libre`**), **Grupo**, **Invertir Pan / Tilt**, **Montaje 3D** (`Colgado`, `Piso`, `Tótem`) y coordenadas finas `X / Y / Z (m)` con sincronización instantánea al motor Rust.

### Soporte USB DMX Multi-Protocolo + Chauvet DJ Xpress Nativo
- **Driver dinámico Chauvet DJ Xpress (`efk_hardware.dll`):** soporte directo para **Chauvet DJ Xpress 100 / 512 / 512S / 512 Plus / 1024** cargando dinámicamente `efk_hardware.dll` desde la instalación de ShowXpress (hasta 16 universos simultáneos sin tener ShowXpress abierto, con codificación exacta del búfer `EFK_send_dmx`).
- **ENTTEC DMX USB Pro / DMXking ultraDMX** y **Open DMX USB / FTDI RS-485** (250.000 baudios 8N2 con pulso *BREAK* + *MAB*) con detección automática de puertos `COM*` / `/dev/ttyUSB*` / `/dev/cu.*` por universo.
- **Catálogo Chauvet DJ / Chauvet Pro:** 10 nuevos perfiles integrados (`Intimidator Spot 260 / 375Z / 160 ILS`, `Beam 140SR`, `GigBAR Move+ILS`, `SlimPAR Pro H`, `COLORband PiX-M`, `Hurricane Haze 4D`, `Rogue R2X Wash`, `Maverick MK2 Spot`), salida real de canales **Ámbar** y **UV**, y presets `Chauvet Totem Pista` e `ILS`.

### Deploy Multiplataforma y Rustyard (Display en Inglés)
- **Builds automatizados para Windows x64 (`OSVJ-1.2.0-win64.zip`), Linux (`.deb`, `.rpm`, `.AppImage`) y macOS (`aarch64` Apple Silicon + `x86_64` Intel `.dmg`)**.
- **Display completo en inglés para Rustyard ([README.en.md](README.en.md))** y manifiesto actualizado ([docs/rustyard-osvj.toml](docs/rustyard-osvj.toml)).

## v1.0.0-beta.1 (1.0 Beta — La Navaja Suiza para Trabajar en Vivo)

> **Nota del proyecto:** Estamos construyendo una **navaja suiza open-source y gratuita** con todo lo necesario para trabajar en vivo — visuales, mapeo LED, iluminación DMX en 3D, MIDI, capturadoras, NDI, RTMP y cámaras móviles en un solo programa.

### Motor de Vídeo GPU DXV3 (Conversión y Reproducción sin Tirones)
- **Codificador DXV3 por Compute Shader GPU (`wgpu 30` / WGSL)**: comprime bloques BC1 (DXT1) y BC3 (DXT5 con alfa) directamente en la tarjeta gráfica con decodificación hardware (`-hwaccel auto`) y pipeline paralelo.
- **Reproductor DXV3 nativo en GPU (WebGL2 S3TC + fallback RGBA)**: entrega binaria directa desde Rust sin Base64 para **EN VIVO**, **Salidas en Vivo**, **HDMI/Virtual** y **PREVIEW**.
- **Indexación automática y barra de progreso real**: guarda el `*_dxv3.mov` junto al archivo original, refresca la carpeta al terminar y muestra porcentaje real (`0%–100%`), velocidad en FPS y nombre de tu GPU.
- **Detección automática de FFmpeg**: localiza `ffmpeg.exe` incluido junto al programa, en `dist/ffmpeg/`, `C:\ffmpeg\bin`, Winget/Scoop/Choco y `PATH`.

### Estudio VJ estilo Resolume Arena
- **3er Visor `SALIDAS EN VIVO`**: muestra 1 salida completa o varias salidas lado a lado con los cortes en tiempo real.
- **Grupos de Capas jerárquicos**: crea grupos, asígnalos dentro de otros grupos, controla opacidad/bypass/expulsión grupal y rutéalos a cortes en Mapeo.
- **Decks múltiples (`+ Deck`), Cuantización al Beat (`Q: Off / 1 Beat / 1 Compás / 2 Compases`) y Autopilot (`→` / `🔀`)**.
- **Fuentes integradas (`Archivos` | `Fuentes`)**: 9 generadores en tiempo real (Plasma, Anillos, Franjas, Damero, Estrellas, Espiral, Gradiente, Color Sólido y **Texto en Vivo**).
- **Transporte avanzado de Clip**: modo **Piano (Hold)**, **Loop / Una vez / Ping-Pong**, **BPM Sync**, recorte **In/Out** y **4 Cue Points**.
- **Auto-Transiciones por capa**, **Master Composition FX (`Comp`)** y **Audio-Reactivo FFT en vivo** (Graves / Medios / Agudos → Latido Zoom y Flash Brillo).
- **Interacción estilo Arena**: botón de nombre sobre cada clip para **PREVIEW**, doble clic en imagen para **LIVE**, clic derecho directo para menú completo, buscador agrupado en **MOV / DXV3 sin pérdidas** y **MP4 / Otros**, **monitores y bloques arrastrables** con botón **`🔒 Bloquear diseño`**, y nombre de proyecto editable.
- **Mapeo LED corregido**: proporción real 1:1 del vídeo base en cortes (sin apaisarse) + **«Ver capa sobre cortes»** mostrando el vídeo base completo semitransparente para reencuadrar.

### Entradas de Vídeo en Vivo y Cámara Móvil
- **Capturadoras externas USB-HDMI** (Elgato, Cam Link, Blackmagic, OBS Virtual Cam, webcams) con detección en caliente hasta 1080p60.
- **Entradas RTMP (Pull y Servidor Push local) + RTSP / SRT / HLS** en baja latencia.
- **Entradas NDI en red local** con carga dinámica de `Processing.NDI.Lib.x64.dll` (sin errores si no está instalada).
- **Cámara Móvil por Wi-Fi (iPhone Web App + App Android)**: servidor HTTPS local con **QR vectorial 100% offline**, WebRTC P2P y fallback automático **Wi-Fi Directo por WebSocket** a prueba de firewall, más proyecto nativo Android Kotlin en `mobile/android-cam/`.
- **Slots de entrada externa en celdas vacías**: crea slots vacíos desde clic derecho y asígnalos en caliente desde **Entradas**.

### Control MIDI Nativo (Akai + Launchpad)
- **Perfiles nativos Akai** (`APC Mini / mk2`, `APC40 / mkII`, `LPD8 / MPK Mini`) y **Launchpad Genérico 8×8** (Programmer/MK2 y XY clásico) con **LED Feedback** en pads y **MIDI Learn** libre para Estudio y LightShow.

### LightShow DMX 3D y FreeStyler X2
- **Visualizador 3D en tiempo real**: cámara orbital 3D (vistas 3D, Frente, Arriba, DJ), layouts físicos (Truss, Piso, Arco, Doble fila), humo volumétrico, haces por categoría de luz y clic para seleccionar fixtures.
- **Orden de luces (`◀`/`▶`, `▲`/`▼`) y orden de escenas en Cue List** para armar secuencias exactas.
- **24 fixtures integrados + 15 presets de fiesta/club** (Ballyhoo, Abanico, Tilt Drop, Flyout, Cruce en X, Policía, Fuego, Blinder, Rave UV, etc.) + **Freeze**, **TAP BPM**, **Override Buttons** y **Submasters**.

## v0.14.0

### Nuevas funciones profesionales para pantallas LED y Mapeo
- **Creador de Formas de Pantallas LED (`LED` en menú lateral)**:
  - Cabinets con Pitch real (`P1.25` hasta `P10.0`), formatos reales (500×500 mm, 500×1000 mm, 600×337.5 mm 16:9, 960×960 mm Outdoor) y orientación **Horizontal / Vertical**.
  - **Pop-up y calculador real de Procesador de Vídeo** (NovaStar / Brompton / Colorlight): calcula resolución LED real en PX, dimensiones físicas en metros, puertos Ethernet 1G necesarios (`650.000 px/puerto`) y factor de escala frente a la salida del procesador.
  - **Bloques arrastrables con imán magnético** y animación de pegado al acercar cabinets.
  - **Guía de patcheo de paneles**: punto de entrada de vídeo configurable (esquinas o clic directo en un cabinet), dirección de señal (Serpiente H/V, Z H/V) y coloreado automático por puerto.
  - **Generación automática de cortes en Mapeo** con detección de sentido del vídeo y menor zoom posible.
- **Compositor de salida sincronizado (`MappedOutputCanvas`)**:
  - 1 solo decodificador de vídeo por capa activa (aunque existan decenas de cabinets), con recorte exacto `src → dst` por cabinet, preview en vivo directo dentro de **Mapeo de salida** y carta de ajuste visible por corte tanto en **Salida Virtual** como en **HDMI**.
- **Control avanzado de cortes en Mapeo**:
  - **Selección por cuadro arrastrado (marquee)** y **`Shift + Clic` / `Ctrl + Clic`** para seleccionar varios cortes, **moverlos en grupo** por el lienzo y cambiar masivamente su **entrada de vídeo (Capa / Grupo)**, opacidad, visibilidad o rotación.
  - **Botón girar/rotar (`↻ +90° / ↺ -90° / 0°`)** por cada corte y en edición masiva.
  - **Ver capa entera sobre los cortes**: marco interactivo amarillo sobre los cortes para mover y escalar la capa en directo.
- **Consola lateral `FX`**: nuevo botón en el menú lateral para controlar los efectos de todas las capas simultáneamente.
- **Layout autoajustable + 16:9 estricto**: paneles laterales con límites proporcionales (`clamp()`) y monitores **EN VIVO** y **PREVIEW** bloqueados a proporción **16:9 exacta** con `container-type: size`.
- **Confirmación al reemplazar clips arrastrados**: al arrastrar un vídeo desde la biblioteca o Windows sobre una celda ocupada, pregunta antes de sobrescribirlo.

### Correcciones críticas
- **Salida Virtual / HDMI en pantalla blanca**: `toggle_live_output` pasado a `async fn` (elimina el deadlock de WebView2 en Windows), fondo negro nativo y sincronización directa por eventos Tauri (`push_live_output_state` / `get_live_output_state`).
- **Botones de cerrar, minimizar y maximizar**: desconectados de `data-tauri-drag-region` y conectados al comando Rust `window_action`.
- **Carta de ajuste en Mapeo**: solo se muestra al activar el check; desactivada muestra el vídeo en vivo o rejilla neutra.
- **Menú contextual de WebView2**: bloqueado globalmente fuera de campos de texto.
- **Panel `FX` vacío**: corregida la mutación insegura de `$state` en `getLayerFx` bajo Svelte 5.

## v0.13.0

### Novedades estilo Resolume Arena
- **Compositor multicapa en tiempo real (`EN VIVO`)**: mezcla todas las capas activas en GPU con opacidad por capa, opacidad maestra, crossfader A/B con botones rápidos `A`/`B`, 11 modos de mezcla (`Normal`, `Add`, `Screen`, `Multiply`, `Lighten`, `Darken`, `Overlay`, `Difference`, `Exclusion`, `HardLight`, `SoftLight`), transformaciones y efectos en vivo.
- **Salidas de vídeo HDMI / externas y Salida Virtual**: selector de salidas desde el botón **Salida ▾** y desde **Mapeo de salida** con detección automática de pantallas físicas (HDMI/DisplayPort), opción de **Salida Virtual** en ventana independiente, resolución personalizada en **PX** (con presets 720p, 1080p, 4K y 9:16 vertical) y pantalla completa con doble clic o tecla `F`.
- **Sector de Efectos VJ por capa (FX Rack)**: pestaña **Efectos** en el Inspector + botón rápido `FX` en cada capa, con presets (**Strobo**, **Glitch**, **Neón**, **B&N**) y controles en tiempo real: **Strobo (BPM)**, **Glitch RGB**, **Latido BPM**, **Borde Neón con selector de color**, **Scanlines/CRT**, **Viñeta**, **Espejo H/V**, **Brillo**, **Contraste**, **Saturación**, **Matiz**, **B&N**, **Sepia**, **Desenfoque** e **Invertir**.
- **Controles por capa y generales**: botones `X` (expulsar), `B` (bypass/blackout), `S` (solo), `A/—/B` (crossfader), `+ Capa` dinámico, `TAP` Tempo, `Sync`, `/2`, `×2`, indicador visual de 4 tiempos y transformación de capa y lienzo en **PX**.
- **Paneles completamente redimensionables**: barras arrastrables entre **Medios ↔ Centro**, **Centro ↔ Inspector**, **EN VIVO ↔ PREVIEW** y **Monitores ↔ Matriz de clips** (con guardado automático y opción de restablecer diseño).
- **Sistema de 6 temas Mac Seamless**: Índigo (predeterminado), Dark Mode · Arena, Cyber Neon, Sunset Club, Emerald Matrix y Crimson Stage.
- **Arrastrar clips (Drag & Drop)**: arrastra uno o varios archivos directamente desde carpetas de Windows o desde la biblioteca interna a cualquier celda de la matriz.
- **Interacción con clic derecho**: 1 clic derecho carga la celda/capa en **PREVIEW**; doble clic derecho abre el menú contextual con opciones de celda y capa.

### Correcciones y mejoras de rendimiento (CPU / GPU)
- **Reducción drástica de uso de CPU en reposo**: eliminada la animación infinita de `filter: blur(80px)` detrás de paneles con `backdrop-filter: blur(26px)` en WebView2.
- **Optimización de `i18n.ts`**: `MutationObserver` deja de recorrer el DOM entero en cada cambio de estado; en español no consume CPU y en inglés solo actualiza nodos mutados.
- **Conversión DXV3 acotada**: `crates/dxv` ahora usa un `rayon::ThreadPool` dedicado con límite de hilos para no saturar el 100 % de la CPU en segundo plano.
- **Hilo DMX y sondeo de LightShow**: el hilo `osvj-lightshow` duerme `250 ms` cuando Art-Net está apagado y la UI consulta `lightshow_status` en lugar de clonar todo el proyecto.
- **Vista previa de Mapeo**: deja de renderizar PNGs en CPU cada segundo cuando no está activa la carta de ajuste.
- **Pausa real de vídeo**: los elementos `<video>` se pausan automáticamente en Pausa, Blackout, capa oculta o al cambiar de panel/modo.
- **Botones de ventana (cerrar/minimizar/maximizar)**: corregido el manejo de `appWindow` y permisos de Tauri (`core:window:default`, `core:event:default`).
- **Ventana de salida en blanco**: corregida la carga de `index.html` y detección de `OutputWindow` por `label` de Tauri en builds release.
