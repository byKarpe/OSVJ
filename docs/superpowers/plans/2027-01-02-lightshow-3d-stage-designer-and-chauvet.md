# Plan de Implementación: Creador de Escenario 3D (Truss por metros + Drag & Drop + Menú DMX) + Soporte Chauvet DJ / Pro

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Incorporar un **Creador de Escenario 3D** interactivo en LightShow con trusses configurables por metros antes de añadirlas, drag & drop de fixtures existentes al escenario 3D, menú contextual con clic derecho sobre cada luz/móvil para editar universo y dirección DMX al instante, y soporte nativo ampliado para **Chauvet DJ / Chauvet Professional** (10 fixtures reales, canales Amber/UV, Totem Mode e ILS presets).

**Architecture:**
1. **Motor DMX Rust (`crates/dmx/src/lightshow.rs`):** añadir 10 perfiles reales de Chauvet DJ/Pro (Intimidator Spot 260/375Z/160 ILS, Beam 140SR, GigBAR Move+ILS, SlimPAR Pro H RGBAW+UV, COLORband PiX-M, Hurricane Haze 4D, Rogue R2X Wash, Maverick MK2 Spot), habilitar canales `Amber` y `Ultraviolet` en `apply_fixture`, y añadir movimientos/efectos Chauvet (**Totem Mode**, **ILS Sync**, **ILS Fiesta**, **ILS Cálido/Ámbar**, **ILS UV+Strobe**).
2. **Modelo de Escenario 3D (`desktop/src/stage3dModel.ts`):** estructuras persistentes (`StageDesign`, `StageTruss`, `FixturePlacement`), presets de escenario, proyección inversa 2D→3D y snap magnético a trusses horizontales, torres/tótems verticales y arcos.
3. **Renderizador y Editor 3D (`desktop/src/StageVisualizer3D.svelte` + `desktop/src/LightShow.svelte`):** renderizar trusses reales dimensionadas en metros, arrastrar y soltar fixtures desde la lista al escenario 3D, mover fixtures ya colocados, y menú contextual con clic derecho sobre cada fixture para cambiar **Universo DMX**, **Dirección DMX** (con «Siguiente libre»), **Grupo**, **Invertir Pan/Tilt**, **Montaje (Truss / Piso / Tótem)** y posición `X/Y/Z` en tiempo real.

**Review Focus (Posibles errores a prevenir y auditar):**
1. **Conflicto de direcciones DMX al editar desde clic derecho:** validar rango `1..(513 - channels)` y evitar que `lightshow_apply_config` falle silenciosamente; mostrar toast claro si hay colisión o fuera de rango.
2. **Arrastrar una luz vs rotar cámara 3D:** al hacer `pointerdown` sobre una luz en `designerMode`, mover la luz sin rotar la cámara; al hacer `pointerdown` en el fondo, rotar la cámara.
3. **Eliminación de un truss con luces montadas:** las luces no deben desaparecer ni quedar con `NaN`; se desvinculan (`trussId = null`) conservando su posición `x, y, z`.
4. **Menú contextual fuera de pantalla:** limitar `(x, y)` al viewport para que nunca quede cortado en bordes derecho o inferior.
5. **Canales Amber/UV en fixtures sin RGBW:** asegurar cálculo seguro `u8` sin overflow y cubierto por test unitario en `osvj-dmx`.

---

## Tareas

- [ ] **Task 1:** Añadir 10 fixtures Chauvet DJ/Pro, canales Amber/UV reales y presets Chauvet Totem Mode + ILS en `crates/dmx/src/lightshow.rs` + tests unitarios.
- [ ] **Task 2:** Crear `desktop/src/stage3dModel.ts` con trusses configurables por metros, presets de escenario y snap magnético.
- [ ] **Task 3:** Ampliar `desktop/src/StageVisualizer3D.svelte` para renderizar `StageDesign` real (trusses en metros + fixtures posicionados en 3D), drag & drop, arrastre de luces y clic derecho.
- [ ] **Task 4:** Añadir pestaña **`Escenario 3D`** en `desktop/src/LightShow.svelte` con constructor de trusses por metros, lista arrastrable de fixtures y menú contextual DMX (Universo, Dirección, Grupo, Montaje, Pan/Tilt).
- [ ] **Task 5:** Auditoría de errores + `cargo test -p osvj-dmx`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run check` y `npx tauri build --no-bundle`.
