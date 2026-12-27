# OSVJ Desktop UI

Nueva interfaz de **OpenSource VJ** construida con **Tauri 2 + Svelte 5 + TypeScript**, con el motor y la lógica de medios en Rust.

## Requisitos

- Node.js 20+ y npm
- Rust 1.85+ con el toolchain del repositorio
- WebView2 (incluido en Windows 11; en Windows 10 se puede instalar el runtime de Microsoft Edge WebView2)

## Desarrollo

```powershell
cd desktop
npm install
npm run tauri dev
```

## Compilar

```powershell
cd desktop
npx tauri build --debug --no-bundle
# o release:
npx tauri build --no-bundle
```

El ejecutable queda en `src-tauri/target/<perfil>/osvj-desktop.exe`.

## Comandos Rust expuestos a la interfaz

| Comando | Uso |
| --- | --- |
| `bootstrap` | Proyecto/autosave, ajustes, unidades y accesos rápidos |
| `list_media` | Listado de carpetas y medios reconocidos |
| `pick_folder` / `pick_video` | Selectores nativos de carpeta y vídeo |
| `thumbnail` | Miniatura cacheada en disco (ruta + tamaño + fecha + versión) |
| `prepare_engine_cache` | Sello de caché de motor/shaders por versión |
| `resource_usage` | CPU y RAM del sistema |
| `save_project` | Guarda el proyecto en el autosave `.osvj` |
| `save_settings` | Actualiza `settings.json` conservando el resto de claves |
| `dxv_missing` | Filtra los vídeos que aún no tienen DXV3 en caché |
| `convert_video` | Conversión real a DXV3 en caché con `osvj-dxv` y `ffmpeg` (reutiliza resultados y codifica en paralelo) |
| `output_preview` | Renderiza una salida con `osvj-output-mapping` (cortes, formas, perspectiva y patrón de prueba) |
| `open_external` | Abre enlaces permitidos de `github.com/byKarpe/OSVJ` para descargar actualizaciones |
| `lightshow_snapshot` | Devuelve el show LightShow, catálogo, pads y estado Art-Net |
| `lightshow_apply_config` | Guarda universos, parcheo, perfiles y ajustes del show |
| `lightshow_apply_pad` | Aplica un pad de movimiento o efecto/color a los fixtures seleccionados |
| `lightshow_set_override` | Activa/libera la capa temporal de “Mezclar efectos” |
| `lightshow_set_controls` | Actualiza máster, negro, BPM, velocidades y salida Art-Net |
| `lightshow_import_ofl` | Importa un fixture de Open Fixture Library al catálogo local |
| `lightshow_add_profile` | Añade un perfil del creador de fixtures |

## Estructura

```text
desktop/
  src/                 Svelte 5 + TypeScript (estudio unificado, splash, paneles)
  src-tauri/           Backend Tauri/Rust conectado a los crates del workspace
```

## Estado

Esta interfaz es la nueva base visual y de producto (estilo macOS moderno, splash de precarga con caché, monitor de recursos, biblioteca con miniaturas, lanzador de clips, mapeo de salida con cortes, vista previa y carta de ajuste dinámica, ajustes, convertidor DXV3 en caché y aviso de actualizaciones desde GitHub Releases). La app clásica en egui (`crates/app-shell`) sigue disponible en el repositorio con el motor completo de composición, audio, MIDI/OSC/DMX y grabación.

> Las actualizaciones se detectan en las releases de `github.com/byKarpe/OSVJ` cuya etiqueta tenga formato `vX.Y.Z` y no estén marcadas como preliminares. La descarga se abre en el navegador; la app no se autoinstala.
