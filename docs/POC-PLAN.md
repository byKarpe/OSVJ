# Plan de prototipos medibles (Fase 0)

Criterio `AC-10` / `AC-15`. Cuatro prototipos independientes, cada uno con una pregunta concreta
y un osvj de aprobación tomado de `docs/PERF-BUDGET.md`. No son el producto: no comparten
código con `crates/`, viven en `poc/` (excluido del workspace) y pueden tirarse cuando decidan.

**Reglas comunes**

- Un PoC = una pregunta. Si necesita dos respuestas, se parte.
- Se mide en el hardware de referencia y se etiqueta el artefacto.
- Nada de material de terceros: medios sintéticos generados en el propio PoC.
- Al terminar se escribe `poc/poc-NN/RESULT.md` con la plantilla de `PERF-BUDGET.md` §8 y un
  veredicto `PASA` / `NO PASA`.
- Un `NO PASA` no cancela el proyecto: cambia la decisión de crate o el alcance del MVP.

| PoC | Pregunta | Decide | Timebox |
| --- | --- | --- | --- |
| PoC-1 | ¿La ventana y la GPU sostienen el frame con present estable? | D-02 (wgpu/DX12 vs Vulkan), D-04 | 3 días |
| PoC-2 | ¿El decode + upload llega a tiempo a 1080p60 con alpha y VFR? | Codecs del MVP, `video-io` | 4 días |
| PoC-3 | ¿El callback de audio cabe en el 40 % del bloque sin xrun? | D-05, `audio-engine` | 3 días |
| PoC-4 | ¿El reloj BPM dispara con ≤ 1 frame de error y sin deriva? | `transport`, cuantización | 2 días |

Total: ~12 días de ingeniería, en paralelo 1 y 4, luego 2 y 3.

---

## PoC-1 · Ventana + wgpu + swapchain

**Pregunta:** ¿un bucle de presentación con `wgpu` en DX12 mantiene 1080p60 con p99 dentro de
16.6 ms y sin frames perdidos en 10 minutos?

**Alcance mínimo**

- Ventana redimensionable, superficie 1080p, present con vsync.
- Un shader que dibuja 4 capas de textura con opacidad y un blend, sin decode real (texturas
  sintéticas animadas).
- Alternancia de backend DX12 / Vulkan por variable de entorno.
- Instrumentación: tiempo de CPU por frame, tiempo de GPU, present bloqueado, frames perdidos,
  resize en caliente, minimizar/restaurar.

**Métricas y osvj**

| Métrica | OSVJ |
| --- | --- |
| Frame p50 / p99 (CPU) | ≤ 8 ms / ≤ 12 ms |
| Frames perdidos en 10 min | 0 |
| `present` bloqueado p99 | ≤ 8 ms |
| Recuperación tras minimizar/restaurar | ≤ 1 s, sin fuga de recursos |
| Cambio de backend sin reinicio lógico | funciona en ambos |

**Riesgos a observar:** comportamiento distinto entre NVIDIA/AMD/Intel; `SurfaceError::Lost` al
redimensionar; validación de `wgpu` con capas de depuración; límites de `max_texture_dimension_2d`
en GPUs antiguas.

**Entregable:** binario + `RESULT.md` + decisión: backend principal, versión mínima de `wgpu`,
tamaño de cola de frames, y si hace falta triple buffering manual.

---

## PoC-2 · Decode + upload a textura

**Pregunta:** ¿se puede decodificar y subir a GPU un frame 1080p en el presupuesto de 2.5 ms para
4 capas, incluyendo alpha y VFR, sin bloquear el render?

**Alcance mínimo**

- Fixtures sintéticos: VP9 1080p60, VP9 con alpha, AV1 1080p30, secuencia PNG, H.264 1080p60
  decodificado por el sistema.
- Decoder en worker/thread aparte con cola de 2 frames; el render nunca espera.
- Upload a textura `rgba8`/`bgra8` (y `yuva420p`→RGBA para alpha).
- Medir: tiempo de decode por frame, tiempo de upload, latencia abrir→primer frame, seek p95,
  memoria por decoder.
- Probar un fichero truncado a mitad y uno con PTS desordenados.

**Métricas y osvj**

| Métrica | OSVJ objetivo | OSVJ mínimo |
| --- | --- | --- |
| Streams 1080p60 concurrentes | 4 | 2 |
| Decode p99 por frame | ≤ 8 ms | ≤ 16 ms |
| Upload p99 | ≤ 1.5 ms | ≤ 3 ms |
| Primer frame tras abrir | ≤ 300 ms | ≤ 500 ms |
| Seek p95 | ≤ 100 ms | ≤ 200 ms |
| Memoria por decoder | ≤ 150 MB | ≤ 250 MB |
| Fichero truncado | error tipado, sin pánico ni fuga | igual |

**Decisiones que habilita:** FFmpeg LGPL vs decoders nativos vs Media Foundation; política de
frames stale; pool de texturas; si el MVP soporta alpha VP9 o lo aplaza.

**Entregable:** binario que reproduce 4 fixtures en mosaico con métricas en CSV, `RESULT.md` y la
tabla final de codecs del MVP (`docs/SPEC.md` §4.2 actualizada).

---

## PoC-3 · Callback de audio + mezcla

**Pregunta:** ¿la mezcla de 8 clips de audio + 2 efectos cabe en el 40 % del bloque con 0 xrun?

**Alcance mínimo**

- Salida WASAPI (compartido y exclusivo) a 48 kHz estéreo, buffers 128/256/512.
- 8 fuentes de audio sintéticas mezcladas con ganancia y medidores.
- Un efecto de audio simple (filtro o compresor) para medir coste.
- Ring buffer SPSC para comandos; sin alloc/lock en el callback.
- Registro de xrun, tiempo de callback (p50/p99), latencia reportada por el dispositivo.
- Prueba de desconexión del dispositivo a mitad de reproducción.

**Métricas y osvj**

| Métrica | OSVJ |
| --- | --- |
| Callback p99 a 512 frames | ≤ 4.27 ms |
| Callback p99 a 256 frames | ≤ 2.13 ms |
| XRUN en 1 h a 512 | 0 |
| XRUN en 10 min a 128 (exclusivo) | 0 |
| Desconexión de dispositivo | detectada ≤ 2 s, sin pánico |
| Deriva vs reloj monotónico en 1 h | ≤ 1 ms |

**Riesgos:** latencia real de WASAPI exclusivo distinta de la reportada; efecto de los drivers de
audio de portátiles; comportamiento en Bluetooth.

**Entregable:** binario con tono de prueba y metrónomo, CSV de métricas, `RESULT.md`, decisión de
backend (`cpal` vs WASAPI directo) y tamaño de buffer por defecto.

---

## PoC-4 · Reloj BPM + trigger cuantizado

**Pregunta:** ¿el transporte dispara un evento en el beat solicitado con ≤ 1 frame de error y sin
deriva acumulada en una hora?

**Alcance mínimo**

- Reloj monotónico, BPM configurable, beat/bar, quantize de 1/4, 1/1 y 1 compás.
- Cola de eventos con timestamp; simulación de 10 000 disparos aleatorios.
- Registro de (beat solicitado, beat efectivo, error en ms y en muestras).
- Prueba de cambio de BPM en caliente y tap tempo.
- Simulación de jitter de planificación del SO inyectando retardos.

**Métricas y osvj**

| Métrica | OSVJ |
| --- | --- |
| Error de cuantización p95 | ≤ 1 frame (16.7 ms) |
| Error de cuantización máx | ≤ 2 frames |
| Deriva tras 1 h a 120 BPM | ≤ 1 ms |
| Cambio de BPM en caliente | sin salto de posición, error ≤ 1 frame |
| Orden de eventos con timestamps iguales | determinista (orden de emisión) |

**Riesgo principal:** usar coma flotante acumulativa para los beats. La solución esperada es
tiempo en muestras/enteros o racionales.

**Entregable:** simulación reproducible + `RESULT.md` + contrato de comandos con marca de tiempo
para `transport`.

---

## Qué NO prueban estos PoC

- Calidad de imagen comparada con la referencia: no hay oráculo y no se busca.
- Compatibilidad de formatos o protocolos de terceros.
- Rendimiento con plugins ajenos.
- Comportamiento en macOS/Linux (aplazado por D-09).

Si una fase posterior necesita una respuesta que estos cuatro PoC no dan, se abre un PoC nuevo
con su propio presupuesto; no se improvisa dentro del producto.
