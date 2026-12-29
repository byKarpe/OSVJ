# Bilingual UI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Añadir interfaz bilingüe ES/EN a OSVJ y Visual Lab, README bilingües y releases nuevas verificadas.

**Architecture:** Un diccionario ES→EN y un idioma global por app; OSVJ Desktop traduce su DOM Svelte mediante una acción reactiva, y las interfaces egui usan helpers `t`/`tr` con selector en la barra superior. La preferencia se guarda en ajustes/localStorage.

**Tech Stack:** Rust 2024, egui/eframe, Tauri 2, Svelte 5/TypeScript, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-28-bilingual-ui-design.md`

## Global Constraints
- Mantener Mac Seamless UI (glass, degradado índigo/violeta, tipografía AA).
- Textos por defecto en español; inglés completo cuando se selecciona EN.
- Mantener APIs/comandos de seguridad existentes y acciones de GitHub pinneadas.
- Releases nuevas con attestation: OSVJ v0.12.0 y Visual Lab v0.2.0.

## Review Focus
- Cambiar de idioma en caliente no debe duplicar texto ni perder preferencia.
- Textos dinámicos con números/nombres deben traducirse sin romper interpolación.
- El README inglés debe conservar enlaces, badges y avisos de seguridad.

---

### Task 1: OSVJ Desktop bilingüe
**Files:** `desktop/src/i18n.ts`, `desktop/src/App.svelte`, `desktop/src/app.css`, `desktop/src/i18n.test.ts` (o prueba ejecutable)
- [ ] Crear diccionario ES→EN y reglas dinámicas; detectar idioma de sistema/localStorage.
- [ ] Integrar acción de traducción y selector `ES | EN` en la barra superior.
- [ ] Verificar con `npm run check` y `npm run build`.

### Task 2: OSVJ Clásico bilingüe
**Files:** `crates/app-shell/src/i18n.rs`, `crates/app-shell/src/lib.rs`, `crates/app-shell/src/ui.rs`, `app.rs`, `fs_browser.rs`, `workspace.rs`, `convert.rs`, `search.rs`, `media_cache.rs`
- [ ] Implementar módulo `i18n` con `Language`, `set_language`, `t`, `tr` y persistencia.
- [ ] Traducir textos visibles y añadir selector `ES | EN` en la barra superior.
- [ ] Tests de `i18n` y `cargo test --workspace` / `cargo clippy`.

### Task 3: Visual Lab bilingüe
**Files:** `src/i18n.rs`, `src/lib.rs`, `src/app.rs`, `src/main.rs`, `src/update.rs`
- [ ] Implementar `i18n` con detección de sistema, persistencia y helpers.
- [ ] Traducir interfaz/avisos y añadir selector `ES | EN`.
- [ ] Tests y `cargo test`/`cargo clippy`.

### Task 4: README bilingües
**Files:** `README.md`, `README.en.md` en ambos repos.
- [ ] Añadir selector `Español | English` y crear/actualizar README.en.md.
- [ ] Verificar enlaces y badges.

### Task 5: Releases
- [ ] Bump OSVJ a 0.12.0 y Visual Lab a 0.2.0 (Cargo/package/locks).
- [ ] Commit, push, tag y verificar workflows, ZIP y attestations.
