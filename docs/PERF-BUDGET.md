# Presupuesto de rendimiento

Criterio `AC-03`. Todo número es un **presupuesto**, no una esperanza: si una PoC o una medición
lo incumple, se recorta alcance o se cambia la decisión técnica, no el presupuesto.

---

## 1. Hardware de referencia

Las mediciones solo son comparables si se etiquetan con el equipo. Antes de la primera PoC hay
que rellenar los campos marcados `«…»` y guardar el resultado en `artifacts/`.

| | **Mínimo** | **Objetivo** |
| --- | --- | --- |
| Rol | Debe funcionar, puede bajar a 30 fps en 4K | Debe cumplir todos los objetivos |
| CPU | 6 núcleos / 12 hilos, clase 2020 | 8 núcleos / 16 hilos, clase 2022 |
| RAM | 16 GB | 32 GB |
| GPU | DX12 FL12_1, 4 GB VRAM, clase GTX 1650 / RX 6400 | DX12 FL12_1, 8 GB VRAM, clase RTX 3060 / RX 6600 XT |
| Almacenamiento | SSD SATA | NVMe |
| Audio | WASAPI compartido, 48 kHz | WASAPI exclusivo, 48 kHz |
| Pantallas | 1×1080p | 2×1080p @ 60 Hz |
| Modelo exacto | «CPU / GPU / driver / build SO» | «CPU / GPU / driver / build SO» |

**Regla de etiquetado:** ningún resultado se acepta sin `equipo`, `driver`, `build`, `fecha` y
`commit`. Una captura sin etiqueta se descarta.

---

## 2. Presupuesto de frame

Base: 1080p, 60 fps, composición de 4 capas a pantalla completa, 4 efectos activos, una salida
adicional. Deadline 16.67 ms.

| Etapa | Presupuesto | Nota |
| --- | --- | --- |
| Entrada + scheduler + comandos | 0.5 ms | UI fuera del hilo de render |
| Selección y upload de frames | 2.5 ms | 4 capas; frames ya decodificados |
| Cadena de efectos | 4.0 ms | 4 efectos, pase completo |
| Composición y blends | 2.5 ms | Incluye opacidad y transform |
| Mapping / LUT de salida | 1.0 ms | Una salida extra en MVP |
| Present y margen | 2.0 ms | Cola de 1 frame |
| **Total comprometido** | **12.5 ms** | **≈ 25 % de margen** |

Criterios de aceptación medidos sobre 10 minutos en régimen estable, tras 30 s de calentamiento:

| Métrica | Pasa si |
| --- | --- |
| Frame time p50 | ≤ 12 ms |
| Frame time p99 | ≤ 16.6 ms |
| Frames perdidos | 0 en 10 min (objetivo); < 0.01 % (mínimo) |
| Tiempo de CPU del hilo de render p99 | ≤ 6 ms |
| `present` bloqueado p99 | ≤ 8 ms |

Escalado declarado: 4K a 30 fps usa el mismo presupuesto de 33.3 ms; 4K a 60 fps **no** está
soportado en hardware mínimo.

---

## 3. Presupuesto de audio

Frecuencia 48 kHz, estéreo. El coste del callback incluye mezcla de N clips, ganancia, medidores
y entrega al dispositivo.

| Buffer | Periodo | Presupuesto p50 | Presupuesto p99 | XRUN |
| --- | --- | --- | --- | --- |
| 128 frames | 2.67 ms | ≤ 0.67 ms | ≤ 1.07 ms | 0 en 10 min (exclusivo) |
| 256 frames | 5.33 ms | ≤ 1.33 ms | ≤ 2.13 ms | 0 en 1 h |
| 512 frames | 10.67 ms | ≤ 2.67 ms | ≤ 4.27 ms | 0 en 1 h |

- 25 % del periodo en p50 y 40 % en p99. El margen restante absorbe planificación del SO.
- Presupuesto con 8 clips de audio mezclados + 2 efectos de audio propios.
- Latencia de ida y vuelta declarada, no prometida: se mide y se muestra al usuario.
- Deriva reloj audio vs reloj monotónico < 1 ms por hora, corregida con resync suave.

---

## 4. Latencia percibida

| Acción | p95 | Cómo se mide |
| --- | --- | --- |
| Tecla/MIDI → cambio de parámetro visible | ≤ 50 ms | Timestamp del mensaje → timestamp de present |
| Disparo de clip → primer frame nuevo | ≤ 100 ms (inmediato) | Igual, sin cuantización |
| Error de cuantización | ≤ 1 frame (≤ 16.7 ms) | Beat solicitado vs beat efectivo |
| Seek a posición | ≤ 100 ms | Comando → frame mostrado |
| Acción de UI → respuesta visual de la UI | ≤ 33 ms | Timestamp en el evento |

La latencia total desde un controlador físico incluye el hardware y el display; el producto solo
es responsable de la parte medible en el proceso.

---

## 5. Decode y medios

| Métrica | Objetivo | Mínimo |
| --- | --- | --- |
| Streams 1080p60 VP9 concurrentes | 4 | 2 |
| Streams 1080p30 AV1 concurrentes | 3 | 1 |
| Primer frame tras abrir clip (SSD, 1080p) | ≤ 300 ms | ≤ 500 ms |
| Velocidad de escaneo (metadatos, sin thumbnail) | ≥ 300 ficheros/s | ≥ 150 ficheros/s |
| Thumbnails 256×144 | ≥ 20/s | ≥ 10/s |
| Memoria por decoder 1080p | ≤ 150 MB | ≤ 250 MB |

H.264/HEVC se decodifica por el sistema cuando está disponible; si no, el formato se muestra como
no soportado y no se promete conversión automática.

### DXV3 y texturas comprimidas

DXV3 decodifica en la GPU: `dxv` separa los paquetes DXT1/DXT5 del `.mov` y los sube como
`Bc1RgbaUnorm`/`Bc3RgbaUnorm`, de 8/16 bytes por bloque 4×4 en vez de 64 bytes RGBA. Ese 4–8×
menos de ancho de banda y de memoria es la razón de que no sature la CPU. Presupuesto:

| Métrica | Objetivo | Mínimo |
| --- | --- | --- |
| Streams DXV3 1080p60 concurrentes (BC en GPU) | 4 | 2 |
| CPU del hilo de decode DXV por capa 1080p60 | ≤ 4 % de un núcleo | ≤ 8 % |
| Ancho de banda de subida por capa 1080p60 | ≈ 500 MB/s BC1 | ≤ 1 GB/s |
| VRAM por capa 1080p con textura BC | ≤ 140 MB | ≤ 180 MB |
| Primer frame DXV tras abrir clip (SSD) | ≤ 150 ms | ≤ 300 ms |

Desde la v0.6 el consumidor se queda con el último fotograma de cada cola y recicla el buffer
anterior, así que un retraso puntual no acumula latencia ni memoria. Tampoco se duplican FPS al
escalar: un original de 30 fps se decodifica a 30. La conversión automática a DXV3 se pausa con
el transporte en marcha o grabando para no competir con el directo.

Si el adaptador no expone `TEXTURE_COMPRESSION_BC` o la capa necesita efectos, máscara,
grabación o mapeo de salidas, se descomprime a RGBA bajo demanda; ese camino usa el presupuesto
de frame normal y no promete tiempo real a 4K.

La conversión automática a DXV3 se hace en un worker secuencial con cola; no compite con el
render y se puede cancelar.

### Interfaz v0.7: navegador, preview y arrastre

| Aspecto | Presupuesto / regla |
| --- | --- |
| Escaneo de carpetas y miniaturas | En segundo plano, fuera del hilo de UI; el hilo de UI solo consume resultados ya listos |
| Streams de preview en vivo | Uno solo a la vez (`PreviewRuntime`); se para sin selección, en la pestaña Salida o con Monitores cerrado |
| Repintado del preview | Se detiene cuando el stream termina; no se repinta en bucle si no hay fotogramas nuevos |
| Arrastrar y soltar | Resuelve la celda con los rectángulos del fotograma anterior (`cell_rects`); sin asignación por fotograma más allá de limpiar ese vector |
| Ventanas de consola | Ninguna: ffmpeg y los workers funcionan sin consola visible |

---

## 6. Memoria y recursos

| Recurso | Límite |
| --- | --- |
| RSS en reposo (proyecto vacío) | ≤ 600 MB |
| RSS con 20 clips precargados | ≤ 1.5 GB |
| VRAM con 4 capas 1080p + 4 efectos | ≤ 2.0 GB |
| VRAM con una salida 4K | ≤ 2.5 GB |
| Handles de fichero abiertos | ≤ 64 en régimen estable |
| Crecimiento de RSS en soak de 8 h | ≤ 5 % tras la primera hora |

---

## 7. Arranque, proyecto y persistencia

| Operación | Presupuesto |
| --- | --- |
| Arranque en frío hasta ventana interactiva | ≤ 2 s |
| Arranque en caliente | ≤ 800 ms |
| Cierre ordenado con proyecto abierto | ≤ 500 ms |
| Cargar proyecto de 100 clips (sin medios) | ≤ 1 s |
| Guardar proyecto de 100 clips | ≤ 200 ms |
| Autosave | ≤ 100 ms, en worker, sin bloquear |
| Migración de esquema | ≤ 200 ms |

---

## 8. Método de medida

1. **Relojes.** `std::time::Instant` (monotónico) para todo el producto. GPU: timestamps de
   query en el backend; present: estadísticas de la swapchain (DXGI/Vulkan). Nunca `SystemTime`
   para intervalos.
2. **Instrumentación.** Spans de `diagnostics` por etapa de frame con nombre estable. Cada
   ejecución produce CSV en `artifacts/<fecha>-<commit>-<equipo>/` con columnas
   `frame_index, stage, duration_us, gpu_us, dropped`.
3. **Estadística.** 30 s de calentamiento, ventana de 10 min, tres ejecuciones, se reporta la
   peor de las tres para p99. Se publican p50/p95/p99/máx y recuento de muestras.
4. **Carga de prueba.** Composición sintética reproducible (4 capas, medios sintéticos generados
   por `tools/gen-media`, 1080p60), no material de terceros.
5. **Control de entorno.** Plan de energía "Alto rendimiento", sin grabación de pantalla, drivers
   fijados y anotados, sin otras aplicaciones 3D.
6. **Audio.** Contador de xrun del dispositivo + medida del tiempo de callback con temporizador
   de alta resolución en builds instrumentadas (no en release de distribución).

### Plantilla de informe

```text
Fecha:
Commit:
Equipo:            CPU / GPU / RAM / SSD / SO build / driver
Escenario:         (composición, resolución, fps, efectos, buffers)
Muestras:          n =
Frame p50/p95/p99/máx:
Frames perdidos:
Callback audio p50/p99, xrun:
RSS inicio/fin, VRAM pico:
Observaciones:
Veredicto:         PASA / NO PASA
```

---

## 9. Qué hacer si no se cumple

| Incumplimiento | Acción inmediata |
| --- | --- |
| Frame p99 > presupuesto en objetivo | Perfilar etapa; bajar efectos o resolución; no subir el deadline |
| Frame p99 > presupuesto en mínimo | Reducir alcance del MVP (menos capas/efectos) y documentarlo |
| XRUN en buffer 256 | Subir a 512 por defecto y exponer la elección; investigar el callback |
| Decode por debajo del mínimo | Limitar codecs del MVP y exigir proxies (fase posterior) |
| Deriva de reloj > límite | Revisar aritmética del transporte antes de añadir funciones |
| Memoria creciendo en soak | Bloquear release; es un fallo, no un detalle |
