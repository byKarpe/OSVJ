# Interfaz y documentación bilingües (ES/EN)

## Objetivo

OSVJ (interfaz Tauri/Svelte y OSVJ Clásico egui) y Visual Lab deben poder usarse
en español o inglés desde el mismo ejecutable, con preferencia persistente y
selector visible en la interfaz. Cada repositorio publica README en español e
inglés enlazados entre sí.

## Decisiones aprobadas

- Un solo binario bilingüe por aplicación; se descartan ejecutables separados
  ES/EN por duplicar artefactos y mantenimiento.
- Idioma inicial: preferencia guardada; si no existe, se detecta el idioma del
  sistema (español si empieza por `es`, inglés en caso contrario).
- Selector `ES | EN` con el estilo Mac Seamless UI (cápsula/glass, contraste AA).
- Traducción completa de textos visibles, botones, placeholders, tooltips,
  avisos y errores de interfaz.
- Documentación GitHub: `README.md` (español) y `README.en.md` (inglés), con
  enlaces `Español | English` al inicio; se mantiene el badge de Rustyard.
- Nuevas releases con GitHub Actions y attestation: OSVJ `v0.12.0` y
  Visual Lab `v0.2.0`.

## Enfoque técnico

- OSVJ Desktop: módulo `desktop/src/i18n.ts` con diccionario ES→EN, reglas para
  textos dinámicos y acción Svelte que traduce nodos de texto y atributos
  visibles (`placeholder`, `title`, `aria-label`, `alt`), reactiva al idioma.
- OSVJ Clásico y Visual Lab: módulo `i18n` en Rust con idioma global atómico,
  carga/guardado en ajustes y función `t(...)`/`tr(...)` para literales y
  mensajes formateados; selector en la barra superior.
- Pruebas unitarias de selección de idioma, persistencia y traducciones clave.
