# OpenSource VJ · OSVJ (v1.2.0)

[Español](README.md) | **English** | [Download v1.2.0](https://github.com/byKarpe/OSVJ/releases/tag/v1.2.0) | [Changelog](CHANGELOG.md)

> **The free, open-source Swiss Army knife for live audiovisual production:** GPU-accelerated **DXV3** VJ video mixing, **LED wall shape builder & slice mapping**, **3D DMX Stage Designer & LightShow console** (Art-Net + **Chauvet DJ Xpress USB** + ENTTEC / FTDI), native **Akai & Launchpad MIDI**, **USB-HDMI capture cards**, **NDI**, **RTMP**, and **wireless mobile camera (iPhone Web + Android app)** — powered by **Rust + Tauri 2 + Svelte 5**.

![Version](https://img.shields.io/badge/Release-v1.2.0-8b5cf6)
![Rust](https://img.shields.io/badge/Rust-1.100+-000000?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Svelte](https://img.shields.io/badge/Svelte-5-FF3E00?logo=svelte&logoColor=white)
![Platforms](https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS-0078D6)
[![Listed on Rustyard](https://rustyard.store/badge.svg)](https://rustyard.store/apps/osvj/)
[![Rustyard crew: Deckhand](https://rustyard.store/crew/deckhand.svg)](https://github.com/rustyardorg/rustyard/pulls?q=is%3Apr+is%3Amerged+author%3AbyKarpe)

*Independent, 100% free and open-source project (**MIT License**) in active development. Contains no proprietary third-party code or assets.*

---

## Real Screenshots

![OSVJ — VJ Studio Mode](docs/images/osvj-v1.0-beta-studio.png)

| Mode Selector (VJ Studio & LightShow 3D DMX) | Output Slice Mapping & Test Card |
| :---: | :---: |
| ![Mode Selector](docs/images/osvj-v1.0-beta-real.png) | ![Mapping](docs/images/mapeo.png) |

---

## Quick Download (Windows, Linux & macOS)

Grab the latest release from [**GitHub Releases (v1.2.0)**](https://github.com/byKarpe/OSVJ/releases/tag/v1.2.0) or install via **[Rustyard](https://rustyard.store/apps/osvj/)**:

| Platform | Package | Notes |
| --- | --- | --- |
| **Windows (x64)** | `OSVJ-1.2.0-win64.zip` | Portable ZIP — unzip and run `OSVJ.exe` |
| **Linux (Ubuntu / Debian)** | `*.deb` | Standard Debian/Ubuntu installer |
| **Linux (Fedora / RHEL)** | `*.rpm` | Standard RPM package |
| **Linux (Universal)** | `*.AppImage` | Portable Linux AppImage |
| **macOS (Apple Silicon M1–M4)** | `OSVJ-1.2.0-macos-aarch64.dmg` | Native ARM64 disk image |
| **macOS (Intel x64)** | `OSVJ-1.2.0-macos-x86_64.dmg` | Native x86_64 disk image |

---

## Complete Feature Showcase (v1.2.0)

### 1. GPU-Accelerated DXV3 Engine (Zero-Stutter Encoding & Playback)
- **GPU Compute Shader DXV3 Encoder (`wgpu 30` / WGSL):** Compresses **BC1 (DXT1)** and **BC3 (DXT5 with alpha)** blocks in parallel directly on your GPU, paired with hardware decoding (`-hwaccel auto`).
- **Native WebGL2 DXV3 Player (S3TC + RGBA fallback):** Direct binary IPC from Rust to WebGL2 across **LIVE**, **LIVE OUTPUTS**, **HDMI / Virtual Output**, and **PREVIEW** monitors.
- **Auto-Indexing & Real-Time Progress Bar:** Saves `*_dxv3.mov` next to your original clip, refreshes your media browser automatically, and displays live percentage (`0%–100%`), encoding FPS, and active GPU name.

### 2. Live VJ Studio (Resolume Arena-Inspired Workflow)
- **3 Strict-16:9 Reorderable Monitors:** **LIVE**, **LIVE OUTPUTS** (single output or side-by-side multi-output slice preview), and **PREVIEW**.
- **Multi-Layer Compositor & Hierarchical Layer Groups:** Per-layer opacity, A/B crossfader, 11 blend modes, Bypass (`B`), Solo (`S`), Eject (`X`), nested groups, and per-layer/per-group slice routing.
- **Multi-Deck Launcher (`+ Deck`), Beat Quantization (`Off / 1 Beat / 1 Bar / 2 Bars`), and Autopilot (`→` / `🔀`).**
- **Advanced Clip Transport:** **Normal** and **Piano (Hold)** trigger modes, **Loop / Play Once / Ping-Pong**, **BPM Sync**, **In / Out** trim points, and **4 Cue Points**.
- **Per-Layer FX Rack, Auto-Transitions, Master Composition FX (`Comp`), and Live Audio-Reactive FFT** (Bass / Mid / High → Zoom Pulse & Brightness Flash).
- **Built-in Live Sources (`Files` | `Sources`):** 9 real-time procedural generators (Plasma, Rings, Stripes, Checker, Stars, Spiral, Gradient, Solid Color, and **Live Text**).
- **Customizable & Lockable Live Layout:** 6 Mac Seamless themes, grouped file browser (**Lossless MOV / DXV3** vs **MP4 / Other**), Arena-style clip name preview button, right-click menus, draggable panels/monitors, and **`🔒 Lock Layout`** button for safe live shows.

### 3. LED Wall Shape Builder & Advanced Output Mapping
- **LED Shape Designer (`LED`):** Real cabinet pitches (`P1.25` to `P10.0`), physical formats (`500×500`, `500×1000`, `600×337.5`, `960×960 mm`), Horizontal/Vertical orientation, **Video Processor Calculator** (NovaStar / Brompton / Colorlight), 1G Ethernet port count (`650,000 px/port`), magnetic cabinet snapping, and signal patching guide.
- **Output Mapping (HDMI & Virtual Output):** Multi-slice selection via `Shift+Click` or marquee drag, per-slice rotation, true 1:1 base video aspect ratio, and **«Show Layer Over Slices»** full-canvas reframing overlay + per-slice test card.

### 4. Live Video Inputs & Wireless Mobile Camera
- **External USB-HDMI Capture Cards:** Elgato, Cam Link, Blackmagic, OBS Virtual Cam, and webcams up to 1080p60.
- **RTMP (Pull & Local Push Server) + RTSP / SRT / HLS** low-latency streaming inputs.
- **Local Network NDI:** Dynamic runtime loading of `Processing.NDI.Lib.x64.dll` (when NDI Tools is installed).
- **Wi-Fi Mobile Camera (iPhone Web App + Android Native App):** Embedded HTTPS server with **100% offline SVG QR code**, WebRTC P2P + automatic firewall-proof **WebSocket Direct** fallback, plus native Kotlin/CameraX Android project (`mobile/android-cam/`).
- **Empty Cell Input Slots:** Right-click any empty clip cell to reserve an external input slot and assign live sources on the fly.

### 5. Native MIDI Control (Akai & Launchpad)
- **Native Akai Profiles** (`APC Mini / mk2`, `APC40 / mkII`, `LPD8 / MPK Mini`) and **Generic 8×8 Launchpad** (Programmer/MK2 & Classic XY) with **LED Pad Feedback** and full **MIDI Learn** in both Studio and LightShow modes.

### 6. LightShow 3D Stage Designer & Multi-Protocol DMX (Art-Net + USB DMX)
- **Interactive 3D Stage Designer (`Escenario 3D`):**
  - **Metric Truss Builder (Optional & Configurable):** Configure horizontal truss bridges, vertical towers/totems, 3D arches, or DJ booths in **real meters** (length, height, X/Z position, Y rotation) before adding them, with quick presets (`Club 8m`, `Festival`, `Chauvet Totems`, `Empty`).
  - **Drag-and-Drop Fixtures:** Drag patched fixtures straight onto the 3D stage with magnetic **Snap-to-Truss**, or drag placed lights anywhere in 3D space.
  - **Right-Click DMX Context Menu on Any 3D Light:** Instantly edit **DMX Universe**, **DMX Address** (`1–512` + auto **Free** slot finder), **Group**, **Invert Pan/Tilt**, **3D Mount** (Hanging / Floor / Totem), and fine `X / Y / Z` coordinates.
- **Multi-Universe Output — Art-Net + USB DMX:**
  - **Chauvet DJ Xpress USB (`efk_hardware.dll`):** Dynamic runtime bridge for **Chauvet DJ Xpress 100 / 512 / 512S / 512 Plus / 1024** (uses ShowXpress's installed `efk_hardware.dll` via WinUSB/FTDI without requiring ShowXpress open, supporting up to 16 universes).
  - **ENTTEC DMX USB Pro / DMXking ultraDMX** (`0x7E 0x06 ... 0xE7` framing).
  - **ENTTEC Open DMX USB / FTDI RS-485** (250,000 baud 8N2 with hardware BREAK + MAB).
  - **Art-Net UDP Multi-Universe** (512 channels per universe).
- **34 Built-in Fixtures + Open Fixture Library + Club & Chauvet Presets:** Includes 10 **Chauvet DJ / Chauvet Pro** fixtures (Intimidator Spot 260/375Z/160 ILS, Beam 140SR, GigBAR Move+ILS, SlimPAR Pro H RGBAW+UV, COLORband PiX-M, Hurricane Haze 4D, Rogue R2X Wash, Maverick MK2 Spot), real **Amber** & **UV** channel output, **Totem Mode / ILS Sync** presets, **Cue List** synced to BPM, **Override Buttons**, **Freeze**, **TAP BPM**, and **Submasters**.

---

## Build from Source

Requirements: **Node.js 22+**, **Rust 1.85+** (`rust-toolchain.toml` pins `1.100.0`).

```powershell
cd desktop
npm install
npm run tauri dev               # development mode
npx tauri build --no-bundle     # release build
```

### Verification

```powershell
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd desktop && npm run check && npm run build
```

## License

**Open Source** under the **MIT** license. See [`LICENSE`](LICENSE).
