# Especificación de Fase 0 — OpenSource VJ

**Estado:** implementada 0.4 · **Fecha:** 2026-12-08 · **Puerta:** aprobación de Fase 0
**Ámbito de este documento:** MVP Windows x64 (§2). Es el contrato que cierra la Fase 0 de
`roadmap-resolume-arena-rust.md`; los documentos anexos (§1) lo desarrollan por área.

> Regla de mantenimiento: un cambio en este documento que afecte a un criterio de aceptación
> (`AC-xx`) obliga a actualizar `docs/PERF-BUDGET.md` o `docs/FUNCTION-MATRIX.md` en el mismo
> cambio, y a registrar el motivo en el historial de §11.

---

## 0. Estado de implementación v0.5

La versión 0.5 es un producto ejecutable que prioriza compatibilidad, puesta en marcha y
consumo de CPU contenido:

- **Compositor en GPU (wgpu) forzado** a resolución de trabajo ajustable (640×360 a 1600×900;
  960×540 por defecto): dos texturas ping-pong y un shader que replica `render-graph` (alfa
  recto, mezcla canal a canal, 13 modos, opacidad y transformación). La composición se presenta
  como textura nativa de egui, sin volver a la CPU. La ruta de CPU con `rayon` queda como
  respaldo y para los casos que necesitan el píxel en memoria: grabación, mapeo de salidas y
  autodiagnóstico. El `--selftest` compara GPU y CPU (diferencia máxima observada 1/255).
- **DXV3 integrado:** codificador propio, muxer QuickTime mínimo y **reproductor nativo**
  (demuxer `.mov` + decodificador DXT1/DXT5) que sube las texturas comprimidas BC1/BC3 a la GPU
  sin pasar por RGBA; si faltan, descomprime bajo demanda. La importación convierte
  automáticamente los vídeos no DXV3 en segundo plano y reapunta la biblioteca y los clips al
  `.mov` cacheado. Es el formato de bajo consumo recomendado para directo.
- **4 capas × 8 columnas** fijas, crossfader A/B por capa y maestro, **13 modos de mezcla**,
  transformación, opacidad, máscaras de capa, transiciones con curva y dos ranuras de efectos
  por capa. **LFO sincronizado al BPM** y **piloto automático** de columnas.
- **Salidas múltiples con cortes (slices):** origen UV, destino en píxeles, opacidad,
  suavizado de borde, corrección de perspectiva y forma (rectángulo, elipse o esquinas
  redondeadas para pantallas LED) por corte, y un efecto global por salida; selector de
  monitor por salida y ventana propia (`F` pantalla completa). Apagón de salida con `B`.
- **Interfaz:** navegador con lista de medios y búsqueda en todo el equipo (segundo plano);
  franja horizontal de capas sobre la rejilla, con los controles básicos y una ventana de
  «Detalles» para lo avanzado; composición, preview y en vivo visibles a la vez; barra
  inferior con CPU, RAM, FPS y GPU.
- **Preview / En vivo:** pestaña con el clip seleccionado y la composición lado a lado, con
  selector de monitor y ventana independiente. El thumbnail lanza el clip; el nombre solo
  selecciona. Al abrir no se reproduce nada por defecto.
- **Medios:** imágenes PNG/JPEG/WebP/BMP, GIF animado, secuencias de imágenes y vídeo vía
  `ffmpeg` en streaming. Nueve generadores procedurales funcionan sin ficheros.
- **Audio:** MP3, WAV, FLAC, OGG y M4A reproducidos con `rodio`; sigue al transporte y al
  volumen/crossfader de su capa. Análisis FFT de 8 bandas para visuales reactivos.
- **Control en directo:** MIDI con **learn persistente**, OSC por UDP y salida Art-Net/DMX;
  mapa documentado en `docs/CONTROL.md`.
- **Grabación:** MP4 H.264 a través de `ffmpeg` (incluido junto al ejecutable).
- **Persistencia:** JSON `.osvj` con guardado atómico y autosave; preferencias de resolución,
  FPS, control y asociaciones MIDI en `settings.json`; la demo se carga sin reproducirse.
- **Fuera de la v0.5:** NDI (SDK propietario) y plugins con código nativo (FFGL/VST). Ver
  `docs/QUICKSTART.md` para el alcance y los atajos.

---

## 1. Documentos relacionados

| Documento | Contenido | Fase que lo cierra |
| --- | --- | --- |
| `docs/ARCHITECTURE.md` | Capas, reglas de dependencia entre crates, modelo de hilos y aislamiento de procesos | Fase 0 |
| `docs/FUNCTION-MATRIX.md` | Matriz de funciones: MVP, posterior, fuera de alcance | Fase 0 |
| `docs/USER-CASES.md` | Casos de usuario verificables (`UC-xx`) | Fase 0 |
| `docs/PERF-BUDGET.md` | Presupuesto de frame/audio, hardware de referencia y método de medida | Fase 0 |
| `docs/POC-PLAN.md` | Cuatro prototipos medibles y sus criterios de aprobación | Fase 0 |
| `docs/CRATE-DECISIONS.md` | Candidatos de dependencias, criterios, licencias y registro de decisiones | Fase 0 → Fase 1 |

---

## 2. Objetivo y no objetivos

**Objetivo.** Un mezclador audiovisual VJ de autoría propia, con comportamiento equivalente al de
las funciones seleccionadas de la referencia, capaz de: abrir un proyecto versionado, disparar
clips de imagen/vídeo/audio sobre varias capas, mezclarlos en GPU a un FPS objetivo y enviar el
resultado a preview y a una salida fullscreen, con control por teclado y MIDI.

**No objetivos del MVP** (detalle por función en `docs/FUNCTION-MATRIX.md`):

- Compatibilidad binaria, de formato o de protocolo con Arena: ni `.avc`, ni presets, ni grafos
  Wire, ni su API local o MCP.
- Ejecutar plugins FFGL, VST/AFX o de terceros, y cualquier ingeniería inversa de sus ABI.
- NDI, plugins nativos y editor de nodos (fases 5 y 6).
- Reutilizar activos, textos, iconos, presets o nombres de la instalación inspeccionada.

**Criterio de éxito del MVP:** un set de 4 capas con vídeo y audio en bucle, disparado por
teclado y MIDI, sostenido 30 minutos sin xrun audible ni frame drops por encima del presupuesto,
guardado y reabierto sin pérdida de datos.

---

## 3. Decisiones de plataforma

| ID | Decisión | Valor propuesto | Estado | Verificación |
| --- | --- | --- | --- | --- |
| D-01 | SO primario | Windows 10 22H2 / Windows 11 x64 | Propuesto | CI `windows-latest`, pruebas manuales en 10 y 11 |
| D-02 | API gráfica | v0.5: composición en GPU con `wgpu` (ping-pong `Rgba8Unorm` + shader); CPU como respaldo y para grabación/mapeo; ventana con `eframe` | v0.5 implementada | `--selftest` (GPU vs CPU), pruebas de render y uso real en Windows |
| D-03 | Resoluciones y FPS | Preview 1280×720; salida 1920×1080@60; 3840×2160@30 como objetivo extendido; FPS 24/30/50/60 | Propuesto | `PERF-BUDGET.md` §2 |
| D-04 | GPU mínima | DX12 feature level 12_1 o Vulkan 1.2, 4 GB VRAM | Propuesto | PoC-1 en hardware mínimo |
| D-05 | Audio | v0.2: reproducción con `rodio` (WASAPI compartido) por capa, volumen y velocidad; sin callback propio | v0.2 implementada | `audio-engine`, prueba manual con MP3/WAV/FLAC |
| D-06 | Persistencia | JSON versionado con `schema_version` y guardado atómico | v0.2 implementada | §6 y `UC-03` |
| D-07 | Distribución | Binario MSI/Inno en Fase 7; la interfaz v0.11 comprueba GitHub Releases y avisa con enlace de descarga manual | Implementado en `desktop/` (aviso, sin autoinstalación) | `desktop/src/App.svelte` |
| D-08 | Licencia del producto | **MIT** | Decidida y publicada | AC-13 |
| D-09 | Platforma secundaria | macOS (Metal) y Linux (Vulkan) solo tras estabilizar Windows | Aplazado | Fase 7+ |

**Consecuencia de D-01/D-02:** todo lo específico de Win32 (WASAPI, Media Foundation para decode
por sistema, DPI, atajos globales) se aísla detrás de un trait en su crate para no cerrar D-09.

---

## 4. Compatibilidad, licencias y propiedad intelectual

### 4.1 Reglas duras

1. Nada de código, assets, textos, presets ni estructura de archivos copiados de la instalación
   inspeccionada. El inventario del roadmap es evidencia de funciones, no fuente de material.
2. Nada de ingeniería inversa de protocolos o formatos propietarios. Solo especificaciones
   públicas, documentación del fabricante y observación de comportamiento autorizada.
3. El producto es independiente: nombre propio, iconos propios, documentación propia. Las marcas
   de terceros se citan solo de forma nominativa y sin sugerir afiliación.
4. No se afirma "compatible con Resolume" en la UI ni en el material comercial.

### 4.2 Codecs del MVP

Un formato entra al MVP solo si cumple las tres condiciones: ruta de licencia revisada, decoder
candidato identificado y fixture de prueba propio.

| Tipo | Formato | Ruta de implementación | Licencia a revisar | Estado |
| --- | --- | --- | --- | --- |
| Imagen | PNG, JPEG | Decoder Rust puro o FFmpeg | MIT/Apache-2.0 o LGPL | Propuesto |
| Secuencia | PNG/JPEG numerados | `video-io` propio | — | Propuesto |
| Vídeo | VP9 en WebM (incl. alpha) | FFmpeg LGPL sin GPL ni `--enable-nonfree`; o libvpx | BSD (libvpx) | PoC-2 |
| Vídeo | AV1 en MKV/WebM | FFmpeg + dav1d | BSD-2 | PoC-2 |
| Vídeo | H.264/HEVC | **Solo** decoder del sistema (Media Foundation / hardware), no binario propio | Patentes MPEG-LA/HEVC | Sujeto a revisión legal |
| Audio | WAV PCM, FLAC, MP3, OGG, M4A | `rodio` + `symphonia` | MIT/Apache | v0.2 implementado |
| Fuera | ProRes, DNxHD, HAP, NotchLC | — | Patentes / sin decoder libre viable | Fuera MVP |

**Regla FFmpeg.** Si se distribuye FFmpeg, se compila en modo LGPL (sin `--enable-gpl`, sin
`--enable-nonfree`), enlazado dinámicamente o aislado en proceso, con avisos de licencia y
posibilidad de sustituir la biblioteca. La decisión final y su justificación quedan en
`docs/CRATE-DECISIONS.md`; confirmar con revisión legal antes de publicar un instalador.

### 4.3 Plugins

En el MVP no hay carga de binarios de terceros. La Fase 6 define una ABI propia versionada con
aislamiento por proceso. Cualquier adaptador (FFGL, VST) es un proyecto separado y requiere
licencia y contrato públicos; no se promete en la hoja de ruta comercial hasta entonces.

---

## 5. Modelo de dominio v1

### 5.1 Jerarquía

```text
Composition
├── metadata        (nombre, autor, schema_version, app_version, saved_at)
├── transport       (BPM, compás, loop, offset, quantize)
├── MediaRef[]      (id, ruta relativa/absoluta, hash, tamaño, mtime, fps, duración)
├── Deck[]          (id, nombre, Layer[])
│   └── Layer       (id, nombre, opacidad, blend, transform, efectos[], Clip[])
│       └── Clip    (id, nombre, media_ref, in/out, loop, velocidad, cue points,
│                    triggers, parámetros de efecto)
├── Output[]        (id, pantalla, geometría, slices[], máscaras, soft edge)
├── Buses[]         (master, crossfader A/B, asignación por capa)
└── ControlMap[]    (bindings MIDI/OSC/teclado)
```

### 5.2 Invariantes

- Los identificadores son estables (UUID v7 o ULID), únicos en el documento y nunca reutilizados
  tras borrar.
- Todo clip pertenece exactamente a una capa; toda capa a un deck; todo deck a una composición.
- Los parámetros están tipados con rango, unidad, valor por defecto y política de modulación.
- El documento **no** contiene estado de ejecución: posición de reproducción, texturas, handles
  de dispositivo, contadores de frame o cachés. Esos datos son efímeros y no se serializan.
- Las rutas de medios se guardan como relativas al proyecto cuando sea posible, con la absoluta
  como respaldo y el hash para relink.

### 5.3 Esquema, migraciones y guardado

- `schema_version` es un entero monótono; cada versión tiene una migración pura
  `vN -> vN+1` probada con fixtures congelados de la versión anterior.
- Al cargar: validar → migrar → validar de nuevo. Un fallo produce un error accionable (ruta,
  campo, versión) y nunca un pánico ni una escritura parcial.
- Campos desconocidos se preservan al reescribir, para no destruir datos de versiones futuras.
- Guardado atómico: escribir en un temporal del mismo volumen, `flush`+`fsync`, renombrar sobre
  el destino. El último guardado válido nunca se sobrescribe con un fichero incompleto.
- Autosave a un fichero separado, con recuperación ofrecida al arrancar tras un cierre anómalo.
- Deshacer/rehacer es en memoria, por comando reversible, con límite configurable; no se
  serializa.

### 5.4 Unidades y convenciones

- Tiempo interno en muestras a la frecuencia del motor de audio cuando la operación lo requiera;
  beats como racionales sobre el compás actual.
- Ángulos en grados en el modelo, radianes solo en la capa de shader.
- Color en sRGB en el modelo; el espacio de trabajo lineal es responsabilidad del render.
- Coordenadas de pantalla normalizadas [0,1] en el modelo; píxeles solo en la UI y la salida.

---

## 6. Contratos de ejecución en tiempo real

Modelo completo de hilos y prohibiciones en `docs/ARCHITECTURE.md` §3. Resumen normativo:

**Reloj.** Existe un único origen monotónico por ejecución. El transporte es dueño de la posición
musical; la UI no la calcula ni la corrige. Todo comando que afecte a tiempo lleva marca de
tiempo y se aplica en orden total.

**Audio.** El callback del dispositivo está acotado: sin reservas de memoria, sin cerrojos, sin
syscalls, sin logging, sin acceso a disco. Se comunica por ring buffers SPSC. Los comandos se
aplican en el límite de bloque. Los xrun se cuentan y se exponen como métrica.

**Render.** El hilo de render tiene un deadline por frame y presenta con vsync. No espera a un
decoder: usa el último frame disponible o descarta, según política declarada por clip. Un
recurso GPU no se destruye mientras haya un frame en vuelo que lo use.

**Decode.** Cada decoder corre en un worker o proceso aislado, con cola acotada, cuota de memoria
y cancelación cooperativa. Un medio inválido degrada ese clip, no la aplicación.

**UI.** La UI solo envía comandos inmutables y lee snapshots. Ningún estado crítico de
reproducción depende de que la UI responda.

**Arranque y apagado.** El arranque informa de cada subsistema con timeout; el apagado cierra
primero la UI, luego el transporte, después audio y render, y por último la persistencia.
Presupuesto: 2 s de arranque en frío y 500 ms de apagado con proyecto abierto.

---

## 7. Rendimiento

Presupuesto completo, hardware de referencia y método de medida en `docs/PERF-BUDGET.md`.
Números que el MVP debe cumplir en el equipo objetivo:

| Métrica | Objetivo |
| --- | --- |
| Frame a 1080p60 | p99 ≤ 16.6 ms, 0 frames perdidos en 10 min en régimen estable |
| Callback de audio 512 frames | p99 ≤ 40 % del presupuesto del bloque, 0 xrun en 1 h |
| Latencia disparo → cambio visible | p95 ≤ 50 ms |
| Error de cuantización | ≤ 1 frame de vídeo |
| Primer frame tras abrir clip | ≤ 300 ms p95 (SSD, 1080p) |
| Carga de proyecto de 100 clips | ≤ 1 s sin cargar medios |
| Memoria | RSS en reposo ≤ 1.5 GB; VRAM con 4 capas 1080p ≤ 2 GB |

---

## 8. Criterios de aceptación de la Fase 0

La puerta de Fase 0 se cierra cuando **todos** los criterios están en estado *Cumplido* con
evidencia enlazada. Estado actual: workspace creado, documentación en borrador.

| ID | Criterio | Evidencia | Estado |
| --- | --- | --- | --- |
| AC-01 | Matriz de funciones revisada, con cada función clasificada MVP / posterior / fuera | `docs/FUNCTION-MATRIX.md` | Pendiente |
| AC-02 | Casos de usuario con criterio verificable y prioridad | `docs/USER-CASES.md` | Pendiente |
| AC-03 | Presupuesto de frame y audio aprobado, con método de medida reproducible | `docs/PERF-BUDGET.md` | Pendiente |
| AC-04 | Hardware de referencia definido (mínimo y objetivo) y etiquetado en cada medición | `docs/PERF-BUDGET.md` §1 | Pendiente |
| AC-05 | Inventario de dependencias candidatas con licencia y checklist legal | `docs/CRATE-DECISIONS.md` | Pendiente |
| AC-06 | Codecs del MVP fijados con base legal explícita | `docs/SPEC.md` §4.2 | Pendiente |
| AC-07 | Política de plugins declarada (sin FFGL/VST/Wire en el MVP) | `docs/SPEC.md` §4.3 | Pendiente |
| AC-08 | Esquema de proyecto v1 escrito con ejemplo, migraciones y guardado atómico | `docs/SPEC.md` §5 | Pendiente |
| AC-09 | Contratos de tiempo real documentados y revisados por quien implementa audio y render | `docs/SPEC.md` §6, `docs/ARCHITECTURE.md` §3 | Pendiente |
| AC-10 | Cuatro PoC ejecutados con resultados medidos y veredicto pasa/no pasa | `docs/POC-PLAN.md` + `artifacts/` | Pendiente |
| AC-11 | Grafo de dependencias entre crates sin ciclos y conforme a la política | `scripts/check-architecture.ps1` | Cumplido (16 crates sin aristas) |
| AC-12 | Workspace compila y CI en verde: fmt, clippy, test, check | `.github/workflows/ci.yml` | Pendiente de primer push |
| AC-13 | Licencia del producto decidida y coherente con las dependencias elegidas | `LICENSE` MIT y `docs/CRATE-DECISIONS.md` DEP-09 | Cumplido |
| AC-14 | Cada riesgo abierto tiene mitigación y decisión asignada | `docs/SPEC.md` §9 | Pendiente |
| AC-15 | Los cuatro PoC tienen presupuesto de tiempo y responsable | `docs/POC-PLAN.md` | Pendiente |

**No hace falta** tener código del producto para cerrar la Fase 0; sí hace falta que la
especificación sea implementable y que las incógnitas caras (GPU, decode, audio, reloj) tengan
medición.

---

## 9. Riesgos abiertos y decisiones pendientes

| ID | Riesgo o decisión | Impacto | Mitigación / siguiente paso | Fase |
| --- | --- | --- | --- | --- |
| R-01 | Deriva del reloj musical en sesiones largas | Triggers desalineados | PoC-4 con medición a 1 h; aritmética entera y resync | 0 |
| R-02 | Latencia de decode y upload insuficiente para 60 fps | Frame drops | PoC-2; pool de texturas y decoders por clip; aceptar 30 fps en 4K | 0 |
| R-03 | Licencia de FFmpeg/H.264 incompatible con distribución | Bloqueo de release | Build LGPL, decode H.264 solo por sistema, revisión legal | 0/7 |
| R-04 | El callback de audio incumple el presupuesto en equipos lentos | Clics y xrun | PoC-3 en hardware mínimo; buffers adaptativos informados al usuario | 0 |
| R-05 | `wgpu` inestable en algún driver/DX12 | Fallos de render | PoC-1 con matriz de 3 GPUs; fallback Vulkan; detección y aviso | 0 |
| R-06 | Explosión de alcance en efectos/mapping | Retraso del MVP | Matriz de funciones cerrada; máx. 6 efectos y 1 salida en MVP | 1 |
| R-07 | Formato de proyecto mal diseñado antes de conocer el dominio | Migraciones dolorosas | Congelar esquema tras Fase 1; versionar desde el primer commit | 1 |
| R-08 | Plugins de terceros con crashes o ABI incompatible | Inestabilidad y soporte | Fuera del MVP; sandbox por proceso en Fase 6 | 6 |
| R-09 | Expectativa de compatibilidad con `.avc`/presets/Wire | Confusión de usuarios | Comunicación explícita de no compatibilidad | 0 |
| R-10 | Licencia del producto sin decidir | No se puede publicar | Resuelto: licencia MIT aprobada (AC-13, `LICENSE`) | 0 |
| R-11 | Rutas Unicode y volúmenes de red | Medios no encontrados | UC-14 y UC-05; pruebas con rutas largas y caracteres no ASCII | 2 |

---

## 10. Glosario

- **Clip:** unidad reproducible de medio con parámetros propios (in/out, loop, velocidad).
- **Capa (layer):** pila de clips con opacidad, transformación y efectos; se compone sobre las
  anteriores.
- **Deck:** conjunto de capas y clips que se activa como una unidad de trabajo.
- **Columna:** grupo de clips disparables a la vez en un compás.
- **Cuantización:** alineación de un disparo al siguiente beat, bar o múltiplo elegido.
- **Slice:** región rectangular de una salida con su propio recorte y mapeo UV.
- **Soft edge:** degradado en los bordes de una salida para mezclar proyectores.
- **Warp:** corrección de geometría por malla para adaptar la imagen a una superficie.
- **XRUN:** bloque de audio no servido a tiempo por el dispositivo; se percibe como clic.
- **PTS:** marca de tiempo de presentación de un frame de vídeo.
- **VFR:** frecuencia de frames variable; obliga a usar PTS y no índices.

---

## 11. Historial

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-07 | Borrador inicial derivado de `roadmap-resolume-arena-rust.md`; estructura de crates y CI creadas |
| 0.2 | 2026-12-07 | Renombrado a OpenSource VJ (OSVJ); audio real, inspector de clip, preferencias persistidas, correcciones de salidas y cortes; esquema de proyecto v2 |
| 0.3 | 2026-12-07 | MIDI, OSC, Art-Net/DMX, grabación MP4 con ffmpeg incluido, espectro reactivo, máscaras de capa, warp por corte y plugins declarativos. NDI y plugins nativos siguen fuera |
| 0.4 | 2026-12-08 | 13 modos de mezcla, transiciones de clip con curva, LFO al BPM, piloto automático, apagón de salida, efectos de caleidoscopio/RGB/bordes/espejo y MIDI learn persistente. NDI y plugins nativos siguen fuera |
| 0.5 | 2026-12-09 | Composición forzada en GPU (`wgpu`) con shader que replica `render-graph`, presentación como textura nativa de egui y CPU como respaldo; DXV3 integrado; disparo por thumbnail; Preview / En vivo con monitor; cortes con forma; interfaz con franja de capas, búsqueda de medios en el equipo, monitores en paralelo y monitor de CPU/RAM/FPS/GPU. NDI y plugins nativos siguen fuera |
| 0.6 | 2026-12-10 | Rendimiento de vídeo: se descarta todo fotograma salvo el último, sin duplicar FPS ni ampliar en CPU, con buffers reciclados y parada no bloqueante; conversión DXV3 automática y visible (720p recomendado) pausada durante el directo; FPS de vídeo y descartes reales en la barra inferior; etiqueta DXV·GPU / ffmpeg·CPU por capa |
| 0.7 | 2026-12-13 | Cuatro espacios persistibles (Clásico/Mezclador/Pestañas/Libre), navegador con raíces, migas, filtro y miniaturas en segundo plano, preview en vivo del clip seleccionado, arrastrar y soltar a celdas concretas con intercambio entre celdas, paneles plegables con tamaños recordados |
