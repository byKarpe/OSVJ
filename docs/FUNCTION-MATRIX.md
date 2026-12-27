# Matriz de funciones

Criterio `AC-01`. Cada función tiene un alcance único: **MVP**, **Fase N** (posterior) o
**Fuera**. "Equivalencia" aquí significa comportamiento observable comparable en el flujo
descrito, nunca compatibilidad de archivos o binarios.

Leyenda de alcance: `MVP` entra en la primera entrega; `F3`…`F7` es una fase posterior;
`Fuera` no está en el producto previsto y requeriría una decisión nueva.

| ID | Área | Función | Alcance | Notas / límite |
| --- | --- | --- | --- | --- |
| F-01 | Proyecto | Composición con decks, capas y clips | MVP | Jerarquía de `docs/SPEC.md` §5 |
| F-02 | Proyecto | Guardar/cargar versionado | MVP | Esquema propio; nunca `.avc` |
| F-03 | Proyecto | Autosave y recuperación tras cierre anómalo | MVP | Fichero separado; nunca pisa el último guardado bueno |
| F-04 | Proyecto | Deshacer/rehacer por comando | MVP | En memoria, límite configurable |
| F-05 | Proyecto | Migración de esquema con fixtures | MVP | Desde la primera versión publicada |
| F-06 | Proyecto | Diagnóstico de rutas perdidas y relink | MVP | Por hash y por nombre |
| F-07 | Proyecto | Presets propios de composición/efecto | F3 | Formato propio documentado |
| F-08 | Proyecto | Importar proyectos de terceros (`.avc`) | Fuera | Sin especificación pública; no se promete |
| F-09 | Biblioteca | Indexar stills, secuencias y vídeo | MVP | Codecs de `docs/SPEC.md` §4.2 |
| F-10 | Biblioteca | Thumbnails y metadatos asíncronos | MVP | Cuota de memoria y cancelación |
| F-11 | Biblioteca | Búsqueda y filtros por nombre/tipo/duración | MVP | Sin indexado semántico |
| F-12 | Biblioteca | Medios offline y relink interactivo | MVP | `UC-05` |
| F-13 | Biblioteca | Vigilancia de carpeta en caliente | F2 | Opcional; no bloquea el resto |
| F-14 | Biblioteca | Etiquetas y colecciones de usuario | F7 | Fuera del MVP |
| F-15 | Transporte | Play/pause/stop global | MVP | Reloj monotónico |
| F-16 | Transporte | BPM manual, tap tempo, nudge | MVP | `UC-08` |
| F-17 | Transporte | Beat/bar, compás y cuantización | MVP | Error ≤ 1 frame de vídeo |
| F-18 | Transporte | Loop y multiplicar/dividir tempo | MVP (loop) / F4 (división) | División tras estabilizar el reloj |
| F-19 | Transporte | Metrónomo con click | F4 | Ruta de audio propia |
| F-20 | Transporte | Resync de capas al beat | F4 | Requiere reloj validado en PoC-4 |
| F-21 | Transporte | SMPTE timecode (LTC/MTC) | F4 | Solo tras revisar protocolo y hardware |
| F-22 | Transporte | Ableton Link | F4 | Depende de librería y licencia; decisión aparte |
| F-23 | Reproducción | Stills y secuencias de imágenes | MVP | Loop y velocidad base |
| F-24 | Reproducción | Vídeo con velocidad y loop | v0.2 | VP9/AV1; H.264 según §4.2; bucle y velocidad 0,1×–4× |
| F-25 | Reproducción | Clips de audio sincronizados | v0.2 | `rodio` por capa; sigue transporte y volumen |
| F-26 | Reproducción | Cue points y marcadores | F3 | Persistidos en el clip |
| F-27 | Reproducción | Soporte de VFR y rotación | MVP | Basado en PTS, probado en `UC-07` |
| F-28 | Reproducción | Proxies y transcodificación interna | F7 | Fuera del MVP |
| F-29 | Composición | Disparo de clip y de columna | MVP | `UC-08` |
| F-30 | Composición | Reglas de transición por capa y crossfader A/B | MVP / v0.4 | Curvas de transición por capa añadidas en v0.4 |
| F-31 | Composición | Opacidad, transform (posición/escala/rotación) | MVP | 2D; mezcla y transformación en GPU desde v0.5 |
| F-32 | Composición | Blend modes prioritarios (normal, add, multiply, screen) | MVP / v0.4 | 13 modos en v0.4 (aclarar, oscurecer, superponer, diferencia, exclusión, dodge, burn, luz dura/suave) |
| F-33 | Composición | Máscaras por capa | v0.3 | Rectángulo/elipse con suavizado e inversión |
| F-34 | Composición | Grupos de capas y buses | F3 | MVP usa A/B + master |
| F-35 | Composición | Transformación 3D / mesh warp por capa | Fuera | Solo corrección de perspectiva en salidas |
| F-36 | Efectos | Cadena de efectos con bypass y parámetros | MVP | Dos ranuras por capa |
| F-37 | Efectos | Modulación por audio (FFT) y LFO | v0.3 (FFT) / v0.4 (LFO) | LFO por capa sincronizado al BPM; espectro de 8 bandas |
| F-38 | Efectos | Efectos de terceros FFGL/VST/AFX | Fuera | ABI propietaria/no pública; no se implementa |
| F-39 | Efectos | Editor de nodos visual (Wire) | F6 | Formato propio; nunca grafos Wire |
| F-40 | Audio | Dispositivo de salida y mezcla | v0.2 | WASAPI compartido vía `rodio`; sin callback propio |
| F-41 | Audio | Medidores de nivel y VU | v0.3 | Nivel y bandas del analizador en la barra/DMX |
| F-42 | Audio | Entrada de audio en vivo | F5 | Requiere presupuesto adicional |
| F-43 | Audio | Análisis espectral para visuales | v0.3 | FFT 1024, salto 512, 8 bandas |
| F-44 | Salida | Preview en ventana | MVP | 720p; pestaña Preview / En vivo con clip y composición lado a lado (v0.5) |
| F-45 | Salida | Una salida fullscreen en pantalla secundaria | MVP | `UC-16`; monitor elegible por salida (v0.5) |
| F-46 | Salida | Múltiples salidas simultáneas | v0.2 | Cada salida abre su propia ventana egui |
| F-47 | Salida | Pantallas, slices y geometría/UV | v0.2 | Editor con arrastre y campos numéricos; corte rectangular, elíptico o con esquinas redondeadas para LED (v0.5) |
| F-48 | Salida | Warping, máscaras de salida y soft edge | v0.3 | Warp por esquinas y soft edge por corte; máscaras en capas |
| F-49 | Salida | Salida de red NDI o equivalente | Fuera | Requiere SDK propietario; no se promete |
| F-50 | Salida | Syphon/Spout | Fuera | Dependencia de plataforma y mantenimiento |
| F-51 | Control | Teclado y atajos configurables | MVP | 1 perfil; perfiles múltiples en F4 |
| F-52 | Control | MIDI learn, bindings y feedback | v0.4 | Learn persistente para crossfader, maestro y opacidades; notas/CC fijos documentados |
| F-53 | Control | OSC con address map documentado | v0.3 | Servidor UDP; `docs/CONTROL.md` |
| F-54 | Control | DMX: patching, universos y Art-Net/sACN | v0.3 (Art-Net) | 16 canales; sACN en F5 |
| F-55 | Control | Importar mapas de atajos de terceros | Fuera | Formato propietario |
| F-56 | Grabación | Captura de salida vídeo+audio | v0.3 (vídeo) | MP4 H.264 con ffmpeg incluido; audio en F6 |
| F-57 | Grabación | Exportación con codec configurable | F6 | Hoy H.264/MP4 fijo |
| F-58 | Extensibilidad | ABI de plugins propia con sandbox | F6 | `plugin-api`; presets declarativos ya en v0.3 |
| F-59 | Plataforma | Windows 10/11 x64 | MVP | D-01 |
| F-60 | Plataforma | macOS / Linux | F7+ | Tras estabilizar Windows |
| F-61 | Plataforma | GPU sin DX12 FL12_1 | Fuera | Requisito mínimo D-04 |
| F-62 | Diagnóstico | Logs, métricas y volcado de estado | MVP | Sin datos personales por defecto; `--selftest` compara la composición GPU con la de CPU |
| F-63 | Diagnóstico | Crash reporting opt-in | F7 | Consentimiento explícito |
| F-64 | Integración | API local / MCP de terceros | Fuera | Sin contrato público verificado |
| F-65 | Automatización | Piloto automático de columnas al BPM | v0.4 | Secuencial o aleatorio cada N beats; `A` |
| F-66 | Salida | Apagón de salida | v0.4 | Botón «Negro»/tecla `B`; no detiene clips |
| F-67 | Reproducción | Convertidor DXV3 integrado | v0.5 | Codificador propio + muxer QuickTime; alfa opcional DXT5; conversión automática al importar |
| F-68 | Interfaz | Disparo por thumbnail y selección por nombre | v0.5 | El thumbnail lanza el clip; la franja del nombre solo selecciona para preview/edición |
| F-69 | Interfaz | Franja horizontal de capas y ventana de detalles | v0.5 | Controles básicos visibles sobre la rejilla; transformación, LFO, efectos y máscara en ventana aparte |
| F-70 | Interfaz | Búsqueda de medios en todo el equipo | v0.5 | Por nombre, en segundo plano, saltando carpetas de sistema; resultados con doble clic |
| F-71 | Interfaz | Monitores de composición, preview y en vivo en paralelo | v0.5 | Pestaña Composición; la pestaña Preview / En vivo mantiene el selector de monitor |
| F-72 | Diagnóstico | Monitor de CPU, RAM, FPS y GPU | v0.5 | Barra inferior refrescada cada 500 ms en Windows |
| F-73 | Reproducción | Reproductor DXV3 nativo con texturas comprimidas | v0.5 | Demuxer `.mov` y decodificador DXT propios; sube BC1/BC3 a la GPU sin pasar por RGBA y descomprime bajo demanda para grabación/salidas |
| F-74 | Reproducción | Reproducción de vídeo sin picos de CPU | v0.6 | Solo el último fotograma por capa, buffers reciclados, sin duplicar FPS ni ampliar en CPU y parada no bloqueante al disparar |
| F-75 | Diagnóstico | FPS reales de vídeo y descartes | v0.6 | La barra inferior separa FPS de interfaz, FPS de vídeo y fotogramas descartados; cada capa indica DXV·GPU o ffmpeg·CPU |
| F-76 | Reproducción | Optimización DXV3 automática y no intrusiva | v0.6 | Barrido de la biblioteca con 720p por defecto, pausado durante el directo, con progreso, fallos visibles y reintento |
| F-77 | Interfaz | Espacios de trabajo persistibles (layouts) | v0.7 | Clásico, Mezclador, Pestañas y Libre, conmutables desde la barra superior y con `Ctrl+1`…`Ctrl+4` fuera de la edición de texto; espacio recordado entre sesiones |
| F-78 | Biblioteca | Navegador de carpetas con miniaturas | v0.7 | Raíces del equipo, migas, atrás/adelante/arriba y filtro; escaneo y miniaturas (imagen y vídeo) en segundo plano; cambiar de carpeta limpia las miniaturas |
| F-79 | Salida | Preview en vivo del clip seleccionado | v0.7 | Stream independiente de la última selección (navegador o celda), con motor `DXV·GPU`/`ffmpeg·CPU`; se detiene en Salida, al cerrar Monitores o sin selección |
| F-80 | Interfaz | Arrastrar y soltar a celda concreta e intercambio | v0.7 | Navegador/biblioteca/generadores a una celda (capa × columna) sin dispararla; arrastre entre celdas intercambia; ficheros externos sobre una celda colocan el primero e importan el resto |
| F-81 | Interfaz | Paneles plegables persistentes | v0.7 | Navegador, Rejilla, Capas, Pie/Recursos, Ajustes, Ayuda y Detalles plegables/redimensionables con cabecera visible; tamaños y estado recordados |
| F-82 | Interfaz | Espacio Libre con bloques flotantes | v0.7 | Bloques movibles y redimensionables en ventana; posición y tamaño persistidos |

**Recuento MVP:** 31 funciones (contando solo la parte MVP de F-18 y F-52). Si alguna crece en
alcance, sale del MVP antes que ampliar la fecha: el límite es el presupuesto de
`docs/PERF-BUDGET.md`, no la lista de deseos.
