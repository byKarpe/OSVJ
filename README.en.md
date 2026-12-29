# OpenSource VJ — OSVJ

[Español](README.md) | **English**

**Live VJ audiovisual mixer** with a **Rust** engine and a new **modern macOS-style** desktop interface built with **Tauri 2 + Svelte 5 + TypeScript**.

![Rust](https://img.shields.io/badge/Rust-1.100+-000000?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Svelte](https://img.shields.io/badge/Svelte-5-FF3E00?logo=svelte&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-x64-0078D6?logo=windows&logoColor=white)
[![Listed on Rustyard](https://rustyard.store/badge.svg)](https://rustyard.store/apps/osvj/)
[![Rustyard crew: Deckhand](https://rustyard.store/crew/deckhand.svg)](https://github.com/rustyardorg/rustyard/pulls?q=is%3Apr+is%3Amerged+author%3AbyKarpe)

Independent project: it contains no third-party code, assets or formats and does not seek binary compatibility with any commercial product.

| Preload splash with cache | Unified studio | Mapping with test card |
| --- | --- | --- |
| ![Splash](docs/images/splash.png) | ![Studio](docs/images/estudio.png) | ![Mapping](docs/images/mapeo.png) |

## Two experiences, one project

| | **OSVJ Desktop UI** (`desktop/`) | **OSVJ Classic** (`crates/app-shell/`) |
| --- | --- | --- |
| Interface | Tauri 2 + Svelte 5 + TypeScript | eframe / egui |
| Style | Dark indigo/violet glass, animations, splash | Mac Seamless theme |
| Status | **v0.12 — modern base** | **v0.7 — complete engine** |
| VJ session | Library, monitors, 8-column × 4-layer launcher, "Now playing", inspector | GPU composition, audio, effects, outputs, recording, MIDI/OSC/DMX |

### What's new in v0.12

- **English / Español interface:** language selector (`ES | EN`) in the top bar, system-language detection on first launch, and persisted preference. Available in both OSVJ Desktop and OSVJ Classic. The UI and READMEs are fully bilingual.
- **Mode selector after splash:** once preloading finishes the app asks whether to enter **Studio Mode** (video, mapping, DXV3) or **LightShow Mode** (live DMX console). You can switch modes from the top bar or menu.
- **LightShow Mode (first version):**
  - configurable DMX universes with multi-universe 512-channel Art-Net output;
  - fixture patching with profile, mode, universe, address and group;
  - built-in catalog of generic profiles (Beam, Wash, Spot, PAR, Strobe, Dimmer, LED Bar);
  - **Open Fixture Library** online search with local cache and import of real brands/models;
  - fixture creator with ordered channels and DMX functions;
  - pad console: movements and effects/colors applied to selected fixtures or groups;
  - **movement and effect builder:** create custom movements (circle, oval, square, triangle, diamond, infinity, side by side, zigzag, with size, speed, offset and mirror) and effects combining colors, color mode (fixed, steps, transition, rainbow) and intensity (pulse, breathe, blink, strobe); saved to the launchpad as custom pads;
  - **Blend effects** button with temporary layer: hold a pad (for example Strobe) to overlay it and release to return automatically to the base effect.
- **Unified studio:** thumbnail library on the left, transport + **LIVE / PREVIEW** monitors + clip launcher in the center, and **Now playing** + selection on the right. Everything in a single window.
- **Mac Seamless window:** no system title bar, custom traffic lights, continuous background with light halos and glass surfaces.
- **Preload splash:** checks engine/shaders, reads the library and generates only missing or changed thumbnails, showing progress. Includes **Start without preloading**.
- **Persistent cache:** disk thumbnails indexed by path + size + modification date + version, and engine/shader cache stamp per app version.
- **Initial DXV3 prompt:** if there are videos not in GPU-ready format, offers to convert them to DXV3, use them without converting or stop asking. Conversion uses disk cache (`%LOCALAPPDATA%\OSVJ\dxv`), parallel DXT encoding and continues in the background.
- **Output mapping by slices:** editor with multiple outputs, interactive canvas (drag/resize), source crop, destination in pixels, opacity, softness, rectangle/ellipse with rounding, 4-corner perspective and preview rendered with the same `output-mapping` crate used by the engine. Includes its own **test card** with grid, circles and two dynamic boxes: time + screen size, and selected slice name + size, updated when moved or resized.
- **GitHub updates:** on startup (and from Settings) checks `vX.Y.Z` releases from `byKarpe/OSVJ`, notifies when a newer version exists and offers to download it from GitHub.
- **Resource monitor:** CPU, RAM, GPU, `ffmpeg` status and target FPS in the footer.
- **Settings and converter** as glass sliding panels inside the studio, without separate windows.
- **Real Rust backend:** the frontend consumes the `project-model`, `project-format`, `media-library`, `video-io`, `dxv`, `output-mapping`, `render-graph` and `diagnostics` crates through typed Tauri commands and background tasks (`spawn_blocking`).

> The v0.12 interface is the new visual and product base. Real-time GPU compositor wiring, audio/video playback and MIDI/OSC/DMX/recording controls of the full engine are being migrated from `crates/app-shell`; that classic app keeps working 100% meanwhile.

## Engine and features (OSVJ Classic v0.7)

- **GPU composition (`wgpu`)** with 13 blend modes, opacity, transforms and direct presentation in window and outputs.
- **Native DXV3 on GPU:** `.mov` demuxer, native DXT decoder and compressed BC1/BC3 textures; DXV3 conversion with `ffmpeg` and a queue that pauses during playback or recording.
- **Video and media:** streaming `ffmpeg` playback, PNG/JPEG/WebP/BMP, animated GIF, image sequences, audio (MP3, WAV, FLAC, OGG, M4A) and 9 procedural generators.
- **Layers and effects:** opacity, A/B crossfader, masks, curved transitions, BPM-synced LFO, autopilot and 13 effects plus declarative plugins.
- **Outputs and recording:** multiple outputs with slices, perspective correction, LED screen shapes, blackout and H.264 MP4 recording.
- **Live control:** MIDI with MIDI learn, OSC over UDP and Art-Net/DMX.
- **Project:** versioned `.osvj` format, atomic save, autosave and `OSVJ.exe --selftest`.

## Getting started with the new interface (v0.12)

Requirements: **Node.js 20+**, **Rust 1.85+** (the repo pins `1.100.0` in `rust-toolchain.toml`) and **WebView2** (included in Windows 11).

```powershell
cd desktop
npm install
npm run tauri dev
```

Build the executable:

```powershell
cd desktop
npx tauri build --debug --no-bundle   # development
npx tauri build --no-bundle           # release
```

The binary is written to `desktop/src-tauri/target/<profile>/osvj-desktop.exe`.

### Publishing an update (GitHub Releases)

The interface checks `https://api.github.com/repos/byKarpe/OSVJ/releases` and only considers **non-prerelease** releases whose tag is semantic `vX.Y.Z` (for example `v0.12.0`). To publish a new version:

1. Bump the version in `desktop/src-tauri/Cargo.toml`, `desktop/src-tauri/tauri.conf.json` and `desktop/package.json`.
2. Build with `npx tauri build --no-bundle` (or the appropriate packaging).
3. Create a new GitHub release with tag `vX.Y.Z`, not marked "pre-release", and attach the executable or portable ZIP.
4. Optional: add change notes to the release description; the app shows them in the update notice.

The app notifies with **Download**, **Later** and **Don't notify about this version** options; downloads open in the browser from the release page.

## Getting started with OSVJ Classic (v0.7)

```powershell
cargo run -p osvj-app-shell                  # opens the egui interface
cargo run -p osvj-app-shell -- --selftest    # headless self-test
```

Build the distribution executable:

```powershell
cargo build --release -p osvj-app-shell
Copy-Item target\release\OSVJ.exe dist\OSVJ.exe
```

`ffmpeg` is optional and is not bundled in releases: `packaging/AVISO-ffmpeg.txt` documents the recommended build, its origin and its SHA-256. OSVJ only runs an `ffmpeg` whose SHA-256 matches (for example in `%LOCALAPPDATA%\OSVJ\ffmpeg\ffmpeg.exe`); to use another build set `OSVJ_FFMPEG` and `OSVJ_ALLOW_CUSTOM_FFMPEG=1`. Media paths are restricted to your home folder and folders authorized through the native picker.

## Repository structure

```text
crates/
  app-shell/       classic egui app: state, engine and UI; also exposes the legacy CLI
  dxv/             DXV3 encoder, player and minimal QuickTime muxer
  project-model/   composition, layers, clips, effects, outputs and slices
  project-format/  versioned schema, atomic save and autosave
  media-library/   generators, images, GIF, sequences and thumbnails
  transport/       monotonic clock, BPM, beat/bar and quantization
  video-io/        native DXV3 playback and streaming ffmpeg video
  render-graph/    RGBA Frame, layer mixing and scaling
  effects/         native frame effects
  output-mapping/  slices, canvases and test pattern
  diagnostics/     logs, autosave and data paths
  audio-engine/    audio playback and spectrum analysis (FFT)
  control-midi/    MIDI input (midir)
  control-osc/     OSC server over UDP
  dmx/             Art-Net/DMX output
  recording/       MP4 recording via ffmpeg
  plugin-api/      declarative plugin contract
desktop/
  src/             Svelte 5 + TypeScript (unified studio, splash, panels, i18n)
  src-tauri/       Tauri/Rust backend connected to the engine crates
docs/              specification, architecture, quick start, control and feature matrix
scripts/           architecture checks and UI tests
.github/workflows/ CI for format, clippy, tests and licenses
```

## Verification

```powershell
cargo check  --workspace
cargo test   --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt    --all -- --check
.\scripts\check-architecture.ps1

cd desktop
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
```

Dependency rules in `docs/ARCHITECTURE.md`; performance budget and measurement method in `docs/PERF-BUDGET.md`.

## Documentation

| Document | Purpose |
| --- | --- |
| `docs/QUICKSTART.md` | Step-by-step usage guide, shortcuts and troubleshooting |
| `docs/CONTROL.md` | MIDI map, OSC addresses, DMX channels, recording and plugins |
| `docs/SPEC.md` | Product contract: platform, model, real time, criteria |
| `docs/ARCHITECTURE.md` | Layers, allowed dependencies, threads and isolation |
| `docs/FUNCTION-MATRIX.md` | What goes into each version and what is deferred |
| `docs/USER-CASES.md` | Verifiable user cases |
| `docs/PERF-BUDGET.md` | Frame/audio budget and measurement method |
| `docs/CRATE-DECISIONS.md` | Dependencies, licenses and decision log |

## Conventions

- Product documentation and interface in Spanish and English; code identifiers and comments in English where appropriate.
- `rustfmt` and `clippy -D warnings` without local exceptions; `allow` attributes are justified in place.
- Isolated and commented `unsafe`.
- A project schema change bumps `schema_version` and adds its migration with a fixture.
- No third-party test media in the repository: synthetic fixtures are generated.

## License

**Open Source** project published under the **MIT** license. See [`LICENSE`](LICENSE).
