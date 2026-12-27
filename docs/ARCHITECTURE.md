# Arquitectura y reglas de dependencia

Documento normativo de la Fase 0. Complementa `docs/SPEC.md` §6 y se aplica automáticamente
mediante `scripts/check-architecture.ps1` (criterio `AC-11`).

---

## 1. Capas

```text
L4  app-shell             composition root: ventana, ciclo de vida, preferencias
L3  control-midi control-osc dmx recording plugin-api output-mapping
L2  media-library effects audio-engine video-io render-graph transport
L1  project-format
L0  project-model diagnostics
```

La capa **no** es solo cosmética: define qué puede depender de qué y evita que la UI o un
dispositivo se cuele en el núcleo del dominio.

| Crate | Puede depender de | Nunca depende de |
| --- | --- | --- |
| `diagnostics` | — | todo lo demás |
| `project-model` | — | todo lo demás |
| `transport` | `project-model`, `diagnostics` | UI, render, decode |
| `project-format` | `project-model`, `diagnostics` | motores, UI, dispositivos |
| `video-io` | `diagnostics`, `dxv` | modelo, UI, render |
| `dxv` | — (solo `log`) | modelo, UI, render |
| `audio-engine` | — (solo `rodio`) | UI, render, modelo |
| `render-graph` | `diagnostics` | modelo, UI, efectos |
| `effects` | `render-graph`, `project-model`, `diagnostics` | UI |
| `media-library` | `render-graph`, `project-model`, `video-io`, `diagnostics` | UI |
| `output-mapping` | `render-graph`, `project-model`, `diagnostics` | UI |
| `control-midi` | `project-model`, `diagnostics` | motores, render |
| `control-osc` | `project-model`, `diagnostics` | motores, render |
| `dmx` | `project-model`, `diagnostics` | motores, render |
| `recording` | `render-graph`, `video-io` | UI, modelo, audio |
| `plugin-api` | `project-model`, `diagnostics` | motores concretos |
| `app-shell` | todos | — (nadie depende de él) |

### Reglas adicionales

1. **Cero ciclos.** El grafo es un DAG; el script falla si aparece un ciclo.
2. **El dominio es puro.** `project-model` no tiene dependencias del workspace ni del sistema.
   Si necesita un tipo de otro crate, el tipo pertenece al dominio.
3. **Los motores no conocen el documento.** `render-graph`, `video-io` y `audio-engine` reciben
   parámetros resueltos, no `Clip` ni `Composition`. La traducción vive en `app-shell`.
4. **Los efectos no son parte del grafo.** `render-graph` expone nodos y recursos; `effects` los
   consume. Añadir un efecto no toca el grafo.
5. **`app-shell` es el único mutador del documento** en tiempo de ejecución, y lo hace por
   comandos.
6. **Ningún crate por debajo de L3 abre ventanas ni habla con el usuario.** Los errores son
   valores tipados; el texto para el usuario se produce en L4.

---

## 2. Grafo de ejecución

```text
  [UI egui / winit] --acciones--> [app-shell] --guardar/cargar--> [project-format]
        ^                          |  \---> [transport] --BPM/cuantización
        |  frames -> textura egui  |  \---> [media-library] --frames--> [video-io]
        +--------------------------+  \---> [render-graph] (Frame RGBA en CPU)
                                   |  \---> [dxv] (DXV3: demux .mov, DXT1/DXT5)
                                   |  \---> [effects] (sobre cada capa)
                                   +------> [output-mapping] --> [ventanas de salida]
```

En la v0.5 el compositor es **GPU con `wgpu`**: cada capa se sube a una textura y un shader
mezcla hasta cuatro capas con transformación, opacidad y los 13 modos, alternando dos texturas
ping-pong para no leer y escribir la misma. El resultado se registra en egui como textura nativa
y lo presentan la previsualización y las ventanas de salida sin volver a la CPU. La composición
en CPU con `rayon` (`render-graph`) se conserva como respaldo si no hay GPU y para los caminos
que necesitan el píxel en memoria (grabación y mapeo de salidas). `output-mapping` recorta y
compone los cortes de cada salida. El hilo de UI no espera a ffmpeg: `video-io` entrega frames
por canal y `media_cache` los consume sin bloquear. El audio se reproduce en hilos propios de
`rodio` y se sincroniza con el transporte sin bloquear la UI. MIDI (`midir`), OSC y Art-Net usan
hilos o sockets propios y publican eventos; `app-shell` los consume en el frame siguiente. La
grabación escribe a la tubería de un `ffmpeg` externo y nunca bloquea el render más de lo que
tarda el sistema de ficheros.

Los vídeos DXV3 (`.mov`) se reproducen con un **demuxer QuickTime y decodificador DXT propios**
en `dxv`, sin `ffmpeg` ni conversión a RGBA: cada paquete se entrega como textura BC1/BC3 y se
sube a la GPU tal cual. Si el adaptador no expone `TEXTURE_COMPRESSION_BC` o hace falta el píxel
en CPU (grabación, mapeo de salidas), se descomprime a RGBA bajo demanda. Los vídeos importados
que no son DXV3 se convierten automáticamente en segundo plano a un `.mov` DXV3 cacheado y la
biblioteca y los clips se reapuntan al archivo convertido.

---

## 3. Hilos y procesos

| Contexto | Propietario de | Permitido | Prohibido |
| --- | --- | --- | --- |
| UI (principal) | ventana, widgets, snapshot de estado | comandos, lectura de snapshot | bloqueos, decode, GPU pesada |
| Render | dispositivo, swapchain, texturas | grafo, present, métricas GPU | esperar a disco o a decode |
| Audio callback | buffer de salida, reloj de audio | lectura de ring, mezcla DSP | alloc, locks, log, syscalls, I/O |
| Worker de decode (proceso) | decoder, buffers de frame | mmap/lectura, decode, conversión | tocar GPU del host, bloquear el render |
| Worker de biblioteca | escaneo, thumbnails, caché | disco, decode de miniaturas | bloquear la UI |
| Worker de búsqueda | recorrido de unidades | disco, canal de resultados | bloquear la UI; se cancela al cambiar la consulta |
| Monitor de recursos | contadores de CPU/RAM | dos consultas Win32 de solo lectura | retener cerrojos o asignar en el callback de audio |
| Control (MIDI/OSC/DMX) | puertos y red | encolar mensajes con timestamp | aplicar cambios directamente al modelo |
| Persistencia | ficheros de proyecto | guardado atómico, autosave | retener el documento durante el render |

Presupuestos de sincronización:

- El hilo de render nunca adquiere un cerrojo que pueda retener el hilo de UI más de 1 ms.
- El callback de audio nunca espera a un worker; si no hay datos, produce silencio y cuenta el
  evento.
- Un worker de decode notifica por canal; el render consulta el último frame disponible sin
  bloquear.

---

## 4. Aislamiento

- **Decoders:** proceso aparte cuando el codec sea de terceros o no confiable. Cuota de memoria
  por clip, kill tras timeout, reapertura con reintento acotado.
- **Reproducción (v0.6):** cada capa mantiene un canal acotado. El consumidor se queda solo con
  el último fotograma y recicla el anterior; los fotogramas viejos no se copian ni se
  descomprimen. Parar un clip mata el proceso y suelta el hilo sin esperar en la interfaz.
- **Conversión DXV3 (v0.6):** un solo trabajo a la vez, en un hilo propio, con 1,5 GB libres
  mínimos y borrado del archivo parcial al fallar. No arranca con el reloj en marcha ni grabando.
- **Plugins (Fase 6):** proceso aparte con protocolo propio; un crash se traduce en "plugin
  detenido" y el resto de la composición sigue.
- **GPU:** la pérdida de dispositivo (`device lost`) se detecta, se pausa el render, se recrean
  recursos y se reanuda; el audio no se interrumpe si es independiente.

---

## 5. Contrato comandos/eventos (borrador Fase 1)

```text
Command  { id, issued_at (monotónico), target, op }
Event    { id, applied_at, result: Ok | Rejected(motivo), effects[] }
```

- Un comando es idempotente respecto a `id`: reenviarlo no duplica efectos.
- `app-shell` mantiene el orden total y descarta comandos con marca de tiempo anterior al último
  estado aplicado cuando el destino es el transporte.
- Un comando rechazado devuelve un motivo tipado, no un texto libre.
- Los eventos son la única fuente para refrescar la UI; no se sondea el modelo.

---

## 6. Persistencia y arranque

- El esquema del proyecto se congela tras la Fase 1; a partir de ahí solo se amplía con
  migraciones.
- Guardado atómico y autosave descritos en `docs/SPEC.md` §5.3.
- El arranque inicializa subsistemas con timeout y reporta un estado agregado; un subsistema
  caído no impide abrir el proyecto en modo degradado.

---

## 7. Interfaz v0.7: espacios, navegador, preview y arrastre

- **Despacho por espacio:** `ui::draw` limpia `cell_rects` y despacha según
  `ui_prefs.workspace` a `layout_classic`, `layout_mixer`, `layout_tabs` o
  `free::draw` (Libre). Los cuatro comparten `browser_panel`, rejilla, capas y
  monitores; Libre los coloca en ventanas movibles/redimensionables.
- **Persistencia de la interfaz:** `workspace.rs` modela `Workspace`, `Block` y
  el estado por disposición (panel abierto/plegado y tamaños) y el mosaico
  Libre; se guarda en `settings.json` junto al resto de preferencias.
- **Navegador:** `fs_browser.rs` escanea carpetas y genera miniaturas en
  segundo plano (también de vídeo); `ui::draw` llama a `FsBrowser::tick` cada
  fotograma aunque el panel esté plegado. Cambiar de carpeta descarta las
  miniaturas anteriores.
- **Preview en vivo:** `PreviewRuntime` (en `media_cache`) es un stream
  independiente de las capas para la última selección del usuario. Se detiene
  en la pestaña Salida, al cerrar el bloque Monitores o sin selección. La
  pestaña **Salida**, las ventanas de salida abiertas o la grabación fuerzan el lienzo
  mapeado a CPU; el resto presenta la composición en GPU.
- **Arrastrar y soltar:** los orígenes emiten un `DndPayload` (medio del
  navegador/biblioteca/generadores o celda origen). La rejilla registra los
  rectángulos de celda del fotograma anterior en `cell_rects` para resolver
  caídas externas sobre una celda concreta; soltar entre celdas intercambia
  los clips y soltar un medio no dispara la celda.

---

## 8. Verificación automática

```powershell
cargo run -p osvj-app-shell                  # abre la interfaz
cargo run -p osvj-app-shell -- --selftest    # autodiagnóstico + PNG en dist/
cargo check  --workspace
cargo test   --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt    --all -- --check
.\scripts\check-architecture.ps1
```

`check-architecture.ps1` lee `cargo metadata --no-deps`, construye el grafo de dependencias
internas y falla si: aparece un crate no declarado en la tabla §1, hay una arista no permitida o
existe un ciclo.
