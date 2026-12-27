# OSVJ — instrucciones para agentes

## Estándar visual obligatorio: Mac Seamless UI

Todas las vistas nuevas y cualquier cambio de interfaz en este repositorio
deben seguir el estándar **Mac Seamless UI** definido en
`.opencode/skills/mac-seamless-ui/SKILL.md` (cargarlo antes de tocar UI).

Resumen de reglas obligatorias:

- Ventana integrada sin barra de título separada (`with_decorations(false)` en
  Windows/Linux, fullsize content view en macOS) con fondo continuo de borde a
  borde y esquinas redondeadas de 16 px.
- Pintar el fondo con `theme::draw_seamless_background` (índigo `#160B2E` →
  violeta `#2B1456` + halos magenta/púrpura); evitar paneles opacos y líneas
  divisorias duras.
- Usar los tokens y helpers de `crates/app-shell/src/theme.rs`:
  `glass_card`, `pill_button`, `primary_action_button`,
  `titlebar_drag_area`, `GLASS_FILL`, `GLASS_BORDER`, `CARD_RADIUS`,
  `TEXT`/`TEXT_DIM`/`TEXT_FAINT`, `ACCENT_START`→`ACCENT_END`.
- Barra lateral de iconos de 68 px transparente con ítem activo redondeado
  (14 px) en violeta translúcido y glow `#C04BFF`.
- Franja superior integrada de 44 px como zona de arrastre; semáforos
  `#FF5F57` / `#FEBC2E` / `#28C840` fuera de macOS y margen de ~78 px en
  macOS.
- Mantener la interfaz y la documentación en español y respetar el contraste
  AA (≥ 4.5:1).

Si una tarea contradice este estándar, preguntar antes de cambiarlo.
