# GT3 Cup Racer

A deterministic GT3 Cup time-trial racing game built with Rust and [Bevy](https://bevyengine.org/), playable in the browser via WebAssembly and natively on desktop.

**Play in browser:** <https://wpanas.github.io/gt3-cup-racer/>

[![CI](https://github.com/wpanas/gt3-cup-racer/actions/workflows/ci.yml/badge.svg)](https://github.com/wpanas/gt3-cup-racer/actions/workflows/ci.yml)
[![Deploy to GitHub Pages](https://github.com/wpanas/gt3-cup-racer/actions/workflows/pages.yml/badge.svg)](https://github.com/wpanas/gt3-cup-racer/actions/workflows/pages.yml)

---

## Features

- **Deterministic Racing Physics (`crates/sim`)** — Pure-Rust simulation with weight transfer, slip-angle tire grip, trail-braking rotation, and catchable oversteer.
- **Ghost Lap System** — Records and interpolates your personal best lap so you can race your own ghost, persisted automatically across sessions.
- **Procedural Visuals & Audio** — Real-time skidmarks, tire smoke, brake lights, and synthesized engine/tire audio.
- **Data-Driven Car Design** — Proportions, aero kit, PBR paint, and procedural racing livery configured in [`assets/car_design.json`](assets/car_design.json), with an interactive Car Studio viewer.
- **Cross-Platform** — Compiles to `wasm32-unknown-unknown` for WebGL2/WebAssembly in the browser and native desktop (macOS Metal / Linux).

---

## Controls

| Key | Action |
| --- | --- |
| `W` / `↑` | Throttle |
| `S` / `↓` | Brake / Reverse |
| `A` / `D` or `←` / `→` | Steer |
| `C` | Cycle camera preset (`Overview`, `Wide`, `Close`) |
| `R` | Restart session |
| `M` | Mute / unmute audio |

---

## Running Locally

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (stable toolchain)
- For web builds:
  ```sh
  rustup target add wasm32-unknown-unknown
  cargo install trunk
  ```
- On Linux (for native builds), install Bevy's system dependencies (`libasound2-dev`, `libudev-dev`, `libx11-dev`, `libwayland-dev`, `libxkbcommon-dev`, `pkg-config`).

### Play in Browser (WASM)

```sh
./scripts/run-web.sh
```

Then open <http://127.0.0.1:8080>.

### Play Native Desktop

```sh
./scripts/run-native.sh
```

### Car Studio (Live Livery & Design Viewer)

```sh
./scripts/car-studio.sh
```

---

## GitHub Pages Deployment

Deployment is automated via [`.github/workflows/pages.yml`](.github/workflows/pages.yml) on every push to `main` (and can also be triggered manually via `workflow_dispatch`).

To enable it on GitHub for `wpanas/gt3-cup-racer`:

1. Go to **Settings → Pages** in the repository.
2. Under **Build and deployment**, set **Source** to **GitHub Actions**.
3. Push to `main` (or run the **Deploy to GitHub Pages** workflow from the **Actions** tab).

---

## Development & Verification

```sh
# Fast simulation + clippy + telemetry benchmark (< 2s)
./scripts/check.sh fast

# Full workspace tests, clippy, and wasm32 check
./scripts/check.sh full

# Build the release-ready WASM bundle into dist/
./scripts/check.sh web
```

---

## Project Structure

```text
├── crates/
│   ├── sim/                 # Pure-Rust deterministic physics, track, ghost & bot telemetry
│   └── game/                # Bevy 0.20.1 rendering, HUD, camera, audio & persistence
├── assets/
│   └── car_design.json      # Car proportions, aero, materials & livery config
├── scripts/                 # Build, check, dev-server & video-proof scripts
├── .github/workflows/       # CI and GitHub Pages deployment workflows
├── index.html               # Trunk WASM entry page
└── Trunk.toml               # Trunk build & local dev-server config
```

---

## License

Licensed under the [GNU Affero General Public License v3.0 or later](LICENSE) (`AGPL-3.0-or-later`).
