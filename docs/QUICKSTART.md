# OpenSource VJ — Guía rápida (v0.7)

OpenSource VJ (OSVJ) es un mezclador audiovisual para directo inspirado en el flujo de trabajo
clásico de VJ: rejilla de clips, capas, efectos, crossfader y mapeo de salidas con cortes. Es
un programa propio e independiente: no incluye código, activos ni formatos de terceros.

Esta guía está pensada para usar el programa sin tocar código.

---

## 1. Abrir el programa

1. Abre esta carpeta.
2. Haz doble clic en **`OSVJ.exe`**.

No hace falta instalar nada más: el paquete incluye `ffmpeg/ffmpeg.exe` para vídeo y
grabación. La primera vez, Windows puede mostrar el aviso de SmartScreen porque el ejecutable
no está firmado: pulsa **Más información → Ejecutar de todas formas**.

Al arrancar se carga la última sesión guardada o, si no existe, una **demo** con capas y
clips ya colocados. No se reproduce nada por sí solo: pulsa una tecla `1`–`8` o un thumbnail
para lanzar un clip, y `Espacio` para arrancar el reloj musical. Así tienes el control desde
el primer segundo.

> Si tienes la ventana pequeña o en otro monitor, usa **Ajustes** para cambiar la resolución
> de trabajo y **F11** para pantalla completa.

---

## 2. Lo primero que verás

```text
┌──────────────────────────── Barra superior ────────────────────────────┐
│ Proyecto · Reproducir · BPM · TAP · Cuantizar · Maestro · Salida       │
├────────────────────────────────────────────────────────────────────────┤
│ Capas 1–4: nombre · ver · solo · opacidad · mezcla · XF · Detalles…    │
├─────────────┬──────────────────────────────────────────────────────────┤
│ Navegador   │  Composición  │   Preview   │   En vivo                 │
│ + búsqueda  │  (monitor)    │   (clip)    │   (salida)                │
│ + biblioteca│                                                          │
├─────────────┼──────────────────────────────────────────────────────────┤
│             │  Rejilla de clips: 4 capas × 8 columnas                  │
├─────────────┴──────────────────────────────────────────────────────────┤
│ CPU · RAM · FPS · GPU                    Estado y mensajes             │
└────────────────────────────────────────────────────────────────────────┘
```

- **Navegador (izquierda):** buscador de todo el equipo, lista de medios importados,
  generadores procedurales e inspector del clip seleccionado.
- **Composición (centro):** tres monitores en paralelo: la composición completa, el preview
  del clip seleccionado y la salida en vivo.
- **Preview / En vivo (centro, otra pestaña):** el clip seleccionado y la composición a mayor
  tamaño, con un selector de monitor para abrir la vista en vivo a pantalla completa en la
  pantalla que elijas.
- **Salida / Mapeo (centro, otra pestaña):** lienzos, cortes y ventanas de proyección.
- **Franja de capas (sobre la rejilla):** las cuatro capas en horizontal con visibilidad,
  solo, opacidad, mezcla y crossfader. El botón **Detalles…** abre transformación, máscara,
  transición, LFO y efectos de esa capa.
- **Rejilla (abajo):** clips por capa y columna.
- **Barra inferior:** uso de CPU y RAM, FPS y GPU activa.
- **Barra superior:** grabación, chips de estado (MIDI/OSC/DMX/REC) y ajustes.

---

## 2.1. Lo nuevo en la v0.7

### Elegir espacio

En la **barra superior** elige uno de los cuatro espacios: **Clásico**, **Mezclador**,
**Pestañas** o **Libre**. También puedes pulsar `Ctrl+1`, `Ctrl+2`, `Ctrl+3` o `Ctrl+4`
(fuera de la edición de texto) para cambiar al instante. El espacio elegido, el mosaico de
Libre y el tamaño y estado de los paneles de la disposición se recuerdan al cerrar el programa.
En **Libre** los bloques son flotantes: muévelos arrastrando de su cabecera y redimensiónalos
desde su esquina.

### Plegar y mostrar paneles

Navegador, Rejilla, Capas y Pie/Recursos se pueden **plegar y redimensionar**. Al plegar un
panel queda visible su cabecera para volver a abrirlo con un clic; tamaños y estado se guardan
entre sesiones. Ajustes, Ayuda y Detalles se abren como ventanas y se cierran con la X.

### Navegar carpetas

En el navegador:

- **Raíces del equipo** en «Equipo»: rutas y unidades para empezar.
- **Migas de ruta** para subir a una carpeta anterior, botones **atrás / adelante / arriba**.
- **Filtro** para mostrar solo lo que coincida con el texto, y búsqueda como hasta ahora.
- Las carpetas se escanean **en segundo plano** y las **miniaturas** (también de vídeo)
  aparecen poco a poco sin bloquear la interfaz; al cambiar de carpeta las miniaturas
  anteriores se limpian.
- En «Equipo» la búsqueda global recorre todo el equipo; en «Biblioteca» el inspector
  muestra el clip seleccionado.

### Preview en vivo

La **última selección** (un fichero del navegador o una celda de la rejilla) se reproduce
en **Preview en tiempo real**, con su motor (`DXV·GPU` o `ffmpeg·CPU`) visible. El preview
se **detiene** al pasar a la pestaña **Salida**, al cerrar el bloque de **Monitores** o
cuando no hay selección, para no gastar CPU en el directo.

### Arrastrar a una celda concreta

- Arrastra un medio del **navegador**, de la **biblioteca** o un **generador** hasta una
  celda (**capa × columna**): queda colocado allí **sin dispararse**; tú decides cuándo
  lanzarlo.
- Arrastra **de una celda a otra** para **intercambiar** sus clips.
- Suelta **ficheros externos** del Explorador **sobre una celda**: el primero se coloca en
  esa celda y el resto se importa a la biblioteca. Si los sueltas fuera de la rejilla, solo
  se importan y quedan seleccionados.

---

## 3. Colocar un clip

1. Selecciona una celda de la rejilla (clic izquierdo). Verás su borde resaltado.
2. En el navegador elige un medio o un generador. En **Biblioteca** y **Generadores** puedes
   pulsar **«Usar aquí»** o hacer **doble clic**; desde **Equipo**, el doble clic importa y
   selecciona el medio (después arrástralo a la celda).
3. También puedes arrastrar el medio directamente a la celda.

También puedes:

- **Buscar en el equipo:** escribe parte del nombre en el campo del navegador; la búsqueda
  recorre tu perfil y todas las unidades en segundo plano. Haz doble clic en un resultado o
  pulsa **+** para añadirlo.
- **Lista de medios:** los medios añadidos aparecen bajo «Biblioteca»; clic para seleccionar,
  doble clic para colocarlos en la celda activa.
- **Importar** imágenes, GIF, vídeo o audio con los botones del navegador.
- **Arrastrar ficheros** desde el Explorador a la ventana.
- Usar **clic derecho → Asignar medio seleccionado** sobre una celda.

En la pestaña **Generadores** hay visuales que no necesitan ficheros: plasma, ondas,
túneles, damero, barras, **espectro reactivo** y más. El espectro escucha el audio que suena
en el programa y dibuja barras en tiempo real.

Con una celda seleccionada aparece el **inspector de clip**: cambia el nombre, la
**velocidad** (0,1×–4×) y la **repetición** de vídeos y audios, o vacía y dispara la celda.

---

## 4. Disparar y mezclar

- **Clic en el thumbnail de una celda con clip:** lo dispara en esa capa.
- **Clic en la franja del nombre (abajo de la celda):** solo lo selecciona para verlo en
  **Preview / En vivo** y editarlo, como en Resolume; no lo lanza.
- **Teclas `1`–`8`:** disparan la columna completa.
- **`Espacio`:** reproduce o pausa el reloj musical.
- **`Esc`:** cierra ventanas y detiene todas las capas.
- **Cuantizar:** `Off`, `Beat`, `Bar` o `2 Bars`. Con cuantización, el disparo espera al
  siguiente límite musical y aparece un punto amarillo en la celda.
- **Crossfader `XF`:** cada capa puede seguir a `A`, a `B` o quedar fuera (`Off`). El
  crossfader superior mezcla ambos lados.
- **Maestro:** opacidad global de la composición.
- **Opacidad / Mezcla:** por capa, con modos Normal, Sumar, Multiplicar y Trama.
- **Transformación:** posición, escala y giro.
- **Máscara:** rectángulo o elipse con tamaño, suavizado, posición e inversión. Se aplica
  antes de mezclar la capa.
- **Efectos:** dos ranuras por capa; puedes cambiar el tipo, activarlas y ajustar sus
  parámetros. El efecto se aplica antes de mezclar la capa.

Consejo: empieza con dos capas y el crossfader para practicar transiciones; luego añade
efectos y una tercera capa.

---

## 5. Mapear una salida con cortes

La pestaña **Salida / Mapeo** permite enviar la composición a una o varias pantallas y
recortarla por zonas.

1. Abre la pestaña **Salida / Mapeo** (o pulsa `F3`).
2. Elige una salida o pulsa **Añadir** para crear otra.
3. Ajusta su **tamaño** (por ejemplo 1920×1080).
4. Pulsa **Añadir corte**. Cada corte tiene:
   - **Origen:** qué parte de la composición usa (coordenadas 0–1).
   - **Destino:** dónde se coloca en el lienzo, en píxeles.
   - **Forma:** rectángulo, elipse o rectángulo con esquinas redondeadas. Sirve para pantallas
     LED con formas especiales (anillos, columnas, paneles con esquinas curvas).
   - **Opacidad** y **suavizado** de borde.
   - **Perspectiva:** desplaza cada esquina para corregir el *keystone* de un proyector.
5. Arrastra el corte en la previsualización para moverlo, o su esquina inferior derecha para
   redimensionarlo. Los campos numéricos permiten ajustes finos.
6. Opcionalmente activa **Efecto de salida** para aplicar un filtro a todo el lienzo después de
   componer los cortes.
7. En **Monitor** elige «Ventana normal» o una pantalla concreta. Si eliges una pantalla, la
   salida se abre a pantalla completa directamente en ese monitor.
8. Pulsa **Abrir ventana** para proyectar esa salida.
   - **`F`** en la ventana de salida: pantalla completa.
   - **`Esc`**: salir de pantalla completa.

La pestaña **Preview / En vivo** repite esta idea para la composición: elige el monitor en
«Monitor en vivo» y pulsa **Abrir ventana en vivo**.

Atajos útiles del editor de cortes: **Llenar lienzo**, **Centrar** y **Cuadrar 16:9**.
El **patrón de prueba** sustituye la composición por una rejilla de calibración para
comprobar la geometría antes de proyectar.

---

## 6. Control en directo (MIDI, OSC y DMX)

Abre **`F2` → Ajustes y control**. Todo se guarda en `settings.json`.

### MIDI

1. Conecta el controlador y pulsa **Actualizar**.
2. Elige el puerto en la lista. «Último MIDI» muestra lo que llega.

| Mensaje | Acción |
| --- | --- |
| Nota 36–43 | Dispara la columna 1–8 |
| CC 1 | Crossfader |
| CC 7 | Máster |
| CC 10–13 | Opacidad de la capa 1–4 |
| CC 64 | Reproducir / pausar |
| CC 65 | Pánico (detener capas) |
| Pitch Bend | Crossfader |

### OSC

El servidor escucha por **UDP** (7000 por defecto). Se inicia y detiene con **Iniciar OSC /
Detener OSC**.

| Dirección | Acción |
| --- | --- |
| `/osvj/column/1` … `/osvj/column/8` | Dispara columna |
| `/osvj/crossfader` | Crossfader (0–1) |
| `/osvj/master` | Máster (0–1) |
| `/osvj/bpm` | BPM (40–300) |
| `/osvj/layer/1/opacity` … `/osvj/layer/4/opacity` | Opacidad de capa |
| `/osvj/play`, `/osvj/pause`, `/osvj/stop`, `/osvj/panic` | Transporte |

### DMX (Art-Net)

Activa **Art-Net**, indica destino (`IP` o `IP:puerto`) y universo. OSVJ **envía** 16 canales:
máster, crossfader, opacidades, columnas activas, BPM, nivel y bandas de espectro. No recibe
DMX. El detalle está en `docs/CONTROL.md`.

---

## 7. Grabar

- Pulsa **`R`** o el botón rojo de la barra superior para empezar y terminar.
- El MP4 (H.264) se guarda en `grabaciones` dentro de la carpeta de datos, con nombre
  `osvj-AAAAMMDD-HHMMSS.mp4`.
- En **`F2` → Grabación** puedes cambiar la carpeta y ver FPS, frames y duración.
- Se graba la primera salida o, si no hay salidas, la composición.

---

## 8. Plugins declarativos

Un plugin es un preset JSON, no código nativo. Crea `plugins/<nombre>.json` en la carpeta de
datos (Ajustes → Abrir carpeta de datos):

```json
{
  "exposure": 1.0,
  "contrast": 1.1,
  "saturation": 0.8,
  "tint": [1.0, 0.9, 0.95],
  "mix": 1.0
}
```

En la ranura de efecto elige **Plugin** y escribe el nombre del preset (sin `.json`). Todos
los campos son opcionales. Los plugins FFGL/VST con código nativo siguen fuera de alcance.

---

## 9. Guardar y abrir

- **Guardar** (`Ctrl+S`): guarda el proyecto actual.
- **Guardar como** (`Ctrl+Mayús+S`): elige ruta y nombre.
- **Abrir** (`Ctrl+O`): carga un `.osvj`.
- **Nuevo** (`Ctrl+N`): vuelve a la demo.
- **Autosave:** se guarda solo al cambiar el proyecto; si el programa se cierra, al volver
  se recupera la última sesión.

Los proyectos son ficheros JSON legibles con extensión `.osvj`. Las rutas de medios se
guardan tal cual: si mueves un fichero de sitio, vuelve a importarlo o usa una ruta estable.

La resolución de trabajo, los FPS objetivo y la configuración de control se guardan aparte,
en `settings.json`, y se recuperan al abrir el programa.

---

## 10. Vídeo, audio y ffmpeg

El paquete incluye `ffmpeg/ffmpeg.exe`. OSVJ lo busca en este orden:

1. Variable `OSVJ_FFMPEG`.
2. `ffmpeg.exe` junto al ejecutable, en `ffmpeg/` o en `bin/`.
3. `ffmpeg/ffmpeg.exe` en la carpeta de datos.
4. `ffmpeg.exe` en el `PATH`.

La barra de estado indica `vídeo listo` o `sin ffmpeg`. El vídeo se decodifica en streaming y
respeta la velocidad y el bucle del clip.

### Convertir a DXV3 (recomendado para directo)

DXV3 es el códec que usan las mesas VJ: el vídeo ocupa más en disco, pero se decodifica muy
rápido y libera la CPU para mezclar más capas sin bajar de FPS. OSVJ incluye su propio
convertidor y su propio reproductor DXV3, no necesitas comprar nada:

1. **Automático:** al importar cualquier vídeo (MP4, MOV, ProRes, H.264…), OSVJ lo convierte a
   DXV3 en segundo plano y reapunta la biblioteca y los clips al `.mov` convertido. No tienes
   que hacer nada; la barra de estado y **`F2` → Ajustes** muestran el progreso y la cola.
2. **Manual:** en **`F2` → Ajustes → Convertidor DXV3**, elige los FPS de salida (30, 60 o 90),
   la **altura objetivo** (0 = tamaño original) y marca **Conservar alfa (DXT5)** solo si el
   vídeo tiene transparencia real (por ejemplo, animaciones con fondo transparente).
3. Pulsa **Elegir vídeo…** y selecciona el archivo. La conversión ocurre en segundo plano con
   progreso y botón **Cancelar**; puedes seguir trabajando. El `.mov` manual se guarda junto al
   original con el sufijo `_dxv3`.
4. Al terminar, el `.mov` manual se añade solo a la biblioteca y queda seleccionado: pulsa
   «Usar aquí» o haz clic en la miniatura para colocarlo en la celda activa.

Los DXV3 se reproducen **sin `ffmpeg`**: OSVJ lee el `.mov`, decodifica los bloques DXT y los
sube a la GPU como textura comprimida (BC1/BC3), sin pasar por RGBA. Eso es lo que elimina el
pico de CPU con vídeos arbitrarios. Si la tarjeta no soporta texturas comprimidas, la app
descomprime a RGBA automáticamente y sigue funcionando.

En la línea de comandos también está disponible:
`OSVJ.exe --convert-dxv entrada.mp4 salida.mov --fps 60` (y `--dxt5` para alfa).

El audio (MP3, WAV, FLAC, OGG, M4A) se reproduce en paralelo con la composición: suena
mientras el transporte está en marcha, sigue el volumen y el crossfader de su capa y se
detiene al disparar otro clip en esa capa. La barra de estado muestra cuántas pistas suenan.

---

## 11. Rendimiento

- La resolución de trabajo se cambia en **Ajustes**: 640×360, 960×540, 1280×720 o
  1600×900. La previsualización se escala en la GPU a la ventana.
- La composición se hace en la **GPU** (`wgpu`): un shader mezcla las capas con los mismos
  13 modos, opacidad y transformación que la referencia de CPU, y el resultado se presenta
  directamente en la ventana y en las salidas. La CPU queda para decodificar vídeo y para
  grabar o mapear salidas, que necesitan el píxel en memoria.
- El compositor evita recomponer si nada cambia. Si la GPU no está disponible, la app sigue
  funcionando con la ruta de CPU multihilo (`rayon`); no se queda en negro.
- El mayor ahorro de CPU viene del **códec**: importa tus vídeos y deja que OSVJ los convierta a
  **DXV3** (apartado 10). Un DXV3 se decodifica en la GPU como textura comprimida, sin pasar por
  la CPU; un H.264 o un ProRes se decodifican en software y saturan antes. Para directo con
  muchas capas, DXV3 es la opción recomendada.
- La ventana, la previsualización y las salidas se presentan con la GPU a través de `wgpu`;
  la composición de capas también se hace en la GPU. Solo los formatos que no son DXV3 usan
  `ffmpeg` (software); por eso importa el códec de origen.
- El contador de FPS está arriba a la derecha y sobre la previsualización. La barra de
  estado muestra **GPU** cuando la composición se está haciendo en la tarjeta gráfica.

---

## 12. Mezcla avanzada (v0.4)

- **Transición de clip:** en la capa seleccionada, ajusta «Duración» y la curva (lineal,
  suave, entrada o salida). Cada clip nuevo entra con ese fundido; 0 s equivale a corte seco.
- **LFO sincronizado:** elige destino (opacidad, escala, rotación, efecto 1 o efecto 2),
  forma de onda, periodo en beats, profundidad y desfase. La fase sigue el reloj musical.
- **Piloto automático:** el botón «Auto» de la barra superior dispara columnas cada N beats,
  en orden o al azar. La tecla `A` lo activa y desactiva.
- **Apagón:** el botón «Negro» (tecla `B`) deja la salida en negro sin detener los clips.
- **Modos de mezcla:** 13 modos disponibles en el desplegable «Mezcla» de cada capa.
- **Efectos nuevos:** caleidoscopio, separación RGB, bordes y espejo.
- **MIDI learn:** en **Ajustes → MIDI learn**, pulsa «Aprender» junto al parámetro y mueve
  el control. La asociación se guarda entre sesiones y sustituye al mapa fijo para ese CC.

---

## 13. Atajos

| Tecla | Acción |
| --- | --- |
| `Espacio` | Reproducir / pausar el reloj |
| `1`–`8` | Disparar la columna completa |
| `A` | Activar / desactivar el piloto automático |
| `B` | Apagón de salida sin detener clips |
| `Esc` | Cerrar ventanas y detener todas las capas |
| `R` | Empezar / terminar la grabación |
| `H` o `F1` | Ayuda rápida |
| `F2` | Ajustes y control |
| `F3` | Alternar Composición / Salida y mapeo |
| `Ctrl+S` | Guardar |
| `Ctrl+Mayús+S` | Guardar como… |
| `Ctrl+O` | Abrir proyecto |
| `Ctrl+N` | Nueva demo |
| `Ctrl+1`…`Ctrl+4` | Cambiar de espacio (Clásico, Mezclador, Pestañas, Libre), fuera de la edición de texto |
| `F11` | Pantalla completa de la ventana principal |
| `F` (ventana de salida) | Pantalla completa de esa salida |
| `Esc` (ventana de salida) | Salir de pantalla completa |

---

## 14. Alcance y cambios por versión

Incluido: mezcla de 4 capas, 8 columnas, efectos, crossfader, transporte BPM con
cuantización, imagen/GIF/secuencia/vídeo, audio sincronizado con el transporte, generadores
(con espectro reactivo), inspector de clip con velocidad y bucle, salidas múltiples con cortes,
soft edge y corrección de perspectiva, **cortes con forma rectangular, elíptica o de esquinas
redondeadas para pantallas LED**, **selector de monitor por salida**, **pestaña Preview / En
vivo con ventana independiente**, **convertidor DXV3 integrado**, máscaras de capa,
transiciones con curva, LFO al BPM, piloto automático, apagón, 13 modos de mezcla, efectos
nuevos, MIDI learn, control MIDI/OSC/DMX, grabación MP4, plugins declarativos, guardado,
autosave y preferencias persistentes.

Cambios de comportamiento de la v0.5: al abrir el programa **no se reproduce nada**
automáticamente (tú disparas el primer clip). En la rejilla, el **thumbnail lanza** el clip y
la **franja del nombre solo selecciona** para previsualizar, como en Resolume.

Cambios de la v0.6, pensados para que el directo no se atragante:

- **Vídeo más ligero:** no se duplican fotogramas ni se amplía en CPU; la cola se queda solo
  con el último fotograma y los buffers se reutilizan. Al disparar un clip ya no se bloquea la
  interfaz esperando a ffmpeg.
- **DXV3 automático y visible:** los vídeos que no son DXV3 se convierten solos cuando el reloj
  está parado y no se está grabando. La conversión se reanuda al parar. Puedes lanzarla a mano
  con **Ajustes → Optimizar el seleccionado**.
- **720p por defecto** en la conversión: la mitad de CPU y disco que 1080p, sin diferencia
  visible en un lienzo de 1600×900. Se cambia en Ajustes.
- **Medidor honesto:** la barra inferior muestra `FPS UI`, `VÍDEO` y los `descartes`. Cada capa
  indica `DXV·GPU` o `ffmpeg·CPU`. Si el contador de vídeo baja de 24, reduce capas o resolución.

Cambios de la v0.7, pensados para trabajar más cómodo en directo:

- **Cuatro espacios persistibles** (Clásico, Mezclador, Pestañas y Libre con bloques flotantes
  movibles y redimensionables), conmutables desde la barra superior y con `Ctrl+1`…`Ctrl+4`.
- **Paneles plegables y redimensionables** (Navegador, Rejilla, Capas y Pie/Recursos) con
  tamaños y estado recordados; Ajustes, Ayuda y Detalles se abren como ventanas.
- **Navegador de carpetas** con raíces del equipo, migas, atrás/adelante/arriba, filtro,
  escaneo y miniaturas en segundo plano, y búsqueda global en Equipo.
- **Preview en vivo** de la última selección, que se detiene en Salida, al cerrar Monitores o
  sin selección.
- **Arrastrar y soltar** del navegador/biblioteca/generadores a una celda concreta sin
  dispararla, arrastre entre celdas para intercambiar, y ficheros externos que se colocan en
  la celda soltada o se importan fuera de la rejilla.

Fuera de alcance: NDI (SDK propietario), plugins con código nativo (FFGL/VST) y
compatibilidad con formatos de terceros.

---

## 15. Problemas frecuentes

| Síntoma | Qué probar |
| --- | --- |
| No se ve nada en la composición | Dispara una celda o pulsa una tecla `1`–`8`; revisa que la capa sea visible. |
| El vídeo no carga | Comprueba que existe `ffmpeg/ffmpeg.exe`; usa **Ajustes → Abrir carpeta de datos** para ver logs. |
| Un audio no suena | Comprueba el volumen de la capa y del maestro, y que el transporte esté en marcha (Espacio). |
| El mando MIDI no responde | Pulsa **Actualizar** tras conectarlo y revisa «Último MIDI». |
| OSC no cambia nada | Comprueba el puerto y que el servidor esté «escuchando»; revisa «Último OSC». |
| No llega DMX | Revisa IP, universo y que el receptor escuche en el 6454. |
| La grabación no crea MP4 | Comprueba `ffmpeg/ffmpeg.exe` y la carpeta de grabaciones. |
| Va lento | Convierte los vídeos a **DXV3** (Ajustes → Convertidor DXV3), baja la resolución de trabajo o desactiva desenfoques. |
| El convertidor DXV3 falla | Comprueba que existe `ffmpeg/ffmpeg.exe` y que el vídeo de origen se puede abrir; mira la barra de estado para el mensaje exacto. |
| SmartScreen bloquea el .exe | **Más información → Ejecutar de todas formas**. |
| La ventana de salida no aparece | Pulsa **Abrir ventana** en la pestaña Salida y revisa la barra de tareas. |
| He perdido el proyecto | Busca `autosave.osvj` en la carpeta de datos (Ajustes → Abrir carpeta de datos). |

Los logs y el autosave están en la carpeta de datos del usuario, accesible desde
**Ajustes → Abrir carpeta de datos**.
