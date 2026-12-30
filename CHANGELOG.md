# Changelog — OpenSource VJ (OSVJ)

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
