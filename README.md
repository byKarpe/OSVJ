# OpenSource VJ · OSVJ

**Español** | [English](README.en.md)

**Mezclador audiovisual VJ en directo**, con motor en **Rust** y una nueva interfaz de escritorio de estilo **macOS moderno** construida sobre **Tauri 2 + Svelte 5 + TypeScript**.

![Rust](https://img.shields.io/badge/Rust-1.100+-000000?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Svelte](https://img.shields.io/badge/Svelte-5-FF3E00?logo=svelte&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-x64-0078D6?logo=windows&logoColor=white)
[![Listed on Rustyard](https://rustyard.store/badge.svg)](https://rustyard.store/apps/osvj/)
[![Rustyard crew: Deckhand](https://rustyard.store/crew/deckhand.svg)](https://github.com/rustyardorg/rustyard/pulls?q=is%3Apr+is%3Amerged+author%3AbyKarpe)

Proyecto independiente: no contiene código, activos ni formatos de terceros y no busca compatibilidad binaria con ningún producto comercial.

| Splash de precarga con caché | Estudio unificado | Mapeo con carta de ajuste |
| --- | --- | --- |
| ![Splash](docs/images/splash.png) | ![Estudio](docs/images/estudio.png) | ![Mapeo](docs/images/mapeo.png) |

## Dos experiencias, un mismo proyecto

| | **OSVJ Desktop UI** (`desktop/`) | **OSVJ Clásico** (`crates/app-shell/`) |
| --- | --- | --- |
| Interfaz | Tauri 2 + Svelte 5 + TypeScript | eframe / egui |
| Estilo | Glass oscuro índigo/violeta, animaciones, splash | Tema Mac Seamless |
| Estado | **v0.12 · base moderna en migración activa** | **v0.7 · motor completo** |
| Sesión VJ | Biblioteca, monitores, lanzador 8 columnas × 4 capas, “Ahora sonando”, inspector | Composición GPU, audio, efectos, salidas, grabación, MIDI/OSC/DMX |

### Novedades de la interfaz v0.12

- **Interfaz bilingüe Español / English:** selector `ES | EN` en la barra superior, detección del idioma del sistema al primer arranque y preferencia guardada. Disponible en OSVJ Desktop y OSVJ Clásico. La interfaz y los README están completamente en ambos idiomas.
- **Selector de modo tras el splash:** al terminar la precarga la app pregunta si entrar en **Modo Estudio** (video, mapeo, DXV3) o **Modo LightShow** (consola DMX en vivo). Se puede cambiar de modo desde la barra superior o el menú.
- **Modo LightShow (primera versión):**
  - universos DMX configurables con salida Art-Net multiuniverso de 512 canales;
  - parcheo de fixtures con perfil, modo, universo, dirección y grupo;
  - catálogo integrado de perfiles genéricos (Beam, Wash, Spot, PAR, Strobe, Dimmer, Barra LED);
  - buscador online de **Open Fixture Library** con caché local e importación de marcas/modelos reales;
  - creador de fixtures con canales ordenados y funciones DMX;
  - consola de pads: movimientos y efectos/colores aplicados a los fixtures o grupos seleccionados;
  - **constructor de movimientos y efectos:** crea movimientos propios (círculo, óvalo, cuadrado, triángulo, rombo, infinito, lado a lado, zigzag, con tamaño, velocidad, desfase y espejo) y efectos combinando colores, modo de color (fijo, pasos, transición, arcoíris) e intensidad (pulso, respiración, parpadeo, strobe); se guardan en el launchpad como pads propios;
  - botón **Mezclar efectos** con capa temporal: mantener presionado un pad (por ejemplo Strobe) lo superpone y al soltar vuelve automáticamente al efecto base.
- **Estudio unificado:** biblioteca con miniaturas a la izquierda, transporte + monitores **EN VIVO / PREVIEW** + lanzador de clips en el centro, y **Ahora sonando** + selección a la derecha. Todo se ve en una sola ventana.
- **Ventana Mac Seamless:** sin barra de título del sistema, semáforos propios, fondo continuo con halos de luz y superficies de cristal.
- **Splash de precarga:** comprueba motor/shaders, lee la biblioteca y genera solo las miniaturas que falten o hayan cambiado, mostrando el progreso. Incluye **Arrancar sin precargar**.
- **Caché persistente:** miniaturas en disco indexadas por ruta + tamaño + fecha de modificación + versión, y sello de caché de motor/shaders por versión del programa.
- **Pregunta inicial DXV3:** si hay vídeos que no están en formato GPU, ofrece convertirlos a DXV3, usarlos sin convertir o no volver a preguntar. La conversión usa caché en disco (`%LOCALAPPDATA%\OSVJ\dxv`), codificación DXT en paralelo y se puede seguir trabajando en segundo plano.
- **Mapeo de salida por cortes (slices):** editor con varias salidas, lienzo interactivo (arrastrar/redimensionar), recorte de origen, destino en píxeles, opacidad, suavizado, rectángulo/elipse con redondeo, perspectiva de 4 esquinas y vista previa renderizada con el mismo crate `output-mapping` que usa el motor. Incluye **carta de ajuste** propia con rejilla, círculos y dos cuadros dinámicos: hora + tamaño de pantalla, y nombre + tamaño del corte seleccionado, actualizados al mover o redimensionar.
- **Actualizaciones desde GitHub:** al arrancar (y desde Ajustes) consulta las releases `vX.Y.Z` de `byKarpe/OSVJ`, avisa si hay una versión más nueva y ofrece descargarla desde GitHub.
- **Monitor de recursos:** CPU, RAM, GPU, estado de `ffmpeg` y objetivo de FPS en el pie.
- **Ajustes y convertidor** como paneles deslizantes de cristal integrados en el estudio, sin ventanas aparte.
- **Backend Rust real:** el frontend consume los crates `project-model`, `project-format`, `media-library`, `video-io`, `dxv`, `output-mapping`, `render-graph` y `diagnostics` mediante comandos Tauri tipados y tareas en segundo plano (`spawn_blocking`).

> La interfaz v0.12 es la nueva base visual y de producto. La conexión del compositor GPU en tiempo real, la reproducción de audio/vídeo y los controles MIDI/OSC/DMX/grabación del motor completo se están migrando desde `crates/app-shell`; esa app clásica sigue funcionando al 100 % mientras tanto.

## Motor y funcionalidades (OSVJ Clásico v0.7)

- **Composición GPU (`wgpu`)** con 13 modos de mezcla, opacidad, transformaciones y presentación directa en ventana y salidas.
- **DXV3 nativo en GPU:** demuxer `.mov`, decodificador DXT propio y texturas BC1/BC3 comprimidas; conversión a DXV3 con `ffmpeg` y cola que se pausa durante la reproducción o grabación.
- **Vídeo y medios:** reproducción por `ffmpeg` en streaming, PNG/JPEG/WebP/BMP, GIF animado, secuencias de imágenes, audio (MP3, WAV, FLAC, OGG, M4A) y 9 generadores procedurales.
- **Capas y efectos:** opacidad, crossfader A/B, máscaras, transiciones con curva, LFO sincronizado al BPM, piloto automático y 13 efectos más plugins declarativos.
- **Salidas y grabación:** salidas múltiples con cortes, corrección de perspectiva, formas para pantallas LED, apagón y grabación MP4 H.264.
- **Control en directo:** MIDI con MIDI learn, OSC por UDP y Art-Net/DMX.
- **Proyecto:** formato `.osvj` versionado, guardado atómico, autosave y `OSVJ.exe --selftest`.

## Empezar con la nueva interfaz (v0.12)

Requisitos: **Node.js 20+**, **Rust 1.85+** (el repo fija `1.100.0` en `rust-toolchain.toml`) y **WebView2** (incluido en Windows 11).

```powershell
cd desktop
npm install
npm run tauri dev
```

Compilar el ejecutable:

```powershell
cd desktop
npx tauri build --debug --no-bundle   # desarrollo
npx tauri build --no-bundle           # release
```

El binario queda en `desktop/src-tauri/target/<perfil>/osvj-desktop.exe`.

### Publicar una actualización (GitHub Releases)

La interfaz comprueba `https://api.github.com/repos/byKarpe/OSVJ/releases` y solo tiene en cuenta releases **no preliminares** cuya etiqueta sea semántica con el formato `vX.Y.Z` (por ejemplo `v0.10.0`). Para publicar una versión nueva:

1. Subir la versión en `desktop/src-tauri/Cargo.toml`, `desktop/src-tauri/tauri.conf.json` y `desktop/package.json`.
2. Compilar con `npx tauri build --no-bundle` (o el empaquetado que corresponda).
3. Crear una release nueva en GitHub con etiqueta `vX.Y.Z`, sin marcar “pre-release”, y adjuntar el ejecutable o ZIP portable.
4. Opcional: poner las notas del cambio en la descripción de la release; la app las muestra en el aviso de actualización.

La app avisa con las opciones **Descargar**, **Más tarde** y **No avisar de esta versión**; la descarga se abre en el navegador desde la página de la release.

## Empezar con OSVJ Clásico (v0.7)

```powershell
cargo run -p osvj-app-shell                  # abre la interfaz egui
cargo run -p osvj-app-shell -- --selftest    # autodiagnóstico sin ventana
```

Compilar el ejecutable de distribución:

```powershell
cargo build --release -p osvj-app-shell
Copy-Item target\release\OSVJ.exe dist\OSVJ.exe
```

`ffmpeg` es opcional y no se incluye en las releases: `packaging/AVISO-ffmpeg.txt` documenta el build recomendado, su origen y su SHA-256. OSVJ solo ejecuta un `ffmpeg` cuyo SHA-256 coincida (por ejemplo en `%LOCALAPPDATA%\OSVJ\ffmpeg\ffmpeg.exe`); para usar otro build hay que definir `OSVJ_FFMPEG` y `OSVJ_ALLOW_CUSTOM_FFMPEG=1`. Las rutas de medios se limitan a la carpeta personal y a las carpetas autorizadas con el selector nativo.

## Estructura del repositorio

```text
crates/
  app-shell/       app clásica egui: estado, motor y UI; también expone el legacy CLI
  dxv/             codificador, reproductor DXV3 y muxer QuickTime mínimo
  project-model/   composición, capas, clips, efectos, salidas y cortes
  project-format/  esquema versionado, guardado atómico y autosave
  media-library/   generadores, imágenes, GIF, secuencias y miniaturas
  transport/       reloj monotónico, BPM, beat/bar y cuantización
  video-io/        reproducción DXV3 nativa y vídeo por ffmpeg en streaming
  render-graph/    Frame RGBA, mezcla de capas y escalado
  effects/         efectos nativos sobre frames
  output-mapping/  cortes, lienzos y patrón de prueba
  diagnostics/     logs, autosave y rutas de datos
  audio-engine/    reproducción de audio y análisis de espectro (FFT)
  control-midi/    entrada MIDI (midir)
  control-osc/     servidor OSC por UDP
  dmx/             salida Art-Net/DMX
  recording/       grabación MP4 vía ffmpeg
  plugin-api/      contrato de plugins declarativos
desktop/
  src/             Svelte 5 + TypeScript (estudio unificado, splash, paneles)
  src-tauri/       backend Tauri/Rust conectado a los crates del motor
docs/              especificación, arquitectura, guía rápida, control y matriz de funciones
scripts/           verificación de arquitectura y pruebas de interfaz
.github/workflows/ CI de formato, clippy, tests y licencias
```

## Verificación

```powershell
cargo check  --workspace
cargo test   --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt    --all -- --check
.\scripts\check-architecture.ps1

cd desktop
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
```

Reglas de dependencia en `docs/ARCHITECTURE.md`; presupuesto de rendimiento y método de medida en `docs/PERF-BUDGET.md`.

## Documentación

| Documento | Para qué |
| --- | --- |
| `docs/QUICKSTART.md` | Guía de uso paso a paso, atajos y resolución de problemas |
| `docs/CONTROL.md` | Mapa MIDI, direcciones OSC, canales DMX, grabación y plugins |
| `docs/SPEC.md` | Contrato de producto: plataforma, modelo, tiempo real, criterios |
| `docs/ARCHITECTURE.md` | Capas, dependencias permitidas, hilos y aislamiento |
| `docs/FUNCTION-MATRIX.md` | Qué entra en cada versión y qué se aplaza |
| `docs/USER-CASES.md` | Casos de usuario verificables |
| `docs/PERF-BUDGET.md` | Presupuesto de frame/audio y método de medida |
| `docs/CRATE-DECISIONS.md` | Dependencias, licencias y registro de decisiones |

## Convenciones

- Documentación de producto e interfaz en español e inglés; identificadores y comentarios de código en inglés cuando corresponde.
- `rustfmt` y `clippy -D warnings` sin excepciones locales; los `allow` se justifican en el sitio.
- `unsafe` aislado y comentado.
- Un cambio de esquema de proyecto sube `schema_version` y añade su migración con fixture.
- Ningún medio de prueba de terceros en el repositorio: se generan fixtures sintéticos.

## Licencia

Proyecto **Open Source** publicado bajo licencia **MIT**. Consulta [`LICENSE`](LICENSE).
