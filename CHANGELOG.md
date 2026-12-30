# Changelog — OpenSource VJ (OSVJ)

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
