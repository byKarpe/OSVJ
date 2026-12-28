# Control en directo: MIDI, OSC y DMX

OSVJ 0.4 acepta control externo por **MIDI**, **OSC** y **DMX (Art-Net)**. Todo se
configura en **F2 → Ajustes y control** y se guarda en `settings.json`, así que se
recupera al volver a abrir el programa.

## MIDI

1. Conecta el controlador antes de abrir OSVJ (o pulsa **Actualizar** en Ajustes).
2. En **F2 → Control en directo → MIDI** elige el puerto.
3. La etiqueta «Último MIDI» muestra el mensaje recibido, útil para identificar
   qué envía cada mando.

Mapa fijo:

| Mensaje MIDI | Acción |
| --- | --- |
| Nota 36–43 (Note On) | Dispara la columna 1–8 |
| Nota 48–51 (Note On) | Dispara la columna 1–4 |
| CC 1 | Crossfader A/B (0–127) |
| CC 7 | Máster (0–127) |
| CC 10–13 | Opacidad de la capa 1–4 |
| CC 64 | Reproducir / pausar (valor > 63) |
| CC 65 | Pánico: detiene todas las capas (valor > 63) |
| Pitch Bend | Crossfader (14 bits) |

No hace falta «MIDI learn» para el mapa fijo: está documentado para que puedas
etiquetar los mandos de tu controlador una sola vez.

### MIDI learn (v0.4)

Para cambiar el mapa sin editar nada:

1. En **F2 → MIDI learn** pulsa **Aprender** junto al parámetro (crossfader,
   maestro u opacidad de una capa).
2. Mueve el mando o fader del controlador. Se mostrará «MIDI aprendido: CCn → …».
3. La asociación se guarda en `settings.json` y sustituye al mapa fijo para ese
   número de CC. Puedes quitarla con **Quitar** o borrar todas.

Los botones de nota (columnas) y el pitch bend siguen usando el mapa fijo. Si un
CC aprendido coincide con uno del mapa fijo, gana la asociación aprendida.

## OSC

OSC escucha por **UDP** en `127.0.0.1` (solo local) y en el puerto indicado
(7000 por defecto). El servidor se inicia y se detiene con el botón
**Iniciar OSC / Detener OSC**; el puerto se puede cambiar sin reiniciar el
programa. Para aceptar control desde otros equipos de la red hay que definir
`OSVJ_OSC_BIND=0.0.0.0` (o una IP local concreta) de forma explícita.

Direcciones (el primer argumento puede ser `int` o `float`):

| Dirección | Acción |
| --- | --- |
| `/osvj/column/1` … `/osvj/column/8` | Dispara esa columna |
| `/osvj/crossfader` | Crossfader A/B (0–1) |
| `/osvj/master` | Máster (0–1) |
| `/osvj/bpm` | BPM (40–300) |
| `/osvj/layer/1/opacity` … `/osvj/layer/4/opacity` | Opacidad de capa (0–1) |
| `/osvj/play` | Reproducir |
| `/osvj/pause` | Pausar |
| `/osvj/stop` | Pausar y detener capas |
| `/osvj/panic` | Detener todas las capas |

Ejemplo con `oscsend` (liblo) o cualquier app móvil de OSC:

```text
oscsend localhost 7000 /osvj/column/3
oscsend localhost 7000 /osvj/master f 0.8
```

El programa muestra «Último OSC» con la dirección y el valor recibidos.

## DMX (Art-Net)

OSVJ envía **Art-Net** (`ArtDMX`) por UDP al destino configurado: IP o `IP:puerto`
(6454 por defecto). Activa la casilla **Art-Net**, escribe el destino y el universo
(0–32767). Se envían paquetes a ~30 Hz cuando algo cambia y un latido cada 900 ms.

Canales publicados dentro del universo (1 = primer canal):

| Canal | Uso |
| ---: | --- |
| 1 | Máster |
| 2 | Crossfader |
| 3–6 | Opacidad de las capas 1–4 |
| 7–10 | Columna activa de las capas 1–4 (0 = ninguna, 28 = columna 1 … 224 = columna 8) |
| 11 | BPM escalado (60–180 → 0–255) |
| 12 | Nivel de audio |
| 13–16 | Bandas de espectro 1–4 |

Es una salida de **monitorización**: OSVJ no recibe DMX, solo publica su estado para
que una mesa de luces o un software de iluminación reaccione al set.

## Grabación

La grabación escribe un **MP4 H.264** de la primera salida (o de la composición si
no hay salidas) a la carpeta de grabaciones:

- **R** o el botón rojo de la barra superior empieza y termina la grabación.
- En **F2 → Grabación** puedes elegir la carpeta y ver FPS, frames y duración.
- La carpeta por defecto es `grabaciones` dentro de la carpeta de datos
  (`%LOCALAPPDATA%\OSVJ\grabaciones`).
- El nombre es `osvj-AAAAMMDD-HHMMSS.mp4`.
- `ffmpeg` es externo y opcional: coloca el binario verificado en
  `%LOCALAPPDATA%\OSVJ\ffmpeg\ffmpeg.exe` o usa `OSVJ_FFMPEG` junto con
  `OSVJ_ALLOW_CUSTOM_FFMPEG=1`. Consulta `packaging/AVISO-ffmpeg.txt`.

La grabación mantiene la duración real: si el render baja de los FPS configurados
repite el último frame, y si va por encima descarta los frames sobrantes.

## Plugins declarativos

En **F2** no hay que instalar nada: un plugin es un preset JSON en
`plugins/<nombre>.json` dentro de la carpeta de datos. En la ranura de efecto elige
**Plugin** y escribe el nombre del preset (sin `.json`).

```json
{
  "exposure": 1.0,
  "contrast": 1.1,
  "saturation": 0.8,
  "tint": [1.0, 0.9, 0.95],
  "mix": 1.0
}
```

- `exposure`: multiplica la luz (1 = sin cambio).
- `contrast`: contraste alrededor del gris medio (1 = sin cambio).
- `saturation`: 0 = gris, 1 = normal, >1 satura.
- `tint`: multiplicador RGB.
- `mix`: intensidad global del efecto (0–1).

Todos los campos son opcionales. El efecto se aplica en CPU, sin cargar código
nativo: no hay riesgo de ejecutar binarios de terceros. Los plugins con código
nativo (FFGL/VST) y NDI siguen fuera de alcance por licencia y seguridad.
