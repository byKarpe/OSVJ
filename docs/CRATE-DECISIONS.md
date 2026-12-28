# Decisiones de dependencias y licencias

Criterio `AC-05`. Estado: la v0.3 usa un conjunto mínimo de dependencias, registrado en §4. Este
documento fija además los candidatos para las funciones aún no implementadas y cómo se
decidirán. La lista de `roadmap` §4 se trata aquí como hipótesis, no como decisión.

---

## 1. Reglas

1. Ninguna dependencia entra en un crate sin una fila en la tabla §2 y una entrada en el registro
   §4. Añadir una dependencia "de paso" en un PR es motivo de rechazo.
2. Las dependencias del **dominio** (`project-model`, `transport`) se limitan a `std` y, como
   mucho, `serde` + `thiserror`. Todo lo demás se justifica por escrito.
3. Preferir `std` antes que un crate. Preferir un crate mantenido antes que dos pequeños.
4. Versiones fijadas por mayor en `Cargo.toml`; el lockfile es la verdad reproducible.
5. `cargo deny` bloquea licencias fuera de la lista de `deny.toml`, avisos de seguridad y
   wildcards. Toda excepción se registra aquí con fecha y motivo.
6. Un `unsafe` en una dependencia no es descalificatorio, pero se revisa su superficie y se
   aísla tras un wrapper propio.
7. Nada de dependencias que arrastren GPL/LGPL al binario distribuido sin decisión explícita.

---

## 2. Candidatos por función

| Función | Candidatos | Criterio decisivo | PoC | Estado |
| --- | --- | --- | --- | --- |
| Ventana y eventos | `winit` | Madurez en Windows, DPI, multi-monitor, fullscreen sin bordes | 1 | Candidato |
| UI | `egui` (inmediata) vs `iced` (retenida) vs UI propia | Coste de grid de clips con drag&drop y 60 fps junto al render | 1 | Candidato |
| GPU | `wgpu` + `naga` | DX12/Vulkan estables, control de swapchain y timestamps | 1 | Candidato |
| Ventana+GPU integración | `wgpu` surface nativo | Evitar capas extra que añadan latencia | 1 | Candidato |
| Decode de vídeo | `ffmpeg-next` / `ffmpeg-sys-next` (FFmpeg LGPL), decoders nativos, Media Foundation | Cobertura, latencia, licencia y facilidad de build en Windows | 2 | Candidato |
| Decode de imagen | `image` | Formatos del MVP, alpha, secuencias | 2 | Candidato |
| Decode de audio | `symphonia` (vía `rodio`) | WAV/FLAC/Vorbis/Opus/MP3, streaming | 3 | Adoptado v0.2 |
| Salida de audio | `rodio` + `cpal` (WASAPI compartido) | Latencia suficiente, recuperación simple, sin callback propio | 3 | Adoptado v0.2 |
| Ring buffer tiempo real | `rtrb` vs `crossbeam-queue` | SPSC sin locks y sin alloc en el callback | 3 | Candidato |
| Reloj / tiempo | `std::time::Instant`; `quanta` si hace falta | Monotónico y barato; evitar dependencias de más | 4 | Candidato |
| Matemáticas | `glam` | Transformaciones 2D/3D, SIMD, tamaño | 1 | Candidato |
| Serialización | `serde` + `serde_json` / `ron` / `postcard` | Legibilidad, preservación de campos desconocidos, tamaño | 1 (Fase 1) | Candidato |
| Identificadores | `uuid` (v7) vs `ulid` | Orden temporal, tamaño, estabilidad | 1 (Fase 1) | Candidato |
| Hash de medios | `blake3` | Relink por contenido, velocidad | 2 | Candidato |
| Errores | `thiserror`; `anyhow` solo en `app-shell` | Errores tipados en librerías | 1 (Fase 1) | Candidato |
| Logging y spans | `tracing` + `tracing-subscriber` + `tracing-appender` | Spans por etapa de frame, sin coste en callback | 1 (Fase 1) | Candidato |
| MIDI | `midir` | Puertos virtuales, hot-plug, Windows | — | Adoptado v0.3 |
| OSC | `std::net::UdpSocket` propio | Parser OSC 1.0 mínimo; sin dependencia extra | — | Adoptado v0.3 |
| DMX/red | `std::net::UdpSocket` propio | Art-Net/sACN son UDP simple; evitar dependencia | — | Adoptado v0.3 |
| Análisis espectral | `rustfft` | FFT 1024, 8 bandas, coste acotado por frame | — | Adoptado v0.3 |
| Tareas asíncronas | `std::thread` + canales vs `tokio` | El producto no es un servidor; evitar runtime global | 2/3 | Candidato |
| CLI y configuración | `clap` + `toml` | Solo en `app-shell`/herramientas | — | Candidato |
| Sandbox de plugins | `wasmtime` u otro | Aislamiento y coste de integración | Fase 6 | Aplazado |
| NDI | sin candidato aceptable | Licencia y SDK; sin ruta libre clara | Fase 5 | Aplazado |
| Ableton Link | sin candidato mantenido | Protocolo, licencia y soporte | Fase 4 | Aplazado |

**FFmpeg (decisión sensible).** Se adopta como **proceso externo**, nunca enlazado: `video-io` y
`recording` lo ejecutan por tubería y el usuario puede sustituirlo (variable `OSVJ_FFMPEG`).
El build estático recomendado es `9.1-essentials_build` de gyan.dev, que es **GPL v3** porque
añade `libx264` para grabar H.264. Para no mezclar binarios de terceros con el paquete de OSVJ,
las releases no lo incluyen: `packaging/AVISO-ffmpeg.txt` documenta origen, SHA-256, licencia y
URL del código fuente exacto, y OSVJ solo ejecuta un `ffmpeg` cuyo SHA-256 coincida (o uno propio
autorizado con `OSVJ_ALLOW_CUSTOM_FFMPEG=1`). Para un build propio sin GPL puede usarse un
ffmpeg LGPL y grabar con otro codec o dejar solo decodificación. H.264/HEVC de entrada se
decodifican con ese mismo ejecutable.

---

## 3. Checklist de licencia (por dependencia)

Antes de aprobar una dependencia hay que responder:

- [ ] Identificador SPDX exacto y licencia de los crates transitivos (`cargo deny check licenses`).
- [ ] ¿Enlaza estáticamente? ¿Permite sustituir la biblioteca en el binario distribuido?
- [ ] ¿Tiene cláusulas de patentes o de marca que afecten a la distribución?
- [ ] ¿Requiere incluir `NOTICE`/texto de licencia en el instalador?
- [ ] ¿El build es reproducible y sin descargas en tiempo de compilación?
- [ ] Última release, issues abiertos críticos y actividad en los últimos 12 meses.
- [ ] MSRV compatible con `rust-version` del workspace.
- [ ] Superficie de `unsafe` y si se puede aislar.
- [ ] Soporte Windows x64 (y no romper un futuro macOS/Linux).
- [ ] Impacto en tamaño del binario y en tiempo de compilación.

Resultado por dependencia: `Aprobada` / `Aprobada con condiciones` / `Rechazada`, con el motivo en
el registro §4.

---

## 4. Registro de decisiones

| ID | Fecha | Decisión | Evidencia | Estado |
| --- | --- | --- | --- | --- |
| DEP-01 | 2026-12-07 | Workspace sin dependencias externas; cada crate compila con `std` | `Cargo.toml`, CI | Sustituida por DEP-10+ |
| DEP-02 | 2026-12-07 | Sin motores de UI, GPU ni audio hasta cerrar PoC-1/3 | `docs/POC-PLAN.md` | Sustituida por DEP-10+ |
| DEP-03 | 2026-12-07 | `deny.toml` con lista de licencias permisivas y copyleft débil (MPL-2.0) | `deny.toml` | Aprobada |
| DEP-04 | 2026-12-07 | UI con `eframe`/`egui` 0.38 (backend wgpu); render de composición en CPU con `rayon` y texturas egui | v0.2 en uso, selftest | Aprobada |
| DEP-05 | 2026-12-07 | Imágenes con `image` 0.25; ventanas de fichero con `rfd`; JSON con `serde_json` | v0.2 en uso | Aprobada |
| DEP-06 | 2026-12-07 | Audio con `rodio` 0.21 (WASAPI compartido), sin callback propio | v0.2 en uso | Aprobada |
| DEP-07 | 2026-12-07 | Vídeo mediante el ejecutable `ffmpeg` externo por tubería, no enlazado | v0.2 en uso | Aprobada |
| DEP-08 | — | Runtime asíncrono o hilos propios | PoC-2/3 | Pendiente |
| DEP-09 | 2026-12-27 | Licencia del producto: MIT | `LICENSE`, `Cargo.toml`, `SPEC` AC-13 | Aprobada |
| DEP-10 | 2026-12-07 | MIDI con `midir` 0.10; OSC y Art-Net/DMX con `std::net::UdpSocket` propio | v0.3 en uso, pruebas de crates y sonda UDP | Aprobada |
| DEP-11 | 2026-12-07 | Análisis espectral con `rustfft` 6 (FFT 1024, salto 512, 8 bandas) | v0.3, selftest-espectro.png | Aprobada |
| DEP-12 | 2026-12-07 | Grabación MP4 mediante `ffmpeg` externo (build GPL v3 incluido como ejecutable separado) | `dist/ffmpeg/`, selftest-grabacion.mp4, `ffprobe` | Aprobada con condiciones (avisos y fuente incluidos) |
| DEP-13 | 2026-12-08 | Codificador DXV3 propio (`crates/dxv`) con muxer QuickTime mínimo; la decodificación usa el `ffmpeg` incluido | `cargo test -p osvj-dxv`, conversión de `dxv_fuente.mp4` y extracción PNG | Aprobada |
| DEP-14 | 2026-12-08 | Composición en CPU con `rayon` y presentación en GPU (wgpu/egui); DXV3 como formato de bajo consumo recomendado | `render-graph`, pruebas y guía | Aprobada con condiciones (sin decode DXV/ProRes en GPU en esta versión) |
| DEP-15 | 2026-12-09 | Composición forzada en GPU con `wgpu`: ping-pong `Rgba8Unorm`, shader que replica `render-graph` y textura nativa de egui; CPU como respaldo y para grabación/mapeo | `crates/app-shell/src/gpu.rs`, pruebas GPU vs CPU y `--selftest` | Aprobada con condiciones (decode sigue en software) |
| DEP-16 | 2026-12-09 | Reproductor DXV3 nativo en `crates/dxv`: demuxer `.mov` y decodificador DXT1/DXT5 propios; texturas BC1/BC3 en GPU y conversión automática al importar | `cargo test -p osvj-dxv -p osvj-video-io -p osvj-app-shell`, `compressed_dxv_layers_match_cpu`, stream DXV de prueba | Aprobada; sustituye la decodificación DXV por `ffmpeg` de DEP-13 |

---

## 5. Cómo se registra una decisión nueva

1. Abrir una fila `DEP-xx` con estado `Propuesta` y el motivo.
2. Ejecutar el PoC o la medición asociada y adjuntar el artefacto.
3. Rellenar el checklist §3.
4. Cambiar a `Aprobada` o `Rechazada`, con la evidencia enlazada.
5. Si la decisión afecta a la arquitectura (capas, hilos, formato), actualizar
   `docs/ARCHITECTURE.md` en el mismo cambio.

Una decisión sin evidencia se queda en `Pendiente`, aunque el código ya la use: eso es una
deuda que el CI no puede detectar y que se revisa en cada hito de fase.
