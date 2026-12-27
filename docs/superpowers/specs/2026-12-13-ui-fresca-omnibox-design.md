# UI fresca: omnibox, popups y componentes responsivos — Diseño

**Fecha:** 2026-12-13
**Versión objetivo:** 0.8.0
**Estado:** pendiente de aprobación

## 1. Intención y por qué

La v0.7 dejó una interfaz funcional y completa, pero todavía se siente como un
panel de herramientas: el navegador ocupa una columna fija, los menús y secciones
crecen dentro de los cuadros empujando el contenido, las celdas usan tamaños
fijos con topes y el lenguaje visual es el de egui oscuro con acento naranja.

En una sesión real eso se nota en tres momentos:

- Para encontrar material hay que bajar por carpetas; no existe una forma
  directa de escribir un nombre y ver resultados de todos los discos.
- Al achicar un panel, una ventana o una celda, el contenido no se recompone:
  se recorta, se sale o queda desproporcionado.
- Los desplegables (unidades, búsqueda, inspector) abren dentro del cuadro y
  mueven el layout, en vez de flotar sobre él como un menú moderno.

El objetivo es que OSVJ se sienta más fresco y directo sin cambiar el modelo de
trabajo VJ ya validado en 0.7: elegir, ver, arrastrar y disparar.

## 2. Objetivos

1. **Omnibox de medios** en la barra superior, tipo buscador clásico:
   - Se enfoca con `Ctrl+K` o `Ctrl+F`.
   - Al escribir, despliega un **popup flotante** con:
     - **Equipo:** unidades conectadas y accesos rápidos (Inicio, Escritorio,
       Documentos, Descargas, Imágenes, Vídeos, Música).
     - **Recientes:** últimas carpetas visitadas (máximo 8, sin duplicados).
     - **Resultados:** coincidencias con miniatura, nombre, tipo y ruta corta.
   - Alcance conmutable: **Esta carpeta** (filtro instantáneo del navegador) o
     **Todo el equipo** (búsqueda en segundo plano existente).
   - Navegación con teclado: `↑`/`↓` para resaltar, `Enter` para abrir carpeta o
     importar medio, `Esc` para cerrar, `Tab` para cambiar de alcance.
   - Arrastrar un resultado directamente a una celda de la rejilla.
2. **Popups reales para menús y selectores transitorios.** Todo lo que hoy se
   despliega dentro de un cuadro y empuja el contenido pasa a flotar anclado a su
   disparador: unidades, búsqueda, inspector de clip, selectores de pestaña,
   ajustes por secciones y menús contextuales. Los paneles permanentes siguen
   siendo paneles; lo transitorio es popup.
3. **Componentes responsivos de verdad**, en celdas y en paneles/ventanas:
   - La rejilla calcula métricas con el ancho y el alto disponibles, sin topes
     que fuercen recortes; si no cabe, hace scroll.
   - Las celdas tienen puntos de ruptura: nombre completo, nombre corto, sin
     franja de nombre y solo miniatura; tipografía y adornos escalan.
   - Las tarjetas del navegador pasan de 2 columnas a 1 según el ancho.
   - Cabeceras, pestañas, monitores, capas, ajustes y ventanas de Libre
     reaccionan al tamaño; el chip de pie se compacta.
4. **Lenguaje visual más fresco y cuidado**, manteniendo la identidad naranja:
   nueva escala tipográfica, superficies con profundidad sutil, bordes finos,
   radios coherentes, degradado de acento, pestañas con subrayado, estados vacíos
   y de carga, hover con transición corta.
5. **Compatibilidad total con 0.7:** mismos cuatro espacios, misma persistencia,
   mismos atajos de reproducción y disparo, mismo `--selftest`.

## 3. No objetivos

- No se cambia el motor de vídeo, GPU/CPU, conversión DXV, grabación ni salidas.
- No se añade docking multipantalla ni ventanas fuera de la aplicación.
- No se editan, borran ni renombran archivos desde el omnibox.
- No se implementa búsqueda por contenido, etiquetas ni metadatos: solo nombre
  y rutas de medios reconocidos.
- No se rediseña la marca ni se sustituye la iconografía existente.
- No se toca el formato `.osvj` ni la estructura del proyecto.

## 4. Restricciones

- Marca `OpenSource VJ` / `OSVJ`, extensión `.osvj`, interfaz y documentación en
  español.
- Windows x64, doble clic, sin instalación; `ffmpeg` dentro de `dist\ffmpeg`.
- Nada se reproduce solo al arrancar.
- El escaneo de discos, la búsqueda y las miniaturas no bloquean el hilo de UI.
- Los ajustes nuevos usan `serde(default)` para leer `settings.json` de 0.7 sin
  migración manual.
- Sin ventanas de consola.
- `--selftest` sigue informando `0.8.0`.

## 5. Enfoques considerados

1. **Evolución con carácter (elegido).** Se conservan los cuatro espacios y el
   modelo actual. Se añade el omnibox como capa de búsqueda, se convierten los
   desplegables en popups, se hacen responsivos los componentes y se pule el
   tema. Riesgo bajo, impacto alto y verificable por partes.
2. **Rediseño total.** Omnibox como centro de la aplicación, paleta flotante y
   paneles tipo dock en todos los espacios. Más ambicioso, pero cambia el modelo
   mental validado y multiplica el riesgo de regresión.
3. **Mínimo quirúrgico.** Un desplegable de unidades dentro del filtro actual y
   retoques de tamaño. Rápido, pero no resuelve la sensación de interfaz básica.

Se elige el enfoque 1. El usuario ya validó esta dirección.

## 6. Decisiones de diseño

- **D1. El omnibox es la vía principal; el panel lateral es opcional.** El panel
  Navegador sigue existiendo y conserva su estado por espacio, pero la barra
  superior ofrece el acceso directo a discos, recientes y búsqueda. En una
  instalación nueva el panel arranca **cerrado**; un `settings.json` de 0.7 que
  lo tenga abierto se respeta. No se elimina ninguna capacidad de 0.7.
- **D2. Lo transitorio flota; lo permanente ocupa layout.** Menús, unidades,
  resultados, inspector y selectores se dibujan con `egui::Popup`/`Area` anclados
  al disparador. Las secciones plegables que forman parte del contenido de un
  panel pueden seguir plegándose, pero no empujan el layout: su contenido aparece
  en un popup si es un selector o un menú.
- **D3. Responsive por rectángulo disponible, no por topes fijos.** Las métricas
  salen de `ui.available_width()`/`available_height()` y de funciones puras
  testeables; los topes se sustituyen por puntos de ruptura y scroll.
- **D4. El tema evoluciona, no se reemplaza.** Se conservan `BG`, `PANEL`,
  `CARD`, `ORANGE` y la jerarquía actual; se añaden tokens de superficie,
  separador, sombra y acento suave, y una escala tipográfica explícita.
- **D5. La búsqueda ya existe; se reutiliza.** «Todo el equipo» usa
  `MediaSearch` en segundo plano. «Esta carpeta» usa el filtro de `FsBrowser`,
  que es instantáneo. El omnibox no crea un segundo motor de búsqueda.
- **D6. Recientes en ajustes.** Se persiste una lista de hasta 8 carpetas
  recientes, sin duplicados y con la más nueva primero, actualizada al navegar.
- **D7. Versión 0.8.0.** Es una iteración de producto con cambios visibles y
  nuevos ajustes; no un parche de 0.7.

## 7. Lenguaje visual

### 7.1 Tokens

Se amplía `theme.rs` sin romper los nombres existentes:

| Token | Uso |
|---|---|
| `BG`, `PANEL`, `CARD`, `SUNKEN` | Se mantienen como base de profundidad. |
| `SURFACE_1`, `SURFACE_2` | Tarjetas elevadas y popups. |
| `HAIRLINE` | Bordes de 1 px de baja intensidad. |
| `ACCENT_SOFT` | Fondo de hover/selección suave. |
| `ACCENT_GRADIENT` | Degradado naranja→ámbar para botones primarios y foco. |
| `SHADOW` | Sombra suave de popups y ventanas. |
| `TEXT`, `TEXT_DIM`, `TEXT_FAINT` | Se conservan. |

La tipografía usa una escala nombrada (`DISPLAY`, `TITLE`, `BODY`, `LABEL`,
`CAPTION`, `MICRO`) en lugar de tamaños sueltos, para que el redimensionado
elija el nivel adecuado.

### 7.2 Superficies y movimiento

- Radios: 4 px en celdas, 6 px en tarjetas, 10 px en popups y ventanas.
- Bordes: 1 px `HAIRLINE`; el foco usa 1.5 px naranja.
- Popups con sombra suave y margen interno de 8–10 px.
- Hover con transición de 100–140 ms; sin animaciones que retrasen el disparo.
- Botón primario con degradado de acento; secundario con superficie y borde.
- Pestañas con subrayado naranja en la activa, no solo cambio de fondo.
- Estados vacíos con título, una línea de ayuda y una acción cuando aplique.

## 8. Omnibox

### 8.1 Ubicación y aspecto

- Caja centrada en la primera fila de la barra superior, ancho flexible entre
  220 y 520 px; en ventanas angostas se convierte en icono + campo corto.
- Placeholder: «Buscar medios o escribir una carpeta…».
- A la izquierda, icono de lupa; a la derecha, chip de alcance
  («Esta carpeta» / «Todo el equipo») y atajo `Ctrl+K`.
- Al enfocar, el borde pasa a naranja y se abre el popup.

### 8.2 Contenido del popup

Ancho 520 px (o el de la ventana menos márgenes), alto máximo 420 px, con scroll.

1. **Cabecera de alcance:** dos pastillas, «Esta carpeta» y «Todo el equipo».
2. **Sin consulta:**
   - **Equipo:** lista de unidades y accesos rápidos, con icono, etiqueta y ruta.
   - **Recientes:** hasta 8 carpetas, con opción «Vaciar recientes».
3. **Con consulta:**
   - **Resultados** en lista compacta: miniatura 16:9 de 56×32, nombre, tipo y
     ruta padre; coincidencia resaltada.
   - Carpetas primero, luego medios; orden por relevancia simple (prefijo,
     contiene, ruta) y después alfabético.
   - Estados: «Buscando…» con spinner, «Sin resultados», error legible.
   - Si el alcance es «Esta carpeta», los resultados salen al instante del
     filtro actual y se indica la carpeta.
4. **Pie:** «Enter abre o importa · arrastra a una celda · Esc cierra».

### 8.3 Interacción

- `Ctrl+K`/`Ctrl+F`: abre y enfoca; si ya está abierto, selecciona el texto.
- `↑`/`↓`: mueve el resaltado; el ratón también resalta.
- `Enter`: carpeta → navega y cierra; medio → importa a la biblioteca y cierra.
- `Ctrl+Enter`: importa el medio y lo asigna a la celda activa si la hay.
- `Tab`: alterna alcance.
- `Esc`: cierra sin limpiar la consulta; un segundo `Esc` la limpia.
- Arrastrar un resultado usa el mismo `DndPayload::Browser` de 0.7, por lo que
  soltar en una celda funciona sin código nuevo de destino.
- Clic fuera o cambio de espacio cierra el popup.

### 8.4 Persistencia

- `search_scope` (`folder` / `equipment`) se guarda en `settings.json`.
- `browser_recent` guarda hasta 8 rutas; se actualiza en `remember_dir`.
- El popup no se persiste abierto: al arrancar siempre está cerrado.

## 9. Popups

### 9.1 Regla

Un menú, selector o inspector **transitorio** se dibuja en una superficie
flotante anclada a su disparador. No reserva espacio ni desplaza el contenido.
Un panel permanente (navegador, rejilla, capas, monitores, recursos) sigue siendo
un panel.

### 9.2 Inventario

| Elemento actual | Comportamiento nuevo |
|---|---|
| Unidades y accesos del navegador | Popup del omnibox y popup «Equipo» del panel. |
| «Buscar en el equipo» (`CollapsingHeader`) | Se elimina del panel; la búsqueda vive en el omnibox. |
| Inspector de clip de la celda | Popup anclado a la tarjeta/celda seleccionada. |
| Selector de pestañas del navegador | Sigue como pestañas visibles; si el panel es angosto, popup «⋯». |
| Menús Archivo/Paneles | Ya son popups; se reestilizan con el nuevo `popup_frame`. |
| Ajustes y Ayuda | Ventanas flotantes; sus secciones largas pasan a pestañas o popups internos. |
| Context menús de celdas y tarjetas | Se mantienen; usan el mismo estilo. |

### 9.3 Comportamiento

- Cierre con `Esc`, clic fuera o selección.
- Un solo popup de navegación abierto a la vez.
- Foco de teclado atrapado mientras está abierto; al cerrar vuelve al disparador.
- Sin parpadeo: el popup se dimensiona en el primer fotograma con
  `sizing_pass`/ancho fijo, no en dos pasos visibles.

## 10. Responsive

### 10.1 Rejilla de clips

Función pura `grid_metrics(available: Vec2, columns: usize) -> GridMetrics` con:

- `cell_w` calculado del ancho, sin mínimo que desborde; mínimo real 40 px.
- `cell_h` proporcional 16:9, con altura mínima 26 px y máxima 96 px.
- `label_w`: 80 px normal, 56 px compacto, 44 px mínimo; el rótulo «COLUMNAS»
  desaparece por debajo de 560 px de ancho.
- Puntos de ruptura de celda:
  - `>= 104 px`: miniatura + franja de nombre de una línea.
  - `72–104 px`: franja de nombre más fina y tipografía 8.5.
  - `52–72 px`: sin franja; nombre solo en tooltip; indicador de activo.
  - `< 52 px`: solo miniatura, borde de estado y punto de cola.
- Si el alto disponible no alcanza para todas las filas, la rejilla hace scroll
  vertical; las cabeceras de columna quedan fijas arriba.
- Los `cell_rects` se registran solo para celdas realmente visibles, corrigiendo
  el menor diferido de filas recortadas.

### 10.2 Paneles y ventanas

- Navegador: tarjetas 2→1 columna; miniaturas con altura relativa; migas y
  botones se envuelven; el destino «Usar aquí» se compacta a icono.
- Monitores: pestañas Composición/Preview/Salida se reducen a iconos si no caben;
  el área de vídeo usa `fit_rect` y mantiene proporción.
- Capas: la tarjeta pasa a modo compacto; nombre y controles se ocultan por
  prioridad, nunca se solapan.
- Recursos: barras y textos se apilan en dos líneas si el ancho es menor a 520.
- Ajustes/Ayuda: contenido con scroll y ancho máximo; sin desbordes.
- Libre: `min_size` baja a 200×70; la barra de título elide; el contenido usa
  breakpoints; el chip del pie se compacta a CPU/RAM/FPS abreviados y deja de
  absorber clics fuera de su superficie.
- Regla de oro: ningún texto se corta a mitad de glifo ni se sale del rect; se
  elide con `…` o se oculta por prioridad.

### 10.3 Funciones puras testeables

- `grid_metrics`.
- `cell_mode(cell_w) -> CellMode`.
- `card_columns(panel_w) -> usize`.
- `compact_footer(width) -> FooterMode`.
- `omnibox_rank(query, entry) -> Option<u32>`.

Estas funciones viven fuera de `draw` y tienen tests unitarios.

## 11. Arquitectura y archivos

- `crates/app-shell/src/theme.rs`: tokens nuevos, escala tipográfica, estilos de
  popup y botón primario.
- `crates/app-shell/src/ui.rs`: barra superior con omnibox; helpers de popup;
  reestilizado de paneles; ajustes responsivos.
- `crates/app-shell/src/ui/omnibox.rs` (nuevo): caja, popup, secciones, teclado,
  recientes y resultados; usa `FsBrowser` y `MediaSearch`.
- `crates/app-shell/src/ui/browser.rs`: panel opcional reestilizado; tarjetas
  responsivas; eliminación del buscador inline; popup de unidades si se pide.
- `crates/app-shell/src/ui/grid.rs`: métricas responsivas, modos de celda,
  cabecera fija y scroll, registro de rects visibles.
- `crates/app-shell/src/ui/free.rs`: mínimos y contenido responsivo; chip
  compacto.
- `crates/app-shell/src/fs_browser.rs`: recientes, helpers de filtrado y
  etiquetas; sin cambios de hilo.
- `crates/app-shell/src/search.rs`: ranking y recorte de resultados para el
  omnibox; sin cambiar el trabajador.
- `crates/app-shell/src/workspace.rs`: `SearchScope`, `browser_recent`, defaults
  y tests de serialización.
- `crates/app-shell/src/app.rs`: estado del omnibox (`open`, `focus`,
  `highlight`), atajos, aplicación de selección/importación y persistencia.
- `crates/project-model/src/lib.rs`: sin cambios funcionales; solo si un test lo
  exige.

## 12. Flujos

### 12.1 Buscar y colocar

1. `Ctrl+K` → escribe «fuego».
2. El popup muestra resultados de todo el equipo con miniaturas.
3. `↓` hasta el deseado; `Enter` lo importa a la biblioteca y lo deja
   seleccionado.
4. Arrastra desde la biblioteca o desde el propio resultado a la celda.

### 12.2 Explorar un disco

1. `Ctrl+K` con la consulta vacía → sección **Equipo**.
2. Clic en `D:` → el panel Navegador (si está abierto) navega allí y el popup se
   cierra; si está cerrado, se abre el panel en esa ruta.
3. Las migas, atrás/adelante y el filtro siguen funcionando como en 0.7.

### 12.3 Achicar

1. El usuario reduce el panel Navegador a 180 px: las tarjetas pasan a 1 columna
   y las miniaturas mantienen 16:9.
2. Reduce la rejilla a 300 px de alto: aparece scroll y las celdas conservan
   miniatura y estado; el nombre desaparece por debajo de 72 px.
3. Reduce una ventana de Libre: el título se elide, los controles se compactan y
   el contenido no se sale.

## 13. Riesgos y mitigaciones

- **Teclado y foco en popups de egui.** El omnibox gestiona sus propias teclas y
  usa `Popup::from_response` con cierre explícito; se prueba con clics fuera,
  `Esc`, cambio de espacio y arrastre.
- **Búsqueda en todo el equipo costosa.** Se mantiene el debounce de 450 ms, el
  límite de resultados y el cancelado al cambiar la consulta; el alcance «Esta
  carpeta» es instantáneo.
- **Regresiones de layout en los cuatro espacios.** Cada tarea incluye prueba
  manual de los cuatro y tests puros de métricas.
- **Persistencia.** Campos nuevos con `serde(default)`; test que carga un
  `settings.json` de 0.7 y comprueba que arranca sin pérdida.
- **Ruido visual.** El rediseño se limita a tokens y componentes; no se rehacen
  flujos ni se añaden animaciones largas.
- **Menores de 0.7.1 en archivos tocados.** Se corrigen de paso los relacionados
  con UI (mínimo de Libre, chip del pie, rótulo «Pie», rects de filas recortadas)
  y se anotan en el ledger.

## 14. Verificación

- `cargo fmt --all -- --check`.
- `cargo clippy --workspace --all-targets -- -D warnings`.
- `cargo test --workspace` (los 140 actuales + nuevos).
- Prueba manual guiada:
  - Cuatro espacios.
  - Omnibox: abrir, buscar en carpeta y en equipo, teclado, arrastrar a celda.
  - Popups: menús, unidades, inspector, clic fuera, `Esc`.
  - Redimensionado: panel 180 px, rejilla baja, ventana Libre pequeña, ventana
    angosta.
  - Reproducción, preview y salida sin cambios.
- `--selftest` y paquete `OSVJ-0.8-win64.zip`.

## 15. Documentación

- `docs/QUICKSTART.md` y `dist/Guia-rapida.md` (idénticas): omnibox, atajos,
  popups y redimensionado.
- `docs/NOVEDADES.md`: sección 0.8.0.
- `README.md`: captura/descripción de la barra y el buscador.
- `docs/superpowers/plans/2026-12-13-ui-fresca-omnibox.md`: plan de tareas.

## 16. Criterios de aceptación

1. `Ctrl+K` abre el omnibox; escribir muestra discos, recientes y resultados;
   `Enter` y el arrastre funcionan; `Esc` cierra.
2. Buscar en «Todo el equipo» no bloquea la UI y respeta el cancelado.
3. Ningún menú/selector transitorio desplaza el layout: aparece como popup.
4. Al reducir paneles, celdas y ventanas, el contenido se recompone sin recortes
   ni desbordes en los cuatro espacios.
5. La interfaz usa los tokens y la escala nuevos de forma consistente.
6. `settings.json` de 0.7 se lee sin errores y conserva espacios y tamaños.
7. Tests, clippy, fmt y `--selftest` en verde; paquete 0.8.0 generado.
