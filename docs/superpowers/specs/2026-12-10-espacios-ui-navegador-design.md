# Espacios de trabajo, navegador de carpetas y arrastrar-y-soltar — Diseño

**Fecha:** 2026-12-10
**Versión objetivo:** 0.7.0
**Estado:** pendiente de aprobación

## 1. Intención y por qué

La v0.6 arregló el rendimiento del vídeo, pero la interfaz se quedó con una sola
distribución fija: navegador plano a la izquierda, franja de capas arriba,
rejilla abajo y preview estático. En una sesión real eso obliga a saltar entre
zonas, el navegador no sirve para encontrar material que aún no está importado y
el monitor de preview no muestra movimiento.

El objetivo es que OSVJ se pueda adaptar a tres formas de trabajar distintas y a
una cuarta libre, sin perder el flujo de VJ: elegir un clip, verlo, arrastrarlo a
la capa y celda exactas y dispararlo.

## 2. Objetivos

- Cuatro **espacios elegibles** y persistentes:
  1. **Clásico:** navegador izquierda, monitores centro, rejilla y capas abajo.
  2. **Mezclador:** navegador izquierda, capas en columna derecha, rejilla abajo.
  3. **Pestañas:** monitores grandes; rejilla, capas y recursos en pestañas abajo.
  4. **Libre:** cada bloque es una ventana movible y redimensionable, con posición
     y tamaño recordados.
- Paneles y ventanas **colapsables/minimizables**: navegador, rejilla, capas,
  pie de recursos, Ajustes, Ayuda y Detalles.
- **Navegador de sistema**: unidades y carpetas reales, migas de pan, atrás/adelante/
  arriba, filtro y **thumbnails de la carpeta actual**.
- **Preview en vivo** del clip o archivo seleccionado, no una miniatura fija.
- **Arrastrar y soltar** desde el navegador a una celda concreta de la rejilla
  (capa × columna), y entre celdas para mover clips.
- Revisión y corrección de los bugs detectados en el camino.

## 3. No objetivos

- NDI y plugins nativos FFGL/VST siguen fuera.
- No se editan, borran ni renombran archivos desde el navegador.
- No hay docking multipantalla ni ventanas fuera de la aplicación.
- No hay preview con audio; el preview es solo imagen.
- No se promete explorar unidades de red o CDs sin montar.

## 4. Restricciones

- Marca `OpenSource VJ` / `OSVJ`, extensión `.osvj`, interfaz y documentación en español.
- Windows x64, doble clic, sin instalación; `ffmpeg` dentro de `dist\ffmpeg`.
- Nada se reproduce solo al arrancar.
- GPU primero; CPU como respaldo.
- El autodiagnóstico `--selftest` debe seguir funcionando.
- Sin ventanas de consola al convertir ni al generar miniaturas.
- El navegador y las miniaturas no pueden bloquear el hilo de UI.

## 5. Enfoques considerados

1. **Cuatro layouts propios + ventanas flotantes para el Libre (elegido).**
   A/B/C usan paneles de egui; D usa ventanas movibles. Reutiliza todo el código
   actual, es predecible y barato de mantener.
2. **Motor de docking genérico (árbol de paneles).** Máxima flexibilidad, pero
   mucho código nuevo, estados difíciles de probar y riesgo de romper atajos,
   tamaños y rendimiento.
3. **Los cuatro layouts como ventanas flotantes.** Uniforme, pero A/B/C pierden
   el comportamiento de paneles fijos (redimensionado, bordes, foco) y se vuelven
   más frágiles.

Se elige el enfoque 1. El espacio Libre no pretende ser un docking completo:
es una mesa de bloques que se mueven y se guardan.

## 6. Modelo de espacios

```rust
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Workspace {
    #[default]
    Classic,   // Clásico
    Mixer,     // Mezclador
    Tabs,      // Pestañas
    Free,      // Libre
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Block {
    Browser,
    Monitors,
    Grid,
    Layers,
    Footer,
}
```

- La barra superior muestra cuatro botones segmentados: `Clásico · Mezclador ·
  Pestañas · Libre`, con atajos `Ctrl+1..4`.
- El espacio activo y el estado de cada espacio se guardan en `settings.json`.
- Cada espacio tiene su propia visibilidad de bloques:
  `show_browser`, `show_grid`, `show_layers`, `show_footer`.
- El espacio Libre guarda además, por bloque, `open`, `pos` y `size`.
- Botón **Restablecer disposición** en Libre y **Mosaico** para recolocar todos
  los bloques sin solaparse.

### 6.1 Clásico

```
[ barra superior compacta ]
[ navegador │ monitores (Composición / Preview / Salida) ]
[ rejilla de clips (colapsable)                          ]
[ franja de capas (colapsable, abajo)                    ]
[ pie: estado + recursos (colapsable)                    ]
```

- La franja de capas pasa del panel superior al inferior, como pidió el usuario.
- Orden de apilado inferior: pie → capas → rejilla → centro.
- Navegador y rejilla conservan su tamaño redimensionable.
- El bloque de monitores conserva las pestañas actuales
  (**Composición / Preview / Salida**). En Composición se ven en paralelo los tres
  monitores: composición, preview del clip y salida en vivo. La barra de acciones
  que hoy vive encima de los monitores (Auto, Negro, Parar todo, Detalles,
  Pantalla completa y salida seleccionada) se mantiene justo encima de ellos.
- La pestaña **Salida**, las ventanas de salida abiertas o la grabación fuerzan composición
  en CPU con cortes y mapeo. La composición en vivo del espacio Clásico es la textura GPU,
  sin coste extra de CPU.

### 6.2 Mezclador

```
[ barra superior ]
[ navegador │ monitores │ capas (columna derecha) ]
[ rejilla abajo                                  ]
[ pie                                            ]
```

- Las capas se dibujan como tarjetas verticales a ancho completo del panel.
- La rejilla sigue abajo para disparar sin cambiar de zona.

### 6.3 Pestañas

```
[ barra superior ]
[ navegador │ monitores ]
[ Rejilla | Capas | Recursos   (una sola zona inferior) ]
[ pie ]
```

- Una única zona inferior con pestañas; se recuerda la última abierta.
- Recursos deja de ocupar una franja fija y pasa a ser una pestaña.

### 6.4 Libre

- Fondo de trabajo vacío sobre el que flotan cinco bloques:
  **Navegador, Monitores, Rejilla, Capas y Recursos**.
- Cada bloque es una ventana con barra de título: arrastrar para mover,
  esquina para redimensionar, botón para plegar y botón para cerrar.
- El menú **Bloques** de la barra superior permite volver a abrir los cerrados.
- Posición y tamaño se guardan por bloque; nunca se abren fuera de la pantalla.
- **Mosaico** coloca navegador a la izquierda, monitores arriba a la derecha,
  rejilla abajo a la derecha, capas debajo de la rejilla y recursos en un bloque
  aparte. No hay pestañas agrupadas: cada bloque es independiente.
- El pie no es un bloque: se muestra como chip flotante discreto con CPU/RAM/FPS.

## 7. Barra superior

Se compacta para devolver espacio a la imagen:

- Fila 1: marca, nombre del proyecto, menú **Proyecto** (Nuevo, Abrir, Guardar,
  Guardar como), espacio activo, chip de FPS UI, Ajustes, Ayuda.
- Fila 2: Reproducir/Pausa, Detener reloj, lámpara de beat, BPM, TAP, cuantización,
  compás, maestro, crossfader, Grabar, Salida externa.
- Los botones secundarios pasan a menús; se mantienen visibles los de directo.
- La barra se puede **plegar** a una sola fila con un botón; el estado se guarda.

## 8. Navegador de sistema

El panel izquierdo pasa a tener tres pestañas: **Equipo**, **Biblioteca** y
**Generadores**.

### 8.1 Equipo

- Fila de raíces: **Este equipo** (unidades A–Z montadas) y accesos rápidos
  (Inicio, Escritorio, Documentos, Descargas, Imágenes, Vídeos, Música).
- Barra de navegación: atrás, adelante, arriba, migas de pan pulsables y filtro.
- Lista tipo tarjetas con thumbnail de cada medio y carpeta de la carpeta actual.
- Solo se listan carpetas y archivos de medios reconocidos (imagen, vídeo, audio,
  secuencia). Se ordenan carpetas primero y luego por nombre.
- **Las carpetas siempre navegan.** Una secuencia es una carpeta de imágenes: se
  importa con el botón **Carpeta** existente, no se detecta sola ni se convierte
  en tarjeta arrastrable. Así el navegador no confunde navegación con importación.
- Un clic selecciona y actualiza el preview; doble clic en carpeta navega; doble
  clic en medio lo importa a la biblioteca y lo deja seleccionado.
- Botón **Usar aquí** para colocarlo en la celda activa.
- **Arrastrar** una tarjeta la convierte en origen de arrastre.
- Se conserva **Buscar en el equipo** como modo plegable dentro de Equipo: al
  escribir una consulta, la lista muestra los resultados del buscador global en
  lugar del contenido de la carpeta. El modo se cancela al borrar la consulta.
- La lectura de carpetas corre en segundo plano con cancelación y debounce; se
  muestran como máximo 500 entradas y un aviso si hay más.
- La carpeta actual se recuerda entre sesiones; si ya no existe, se cae a Inicio.

### 8.2 Miniaturas de carpeta

- Imágenes y secuencias: se decodifican con `media_library::thumbnail`.
- Vídeos: un `ffmpeg` oculto y a prioridad baja extrae **un** fotograma
  (`-ss 1`, `-frames:v 1`, escala a 192×108) y se cachea por ruta + tamaño + fecha.
- Un solo trabajo de miniatura a la vez, en un hilo propio, con cola y cancelación
  al cambiar de carpeta. Los fallos se recuerdan para no reintentarlos en bucle.
- Caché en memoria de 400 miniaturas; al cambiar de carpeta se liberan las texturas
  que ya no se ven.

### 8.3 Biblioteca

- Conserva la lista actual de medios importados, el filtro y las miniaturas.
- Cada elemento es también origen de arrastre.
- El **inspector del clip de la celda seleccionada** se mantiene aquí, como
  sección plegable, para no perder velocidad/booleano.
- Se elimina la duplicación al importar la misma ruta dos veces.

### 8.4 Generadores

- Sin cambios funcionales; se integra en la misma zona.

## 9. Preview en vivo

- `MediaBank` gana un `PreviewRuntime` independiente de las capas:
  - tamaño 480×270, bucle, velocidad 1, sin audio;
  - un solo stream a la vez;
  - se reinicia solo si cambia el origen;
  - se drena igual que las capas: solo el último fotograma.
- Origen del preview: **la última selección del usuario**.
  - Al hacer clic en un archivo del navegador, el preview pasa a ese archivo.
  - Al hacer clic en una celda de la rejilla, el preview pasa a ese clip.
  - La celda seleccionada se conserva como destino de **Usar aquí** aunque el
    preview esté mostrando un archivo del navegador; solo cambia qué se ve.
  - Seleccionar una carpeta cancela el preview.
- Si ese clip ya está activo en su capa, se reutiliza el fotograma de la capa y no
  se abre un segundo decodificador.
- Imágenes y GIF muestran su miniatura; el vídeo muestra movimiento.
- El stream se detiene al cambiar a la pestaña **Salida**, al plegar/cerrar el
  bloque de monitores o al quedarse sin selección.
- El monitor muestra el nombre y la etiqueta `DXV·GPU` o `ffmpeg·CPU`.

## 10. Arrastrar y soltar

```rust
#[derive(Clone)]
enum DndPayload {
    Browser(MediaSource),
    GridClip { layer: usize, column: usize },
}
```

- **Navegador → rejilla:** al soltar sobre una celda `(capa, columna)` se importa
  el medio si hace falta, se añade a la biblioteca y se coloca en esa celda. No se
  dispara solo: el usuario pulsa el thumbnail cuando quiere.
- **Celda → celda:** mueve el clip; si el destino está ocupado, intercambia.
- **Resaltado:** la celda bajo el puntero se ilumina y el cursor muestra el nombre.
- **Archivos externos (Explorer):** si se sueltan sobre una celda, se colocan en
  esa celda; si se sueltan en cualquier otro punto, solo se importan a la
  biblioteca y se seleccionan, sin sobrescribir una celda por accidente.
- Si el medio se está convirtiendo a DXV3, la celda muestra `convirtiendo…` hasta que
  la referencia se sustituye.

## 11. Corrección de bugs incluida

1. **Ventana de consola al convertir:** todos los `ffmpeg` de `crates/dxv`
   (sondeo, conversión y verificación) usan `CREATE_NO_WINDOW` y prioridad
   `BELOW_NORMAL_PRIORITY_CLASS`.
2. **CPU alta al convertir:** se mantiene el límite a la mitad de los hilos y se
   añade prioridad baja; la conversión sigue pausada durante el directo.
3. **Preview estático:** se sustituye por el stream de la sección 9.
4. **Capas incómodas:** se mueven abajo en el espacio Clásico y a la derecha en
   Mezclador.
5. **Navegador plano:** se sustituye por navegación real de carpetas.
6. **Paneles rígidos:** todos los bloques se pueden plegar o cerrar.
7. **Importaciones duplicadas:** misma ruta no se añade dos veces.
8. **Fugas de hilos:** preview, escaneo de carpetas y miniaturas se cancelan al
   cambiar de contexto o cerrar.
9. **Ajustes incompatibles:** los campos nuevos tienen `serde(default)` para leer
   settings antiguos sin perder nada.
10. **Ventanas fuera de pantalla:** el espacio Libre valida posiciones contra el
    área visible al restaurar.
11. **Layouts con ventana pequeña:** tamaños mínimos y sin pánicos con 0 capas,
    0 medios o 0 monitores.
12. **Regresión del selftest:** se ejecuta tras cada cambio de UI.

## 12. Persistencia

`settings.json` añade, con valores por defecto:

```json
{
  "workspace": "classic",
  "top_bar_collapsed": false,
  "browser_last_dir": "C:\\Users\\...\\Videos",
  "workspaces": {
    "classic": {
      "browser": true, "grid": true, "layers": true, "footer": true,
      "browser_w": 286.0, "grid_h": 300.0, "layers_h": 146.0,
      "browser_tab": "equipo", "bottom_tab": "grid"
    },
    "mixer": {
      "browser": true, "grid": true, "layers": true, "footer": true,
      "browser_w": 286.0, "grid_h": 300.0, "layers_w": 320.0,
      "browser_tab": "equipo", "bottom_tab": "grid"
    },
    "tabs": {
      "browser": true, "grid": true, "layers": true, "footer": true,
      "browser_w": 286.0, "dock_h": 300.0,
      "browser_tab": "equipo", "bottom_tab": "grid"
    }
  },
  "free_blocks": [
    { "block": "browser",  "open": true, "x": 12.0, "y": 96.0, "w": 300.0, "h": 520.0 },
    { "block": "monitors", "open": true, "x": 324.0, "y": 96.0, "w": 900.0, "h": 420.0 }
  ]
}
```

- Se guarda al cambiar de espacio, al mover un bloque y al cerrar la aplicación.
- Si falta un bloque en Libre, se usa la disposición en mosaico.

## 13. Estructura de código prevista

- `crates/app-shell/src/workspace.rs` (nuevo): `Workspace`, `Block`,
  `WorkspaceState`, persistencia y mosaico.
- `crates/app-shell/src/fs_browser.rs` (nuevo): escaneo de carpetas, raíces,
  historial, miniaturas y arrastre.
- `crates/app-shell/src/ui.rs`: barra superior, selector de espacio, despacho de
  layouts y paneles A/B/C.
- `crates/app-shell/src/ui/free.rs` (nuevo): bloques flotantes del espacio Libre.
- `crates/app-shell/src/ui/browser.rs` (nuevo): pestañas Equipo/Biblioteca/Generadores.
- `crates/app-shell/src/ui/live.rs`: preview en vivo.
- `crates/app-shell/src/ui/grid.rs`: destinos de arrastre y resaltado.
- `crates/app-shell/src/media_cache.rs`: `PreviewRuntime`.
- `crates/dxv/src/lib.rs`: procesos ocultos y prioridad baja.

## 14. Pruebas y criterios de aceptación

- `cargo fmt`, `clippy -D warnings`, tests de todo el workspace.
- Tests nuevos:
  - serialización/deserialización de espacios y valores por defecto;
  - validación de posiciones del espacio Libre;
  - orden y filtrado de entradas del navegador;
  - asignación de un `DndPayload` a una celda e intercambio;
  - preview: no reinicia si el origen no cambia, se detiene al quedar vacío.
- `--selftest` con código 0 y paquete `OSVJ-0.7-win64.zip` verificado en limpio.
- Manual: abrir una carpeta con vídeos, ver miniaturas, arrastrar uno a una celda,
  verlo en preview, dispararlo, cambiar entre los cuatro espacios y reiniciar para
  comprobar que se recuerda todo.
- Sin ventanas de consola en todo el recorrido.
- CPU estable durante la conversión (prioridad baja) y preview fluido.

## 15. Lo que queda a criterio del constructor

- Tamaños exactos de paneles, espaciados y colores dentro del tema actual.
- Textos de ayuda y tooltips concretos.
- Si el mosaico del espacio Libre usa dos o tres columnas.
- Orden interno de los accesos rápidos del navegador.
- Estrategia de caché de miniaturas (LRU simple en memoria).

## 16. Decisiones de la revisión independiente

1. **Monitores:** el bloque conserva las pestañas actuales (Composición, Preview,
   Salida). Composición muestra los tres monitores en paralelo. La barra Auto /
   Negro / Parar todo / Detalles / Pantalla completa se queda encima.
2. **Salida y CPU:** el monitor en vivo es la textura GPU. La pestaña Salida, una
   ventana externa abierta o una grabación sí generan el lienzo mapeado en CPU; no
   hay coste de CPU permanente por tener el espacio Clásico abierto.
3. **Buscador global e inspector:** se conservan. El buscador vive como modo
   plegable en Equipo; el inspector del clip, como sección plegable en Biblioteca.
4. **Secuencias:** una carpeta siempre navega. Las secuencias se importan con el
   botón Carpeta existente; no se detectan solas ni se arrastran como tarjeta.
5. **Preview:** muestra la última selección del usuario (archivo o celda). La celda
   seleccionada se conserva como destino de Usar aquí; seleccionar carpeta limpia
   el preview.
6. **Espacio Libre:** los cinco bloques son independientes; Mosaico los coloca sin
   agrupar capas y recursos en pestañas.
7. **Arrastre externo:** si se suelta sobre una celda, va a esa celda; en otro
   punto solo importa a la biblioteca y selecciona.
8. **Memoria de diseño:** se guardan tamaño de paneles, estados plegados, pestaña
   del navegador, pestaña inferior de Pestañas y disposición Libre.

