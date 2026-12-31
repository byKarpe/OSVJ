# OpenSource VJ · OSVJ (v1.0 Beta)

**Español** | [English](README.en.md) | [Descargar v1.0 Beta](https://github.com/byKarpe/OSVJ/releases/tag/v1.0.0-beta.1) | [Changelog](CHANGELOG.md)

> **La navaja suiza open-source y gratuita para trabajar en vivo:** mezcla audiovisual VJ, conversión y reproducción **DXV3 en GPU**, diseño y mapeo de **pantallas LED**, consola de luces **DMX Art-Net con Visualizador 3D**, control **MIDI nativo Akai / Launchpad**, **capturadoras USB-HDMI**, **NDI**, **RTMP** y **cámara móvil (iPhone Web + Android)** en una sola aplicación construida sobre **Rust + Tauri 2 + Svelte 5**.

![Version](https://img.shields.io/badge/Release-v1.0.0--beta.1-8b5cf6)
![Rust](https://img.shields.io/badge/Rust-1.100+-000000?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Svelte](https://img.shields.io/badge/Svelte-5-FF3E00?logo=svelte&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-x64-0078D6?logo=windows&logoColor=white)
[![Listed on Rustyard](https://rustyard.store/badge.svg)](https://rustyard.store/apps/osvj/)

*Proyecto independiente y gratuito (licencia MIT), actualmente en **Beta abierta** en desarrollo activo. No contiene código ni activos propietarios de terceros.*

---

## Capturas reales (v1.0 Beta)

![OSVJ v1.0 Beta — Modo Estudio](docs/images/osvj-v1.0-beta-studio.png)

| Selector de Modo (Estudio VJ & LightShow DMX) | Mapeo de salida y Carta de ajuste |
| :---: | :---: |
| ![Selector de modo](docs/images/osvj-v1.0-beta-real.png) | ![Mapeo](docs/images/mapeo.png) |

---

## Descarga rápida (Windows x64 Portable)

1. Descargá **`OSVJ-1.0.0-beta.1-win64.zip`** desde [GitHub Releases](https://github.com/byKarpe/OSVJ/releases/tag/v1.0.0-beta.1).
2. Descomprimí la carpeta en tu PC.
3. Ejecutá **`OSVJ.exe`** (el paquete portable ya incluye `ffmpeg/ffmpeg.exe` listo para convertir DXV3 y recibir RTMP).

---

## Todo lo que incluye OSVJ v1.0 Beta

### 1. Motor GPU DXV3 (Conversión y Reproducción sin Tirones)
- **Codificador DXV3 por Compute Shader GPU (`wgpu 30` / WGSL)**: comprime bloques **BC1 (DXT1)** y **BC3 (DXT5 con alfa)** en paralelo directamente en tu tarjeta gráfica, con decodificación por hardware (`-hwaccel auto`) y pipeline paralelo.
- **Reproductor DXV3 nativo en GPU (WebGL2 S3TC + fallback RGBA)**: entrega binaria directa desde Rust para **EN VIVO**, **Salidas en Vivo**, **HDMI / Virtual** y **PREVIEW**.
- **Indexación automática y barra de progreso real**: guarda `*_dxv3.mov` en la misma carpeta del vídeo original, refresca el buscador al instante y muestra porcentaje real (`0%–100%`), velocidad en **FPS** y la GPU activa.

### 2. Estudio VJ estilo Resolume Arena
- **3 monitores en directo (16:9 estricto y reordenables):** **EN VIVO**, **SALIDAS EN VIVO** (muestra 1 salida completa o varias salidas lado a lado con cortes en tiempo real) y **PREVIEW**.
- **Compositor multicapa y Grupos de Capas jerárquicos:** opacidad, crossfader A/B, 11 modos de mezcla, Bypass (`B`), Solo (`S`), Expulsar (`X`), grupos dentro de grupos y ruteo por capa o grupo a cualquier corte.
- **Decks múltiples (`+ Deck`)**, **Cuantización al Beat** (`Off / 1 Beat / 1 Compás / 2 Compases`) y **Autopilot** (`→` / `🔀`).
- **Transporte avanzado de Clip:** estilo de disparo **Normal** y **Piano (Hold)**, **Loop / Una vez / Ping-Pong**, **BPM Sync**, recorte **In / Out** y **4 Cue Points**.
- **Efectos por capa (FX Rack), Auto-Transiciones, Master Composition FX (`Comp`) y Audio-Reactivo FFT** (Graves / Medios / Agudos → Latido Zoom y Flash Brillo).
- **Fuentes integradas (`Archivos` | `Fuentes`):** 9 generadores en tiempo real (Plasma, Anillos, Franjas, Damero, Estrellas, Espiral, Gradiente, Color Sólido y **Texto en Vivo**).
- **Interfaz 100% personalizable con bloqueo en vivo:** 6 temas Mac Seamless, buscador agrupado en **MOV / DXV3 sin pérdidas** y **MP4 / Otros**, clic derecho directo en archivos y clips, botón de nombre sobre cada clip para Preview, monitores y paneles arrastrables + botón **`🔒 Bloquear diseño`**.

### 3. Creador de Pantallas LED y Mapeo Avanzado
- **Creador de Formas LED (`LED`):** cabinets con Pitch real (`P1.25` a `P10.0`), formatos reales (500×500, 500×1000, 600×337.5, 960×960 mm), orientación H/V, calculador de Procesador de Vídeo (NovaStar / Brompton / Colorlight), puertos 1G necesarios, bloques magnéticos y guía de patcheo.
- **Mapeo de salida (HDMI / Salida Virtual):** selección múltiple con `Shift+Clic` o cuadro arrastrado, rotación por corte, proporción 1:1 sin deformar el vídeo base y **«Ver capa sobre cortes»** mostrando el vídeo base completo semitransparente para reencuadrarlo fácilmente.

### 4. Entradas de Vídeo en Vivo y Cámara Móvil
- **Capturadoras externas USB-HDMI** (Elgato, Cam Link, Blackmagic, OBS Virtual Cam y webcams) hasta 1080p60.
- **RTMP (Pull y Servidor Push local) + RTSP / SRT / HLS** en baja latencia.
- **NDI en red local** con carga dinámica de `Processing.NDI.Lib.x64.dll` (cuando *NDI Tools* está instalado).
- **Cámara Móvil por Wi-Fi (iPhone Web App + App Android):** servidor HTTPS embebido con **QR vectorial 100% offline**, WebRTC P2P y fallback automático **Wi-Fi Directo por WebSocket** a prueba de firewall, más proyecto nativo Android en Kotlin (`mobile/android-cam/`).
- **Slots de entrada externa en celdas vacías:** clic derecho en cualquier celda vacía para reservar el slot y asignarlo en caliente desde **Entradas**.

### 5. Control MIDI Nativo (Akai + Launchpad)
- **Perfiles nativos Akai** (`APC Mini / mk2`, `APC40 / mkII`, `LPD8 / MPK Mini`) y **Launchpad Genérico 8×8** (Programmer/MK2 y XY) con **LED Feedback** en pads y **MIDI Learn** libre tanto en Estudio como en LightShow.

### 6. LightShow DMX 3D (Art-Net Multiuniverso)
- **Visualizador 3D interactivo en tiempo real:** cámara orbital 3D (vistas 3D, Frente, Arriba, DJ), layouts físicos (Truss, Piso, Arco, Doble fila), humo volumétrico y selección directa haciendo clic en cada luz.
- **Orden de luces y secuencias:** reordená fixtures (`◀`/`▶`, `▲`/`▼`) y escenas en el **Cue List** sincronizado al BPM.
- **24 fixtures integrados + Open Fixture Library + 15 presets de club/fiesta** (Ballyhoo, Abanico, Tilt Drop, Flyout, Cruce en X, Policía, Fuego, Blinder, Rave UV, etc.) + **Freeze**, **TAP BPM**, **Override Buttons** y **Submasters**.

---

## Compilar desde el código fuente

Requisitos: **Node.js 20+**, **Rust 1.85+** (toolchain `1.100.0` en `rust-toolchain.toml`) y **WebView2** (incluido en Windows 11).

```powershell
cd desktop
npm install
npm run tauri dev               # modo desarrollo
npx tauri build --no-bundle     # compilación release
```

El ejecutable compilado se genera en `desktop/src-tauri/target/release/osvj-desktop.exe`.

### App Nativa Android (`mobile/android-cam/`)
Abre `mobile/android-cam/` en Android Studio o ejecuta `./gradlew assembleDebug` para compilar el APK de **OSVJ Cam** (Kotlin + CameraX).

---

## Estructura del repositorio

```text
crates/
  dxv/             codificador DXV3 por GPU (wgpu Compute Shader) + demuxer/decodificador .mov
  live-inputs/     puente RTMP Pull/Push & RTSP, loader NDI dinámico y servidor Cámara Móvil HTTPS/WebRTC
  dmx/             motor LightShow Art-Net multiuniverso, 24 fixtures, presets club y estado 3D
  video-io/        detección multi-ruta de ffmpeg y streaming de vídeo
  output-mapping/  cortes, lienzos y carta de ajuste
  project-model/   composición, capas, clips, efectos, salidas y cortes
  project-format/  esquema versionado, guardado atómico y autosave
  media-library/   generadores, imágenes, GIF, secuencias y miniaturas
  render-graph/    Frame RGBA, mezcla de capas y escalado
  transport/       reloj monotónico, BPM, beat/bar y cuantización
  audio-engine/    reproducción de audio y análisis FFT
  diagnostics/     logs, autosave y rutas de datos
  app-shell/       interfaz clásica egui (v0.7)
desktop/
  src/             Svelte 5 + TypeScript (Estudio, LightShow 3D, LED Builder, MIDI, Entradas, DXV3 WebGL2)
  src-tauri/       backend Tauri 2 / Rust con IPC binario DXV3 y NDI
mobile/
  android-cam/     app nativa Android en Kotlin (OSVJ Cam)
docs/              plan de desarrollo, capturas y arquitectura
```

## Verificación

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd desktop && npm run check
```
