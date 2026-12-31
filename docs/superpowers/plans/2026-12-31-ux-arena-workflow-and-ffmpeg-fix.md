# Plan de Implementación: Fix FFmpeg + Buscador Agrupado + Layout Arrastrable con Bloqueo + Clips estilo Resolume Arena

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Resolver el error `ffmpeg no encontrado`, agrupar los vídeos del buscador en dos secciones (`MOV / DXV3 sin pérdidas` y `MP4 / Otros`) con menú contextual en clic derecho, permitir reorganizar libremente monitores y paneles principales con botón de **Bloqueo de diseño**, adoptar la interacción exacta de clips de Resolume Arena (botón de nombre para Preview, doble clic en imagen para Live, clic derecho directo para menú completo con conversión DXV3) y hacer editable el nombre del proyecto (reemplazando la etiqueta `"Demo"`).

**Architecture:**
1. **Backend Rust (`crates/video-io` + `desktop/src-tauri`):** ampliar `ffmpeg_path()` con búsqueda multi-ruta en Windows, permitir recarga en caliente sin `OnceLock` inmutable y añadir comando `install_ffmpeg` (descarga automática de `ffmpeg.exe` a `data_dir()/bin/ffmpeg.exe` o detección inmediata en `dist/ffmpeg/`).
2. **Frontend Svelte (`desktop/src/App.svelte` + `desktop/src/app.css`):** añadir agrupamiento visual en la biblioteca con menú contextual de archivo, sistema de ordenamiento arrastrable para los 3 monitores y los 3 bloques de estudio protegido por un toggle `layoutLocked`, rediseño de `.cell` con botón de nombre superpuesto estilo Arena y menú contextual directo en clic derecho, y edición en línea del nombre del proyecto en la barra superior.

**Tech Stack:** Rust 2024 (`osvj-video-io`, Tauri 2), Svelte 5 + TypeScript, CSS Grid/Flexbox con persistencia en `localStorage`.

---

## Respuestas a tus preguntas actuales

1. **¿Qué es `"Demo"` arriba en la barra superior?**
   - Es el nombre del proyecto actual (`project.name`), que cuando aún no guardaste un proyecto propio arranca desde la plantilla por defecto `Composition::demo()` con el nombre `"Demo"`. En este plan lo convertimos en un **nombre editable con un clic** (y cambiamos el valor inicial a `"Mi Show"`).
2. **¿La app Android quedó realizada?**
   - Sí: el proyecto completo de Android Studio en Kotlin quedó creado en `mobile/android-cam/` (`MainActivity.kt`, `AndroidManifest.xml`, `build.gradle.kts`, `settings.gradle.kts`, `README.md`).
   - **Nota honesta:** el código fuente está listo, pero todavía **no se ha compilado el archivo `.apk` instalable** porque requiere Android SDK / Gradle (puedes compilarlo abriendo `mobile/android-cam` en Android Studio con `./gradlew assembleDebug`, o podemos añadir un workflow de GitHub Actions que compile y publique el `.apk` automáticamente en cada release).

---

## Global Constraints

- **Compatibilidad:** No romper Studio, DXV3 GPU, Entradas en Vivo (Capturadoras/NDI/RTMP/Móvil), MIDI, Mapeo, LED Wall Builder ni LightShow 3D.
- **CI Rust estricto:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- **UI en español y Mac Seamless UI:** Mantener la paleta, tipografía, contraste AA y soporte de los 6 temas.

## Review Focus

1. **`ffmpeg.exe` no está en `PATH` ni junto al ejecutable:** OSVJ debe buscar también en `dist/ffmpeg/ffmpeg.exe`, `data_dir()/bin/ffmpeg.exe`, `C:\ffmpeg\bin`, Winget/Scoop/Chocolatey y ofrecer botón «Instalar FFmpeg» en 1 clic sin reiniciar la app.
2. **Modo «Bloquear diseño» activo en vivo:** Con el candado cerrado, ni los splitters ni el arrastre de monitores/bloques deben moverse ni disparar drag accidental.
3. **Clic en el botón del Nombre del clip vs Doble clic en la Imagen:** El botón del nombre debe hacer `event.stopPropagation()` para no disparar el doble clic de la imagen por accidente, mostrando siempre el clip en **PREVIEW**.
4. **Clic derecho en archivos del buscador y en clips de la matriz:** Nunca debe aparecer el menú del navegador WebView2; siempre debe abrir el menú contextual propio de OSVJ dentro de los límites visibles de la ventana.
5. **Carpetas mixtas con `.mp4`, `.mov`, `.png` y subcarpetas:** Agrupación clara en dos capas de vídeo (**MOV / DXV3 sin pérdidas** y **MP4 / Otros vídeos**) sin ocultar imágenes ni carpetas, respetando la búsqueda en vivo.

---

## Desglose de Tareas

### Task 1: Fix definitivo de `ffmpeg no encontrado` + Instalador en 1 clic
**Files:**
- Modify: `crates/video-io/src/lib.rs`
- Modify: `desktop/src-tauri/src/main.rs`
- Modify: `desktop/src/App.svelte`

- [ ] **Step 1.1:** Reemplazar `OnceLock` inmutable en `ffmpeg_path()` por caché refrescable (`Mutex<Option<PathBuf>>`) y ampliar rutas candidatas en Windows:
  1. `OSVJ_FFMPEG` (env)
  2. `<exe_dir>/ffmpeg.exe` y `<exe_dir>/bin/ffmpeg.exe`
  3. `<data_dir>/bin/ffmpeg.exe` (descarga automática de OSVJ)
  4. `<workspace>/dist/ffmpeg/ffmpeg.exe` (subiendo hasta 4 directorios desde el `.exe` en desarrollo)
  5. `C:\ffmpeg\bin\ffmpeg.exe`, `%LOCALAPPDATA%\Microsoft\WinGet\Links\ffmpeg.exe`, `%USERPROFILE%\scoop\shims\ffmpeg.exe`, `C:\ProgramData\chocolatey\bin\ffmpeg.exe`
  6. `PATH` del sistema (`where ffmpeg` / resolución estándar).
- [ ] **Step 1.2:** Añadir comando Tauri `check_ffmpeg` (re-escanea y devuelve `{ available, path }`) e `install_ffmpeg` (en Windows descarga el build oficial essentials o ejecuta copia desde `dist/ffmpeg` a `data_dir()/bin/ffmpeg.exe` con verificación y progreso, activando `ffmpeg` sin reiniciar OSVJ).
- [ ] **Step 1.3:** En el chip `sin ffmpeg` de la barra superior y en el panel Convertidor, mostrar botón **«Instalar FFmpeg»** cuando falte, y copiar automáticamente `dist/ffmpeg/ffmpeg.exe` si existe en el equipo.
- [ ] **Step 1.4:** Verificar con `cargo test -p osvj-video-io`.

### Task 2: Buscador de archivos agrupado en dos secciones de vídeo + Clic derecho en archivos
**Files:**
- Modify: `desktop/src/App.svelte`
- Modify: `desktop/src/app.css`

- [ ] **Step 2.1:** Dividir `filteredItems` en grupos derivados claros dentro de la misma carpeta:
  - `folderItems` (Carpetas)
  - `losslessVideoItems` (`.mov` / DXV3 / ProRes — vídeos admisibles sin pérdidas / GPU)
  - `mp4VideoItems` (`.mp4`, `.mkv`, `.webm`, `.avi`, `.m4v`, `.wmv`, `.mxf`, `.mts` — vídeos comprimidos recomendados para convertir a DXV3)
  - `imageItems` (Imágenes y GIF/WebP)
- [ ] **Step 2.2:** Renderizar cabeceras compactas y colapsables para cada grupo (mostrando contador, ej. `MOV / DXV3 sin pérdidas (4)` y `MP4 / Otros vídeos (12)`), solo cuando el grupo tenga elementos.
- [ ] **Step 2.3:** Añadir `libraryContextMenu` al hacer **clic derecho** en cualquier archivo del buscador con opciones:
  - *Enviar a celda seleccionada*
  - *Enviar y lanzar EN VIVO*
  - *Previsualizar en PREVIEW*
  - *Convertir a DXV3 (GPU)* (visible para MP4 y vídeos no-DXV; abre el convertidor o convierte directamente).

### Task 3: Layout arrastrable (Monitores y Bloques) + Botón «🔒 Bloquear diseño»
**Files:**
- Modify: `desktop/src/App.svelte`
- Modify: `desktop/src/app.css`

- [ ] **Step 3.1:** Añadir estado persistente en `localStorage`:
  - `layoutLocked = $state<boolean>(...)` (`osvj.layoutLocked`)
  - `monitorOrder = $state<('live' | 'outputs' | 'preview')[]>(['live', 'outputs', 'preview'])` (`osvj.monitorOrder`)
  - `dockOrder = $state<('left' | 'center' | 'right')[]>(['left', 'center', 'right'])` (`osvj.dockOrder`)
- [ ] **Step 3.2:** Añadir botón **`🔒 Diseño bloqueado` / `🔓 Diseño libre`** en la barra superior (al lado de Tema).
  - Cuando `layoutLocked === true`: deshabilita splitters (`pointer-events: none` / guard en `start*Resize`) y oculta los tiradores de arrastre de bloques y monitores.
  - Cuando `layoutLocked === false`: permite arrastrar cualquier monitor por su barra/etiqueta sobre otro monitor para intercambiar su posición, y arrastrar cualquier bloque principal (`Medios`, `Estudio`, `Inspector`) para reordenarlos a gusto (más botón «Restaurar diseño» en el menú).

### Task 4: Interacción de Clips estilo Resolume Arena + Menú clic derecho directo + Nombre de proyecto editable
**Files:**
- Modify: `desktop/src/App.svelte`
- Modify: `desktop/src/app.css`

- [ ] **Step 4.1:** Rediseñar cada celda `.cell` con clip:
  - **Zona de imagen/frame**: doble clic (`ondblclick`) lanza inmediatamente a **EN VIVO (LIVE)**; un clic selecciona la celda.
  - **Botón de Nombre superpuesto en la parte inferior del clip** (`.cell-name-btn`, estilo Resolume Arena): un clic (`onclick` con `stopPropagation`) carga el clip en **PREVIEW** y lo enfoca en el Inspector.
  - **Badge `DXV3`** cuando el clip ya está en formato sin pérdidas / GPU.
- [ ] **Step 4.2:** Cambiar `oncontextmenu` en celdas y cabeceras de capa para abrir el menú contextual **en el primer clic derecho** (eliminando el requisito incómodo de doble clic derecho), añadiendo:
  - **Convertir a DXV3 (GPU)** si el clip es un vídeo MP4 / no-DXV (con ejecución directa o apertura en panel Convertidor).
  - Efectos de capa (FX), Transformación PX, Alternar modo Piano/Normal, Lanzar a LIVE, Preview, Bypass (B), Solo (S), Expulsar (X), Quitar clip.
- [ ] **Step 4.3:** Reemplazar `<span class="chip purple">{project.name}</span>` por un botón/input editable en línea en la barra superior (clic para editar el nombre del show, Enter o blur guarda, default `"Mi Show"` en lugar de `"Demo"`).

### Task 5: Verificación Completa
- [ ] Ejecutar `cargo fmt --all`, `cargo test -p osvj-video-io -p osvj-dxv -p osvj-dmx -p osvj-live-inputs`, `cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] Ejecutar `cd desktop; npm run check` y `npx tauri build --no-bundle`.
- [ ] Verificar que `osvj-desktop.exe` compila con exit code 0 y probar el flujo completo.
