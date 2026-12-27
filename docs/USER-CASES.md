# Casos de usuario verificables

Criterio `AC-02`. Cada caso tiene un resultado esperado observable y una forma de verificación.
Prioridad **P0** = bloquea el MVP; **P1** = debe existir antes de la primera demo pública.

Convención: *verificación automática* significa que el caso se convierte en test de integración o
en secuencia de eventos replayable; si no, se marca *manual* con checklist.

---

## UC-01 · Arranque y apagado limpio — P0

**Objetivo:** abrir el producto sin proyecto y cerrarlo sin dejar procesos, handles ni ficheros
temporales.

**Precondiciones:** instalación limpia; sin proyecto previo ni autosave.

**Pasos**

1. Arrancar el binario.
2. Esperar a que la ventana esté interactiva.
3. Cerrar con la X y, en una segunda pasada, con Alt+F4 y con `Archivo > Salir`.

**Esperado**

- Ventana interactiva en ≤ 2 s en frío, ≤ 800 ms en caliente.
- Estado vacío claro: browser, grid de clips y panel de propiedades visibles, sin errores.
- Cierre en ≤ 500 ms, con mensaje de despedida en el log y código de salida 0.
- No quedan procesos hijo, handles de GPU ni `.tmp` en la carpeta de datos.

**Verificación:** test de integración de ciclo de vida + comprobación de temporales; manual para
las tres rutas de cierre.

---

## UC-02 · Crear, editar y guardar una composición — P0

**Objetivo:** editar la jerarquía y persistirla sin pérdida.

**Pasos**

1. Crear un deck, tres capas y un clip por capa.
2. Renombrar capas, ajustar opacidad, transform y blend de cada una.
3. Guardar como `set-a.osvj` y cerrar.
4. Reabrir el fichero.

**Esperado**

- Tras reabrir, jerarquía, nombres, orden, parámetros y asignación de buses idénticos.
- El fichero declara `schema_version`, `app_version` y `saved_at`.
- Guardar dos veces seguidas no duplica identificadores ni entradas de medios.
- Deshacer tras reabrir no revive estados de la sesión anterior.

**Verificación:** test de round trip modelo → fichero → modelo con comparación estructural.

---

## UC-03 · Abrir un proyecto de una versión anterior — P0

**Objetivo:** garantizar migraciones.

**Precondiciones:** fixture de la versión `N-1` congelado en el repositorio.

**Pasos**

1. Abrir el fixture con el binario actual.
2. Guardar en la versión nueva y reabrir.

**Esperado**

- Migración aplicada sin intervención; aviso no bloqueante indicando la versión de origen.
- Todos los datos del fixture presentes; los campos nuevos con su valor por defecto.
- El fichero migrado declara la versión nueva y vuelve a abrir sin cambios adicionales
  (idempotencia).

**Verificación:** test por cada migración, con fixtures versionados y comparación de instantánea.

---

## UC-04 · Proyecto corrupto o truncado — P0

**Objetivo:** rechazar de forma segura y no destruir nada.

**Pasos**

1. Truncar el fichero a la mitad.
2. Abrir.
3. Repetir con JSON inválido, con `schema_version` futura y con un campo de tipo incorrecto.

**Esperado**

- Error accionable con ruta, motivo y, si aplica, versión detectada.
- Ningún pánico, ningún proceso colgado, sin escritura sobre el fichero original.
- Se ofrece abrir el último autosave o empezar vacío.
- Con versión futura: se rechaza con mensaje claro de "proyecto de versión más reciente".

**Verificación:** tabla de ficheros corruptos generada en tests; cada caso comprueba código de
error y que el hash del fichero no cambia.

---

## UC-05 · Medio faltante y relink — P0

**Objetivo:** abrir un proyecto cuyos medios se han movido.

**Pasos**

1. Abrir un proyecto guardado y mover dos medios de carpeta.
2. Reasignar uno por relink y dejar el otro.
3. Guardar.

**Esperado**

- Los clips afectados aparecen como *offline*, sin romper la UI ni el transporte.
- Relink localiza por hash y, si no, permite elegir a mano; el clip queda operativo al instante.
- El clip no relinkeado mantiene su sitio y su configuración, y se guarda como offline.
- Al reabrir, el estado offline/online es el mismo.

**Verificación:** test de integración con proyecto sintético y carpeta temporal; manipulación de
`mtime` para forzar la búsqueda por hash.

---

## UC-06 · Escaneo de biblioteca grande con cancelación — P1

**Objetivo:** indexar sin bloquear y poder abortar.

**Pasos**

1. Elegir una carpeta con ≥ 5.000 ficheros, algunos corruptos y con extensiones no soportadas.
2. Cancelar a mitad.
3. Relanzar y dejar terminar.

**Esperado**

- UI y render interactivos durante todo el escaneo (frame time dentro de presupuesto).
- Cancelación en ≤ 2 s; los elementos ya indexados se conservan.
- Los corruptos se listan con motivo y no reintentan en bucle.
- Progreso, recuento y errores visibles; sin fugas de memoria entre ejecuciones.

**Verificación:** benchmark de escaneo con corpus sintético; medición de RSS antes/después.

---

## UC-07 · Reproducción de vídeo VFR con rotación — P0

**Objetivo:** respetar PTS y orientación.

**Precondiciones:** fixtures VP9 con FPS variable, rotación 90°, resolución no múltiplo de 16 y
un fichero con alpha.

**Pasos**

1. Reproducir en loop durante 5 minutos.
2. Hacer seek a tres posiciones.
3. Cambiar velocidad a 0.5× y 2×.
4. Reproducir el clip con alpha sobre una capa inferior.

**Esperado**

- Movimiento sin saltos ni aceleración espuria; audio (si lo hay) sincronizado dentro de ±1 frame.
- Rotación aplicada una sola vez; sin bandas ni desplazamiento.
- Alpha respetado en la composición.
- Seek al frame más cercano en ≤ 100 ms p95 y sin frame congelado.

**Verificación:** test de integración que compara PTS esperado vs presentado; inspección visual de
golden frames con tolerancia por GPU definida.

---

## UC-08 · Disparo de clip cuantizado a compás — P0

**Objetivo:** que el trigger respete el reloj musical.

**Pasos**

1. Fijar BPM 120 con quantize en 1 compás.
2. Disparar tres clips en momentos aleatorios dentro del compás.
3. Medir la entrada real de cada clip.

**Esperado**

- Cada clip empieza en el siguiente límite de compás, con error ≤ 1 frame de vídeo.
- El indicador de "pendiente de disparo" es visible y cancelable antes del límite.
- Con el transporte parado, el disparo es inmediato (política documentada).
- Repetir 200 veces no acumula deriva.

**Verificación:** `UC-08` automatizado con reloj simulado y registro de (beat solicitado, beat
aplicado).

---

## UC-09 · Crossfader y transición entre capas — P0

**Objetivo:** mezcla predecible.

**Pasos**

1. Capa A con un vídeo, capa B con otro.
2. Mover el crossfader de A a B en 2 s.
3. Cambiar opacidad y blend por separado.

**Esperado**

- Transición monótona sin saltos ni parpadeos; sin frames negros.
- La curva del crossfader es la documentada y repetible (medida por golden frames).
- Cambiar el blend no altera la opacidad efectiva.
- 60 fps mantenidos durante la transición en el hardware objetivo.

**Verificación:** golden frames del estado 0/25/50/75/100 % con tolerancia definida; métricas de
frame time durante la transición.

---

## UC-10 · Cambio de FPS de salida en caliente — P1

**Objetivo:** reconfigurar la salida sin reiniciar.

**Pasos**

1. Reproducir composición a 60 fps.
2. Cambiar a 50 y luego a 30 fps.
3. Volver a 60.

**Esperado**

- El cambio ocurre en ≤ 1 s, con un aviso breve y sin reiniciar la aplicación.
- El audio no se interrumpe ni se desincroniza.
- El reloj musical conserva el beat; la posición de los clips no salta.
- Se informa de frames perdidos durante la reconfiguración.

**Verificación:** test de integración con swapchain simulada; medición de continuidad de audio.

---

## UC-11 · Pérdida del dispositivo de audio — P0

**Objetivo:** recuperarse sin cerrar la aplicación.

**Pasos**

1. Reproducir audio por el dispositivo por defecto.
2. Desconectar el dispositivo (USB/Bluetooth) y esperar 10 s.
3. Reconectar y elegir el dispositivo en preferencias.

**Esperado**

- Detección en ≤ 2 s; la UI muestra el estado y el vídeo sigue.
- Sin pánico ni bloqueo del callback; el silencio es explícito.
- Al reconectar, reapertura automática o con un clic, y el transporte sigue en el beat.
- Los xrun generados se contabilizan sin inundar el log.

**Verificación:** manual con hardware; simulación posible desconectando un dispositivo virtual.

---

## UC-12 · Pérdida de dispositivo GPU (device lost) — P1

**Objetivo:** recuperar el render.

**Pasos**

1. Provocar `device lost` (driver reset o `TDR` forzado en el equipo de pruebas).
2. Observar la recuperación.

**Esperado**

- El render se pausa, se recrean recursos y se reanuda en ≤ 3 s.
- El audio no se interrumpe.
- Se informa al usuario una sola vez, sin bucle de reintentos.
- Si la recuperación falla, la aplicación sigue abierta y permite guardar.

**Verificación:** manual en hardware con TDR forzado; test con backend simulado.

---

## UC-13 · Cierre anómalo y autosave — P0

**Objetivo:** no perder trabajo.

**Pasos**

1. Editar durante 5 minutos con autosave activo.
2. Matar el proceso (Administrador de tareas).
3. Arrancar de nuevo.

**Esperado**

- Se ofrece recuperar el autosave, indicando fecha y antigüedad.
- Recuperar produce un documento válido; descartar no borra el proyecto original.
- Nunca se propone un autosave más antiguo que el último guardado manual.
- Tras recuperar, el autosave se archiva y no se vuelve a ofrecer.

**Verificación:** test de integración con proceso hijo terminado a la fuerza.

---

## UC-14 · Rutas Unicode, largas y de red — P1

**Objetivo:** no romper con nombres reales.

**Pasos**

1. Carpeta con acentos, cirílico, emoji y ruta > 260 caracteres.
2. Proyecto en una unidad de red lenta y luego desconectada.
3. Guardar mientras la red desaparece.

**Esperado**

- Los medios se indexan y reproducen; los nombres se muestran correctamente.
- Guardado en red: si falla, error claro y el último guardado local intacto.
- Sin pérdida de datos ni ficheros a medias.

**Verificación:** tests parametrizados con rutas generadas; prueba manual con recurso de red.

---

## UC-15 · MIDI, OSC y DMX en directo — P0

**Objetivo:** controlar sin tocar el ratón.

**Pasos**

1. Conectar un controlador MIDI y elegirlo en **F2 → Control en directo**.
2. Enviar la nota 36 y mover CC1/CC7.
3. Enviar `/osvj/column/2` y `/osvj/master` por OSC al puerto configurado.
4. Activar Art-Net hacia un receptor local y observar los 16 canales.
5. Reiniciar el programa y comprobar que la configuración sigue.

**Esperado**

- La nota dispara la columna 1; CC1 mueve el crossfader y CC7 el máster.
- OSC dispara la columna 2 y ajusta el máster; «Último OSC» lo refleja.
- El receptor recibe paquetes ArtDMX con máster, crossfader y opacidades.
- Puerto MIDI, puerto OSC, destino y universo persisten en `settings.json`.
- El disparo respeta la cuantización de `UC-08`.

**Verificación:** mapa fijo documentado en `docs/CONTROL.md`; prueba manual con hardware y
sonda UDP para OSC/Art-Net.

---

## UC-16 · Salida fullscreen en pantalla secundaria — P0

**Objetivo:** presentar en el proyector.

**Pasos**

1. Conectar una segunda pantalla.
2. Abrir la salida en ella y poner fullscreen.
3. Desconectar la pantalla y volver a conectarla.

**Esperado**

- La salida usa la resolución nativa y no muestra cursores ni bordes.
- La UI principal sigue usable en la otra pantalla.
- Al desconectar, la salida se pausa con aviso; al reconectar, vuelve sola a la misma pantalla.
- El frame time no se degrada por tener dos superficies.

**Verificación:** manual con dos pantallas; métricas de frame time en ambos casos.

---

## UC-17 · Medio corrupto durante la reproducción — P1

**Objetivo:** degradar sin tumbar.

**Pasos**

1. Reproducir un clip y truncar el fichero en disco mientras se reproduce.
2. Repetir con un fichero que produce error de decode a mitad.

**Esperado**

- El clip se marca en error, se detiene y el resto de la composición continúa.
- Sin pánico, sin fuga de VRAM y sin bucle de reintentos.
- Se puede reintentar manualmente tras reemplazar el fichero.

**Verificación:** test de integración con fichero manipulado en caliente.

---

## UC-18 · Soak de 8 horas — P1 (Fase 7)

**Objetivo:** demostrar estabilidad sostenida.

**Pasos**

1. Composición de 4 capas con vídeo y audio en loop, triggers automáticos cada 4 compases.
2. Ejecutar 8 h con métricas activas.
3. Guardar y reabrir al final.

**Esperado**

- 0 xrun audibles; frames perdidos < 0.01 %; RSS estable (±5 % tras la primera hora).
- VRAM estable; sin handles crecientes.
- El guardado final se reabre sin diferencias.

**Verificación:** ejecución programada con hardware etiquetado y volcado de métricas a `artifacts/`.
