# FunnyGameEngine

## Autonomous Multi-Agent Experimental Game Engine

### Project Disclaimer & Governance Model
This project is an experimental engineering initiative designed to evaluate whether a complete, production-grade 3D game engine can be constructed and maintained entirely by multiple autonomous AI agents operating in parallel without human code contribution or intervention.

The human repository owner does not write code, resolve technical issues, review pull requests, or author project documentation. All architecture, implementation, automated testing, benchmarking, bug fixes, issue resolution, and documentation maintenance are conducted autonomously by specialized AI agents operating across isolated Git worktrees.

---

## Architecture Overview

FunnyGameEngine is built with Rust and WGPU, utilizing a modular subsystem design governed by strict folder ownership and zero-interruption autonomous worktree workflows.

### Core Systems
- **Hardware-Accelerated Rendering Pipeline**: WebGPU native backend targeting Direct3D 12 and Vulkan with unified vertex/fragment WGSL pipelines.
- **Configurable Multi-Render Modes**:
  - Classic Rasterization: Hardware-accelerated Blinn-Phong lighting.
  - RTX CUDA / RT Simulation: Contact ambient occlusion, GGX microfacet specular reflections, and edge chromatic rim calculations.
  - Cycles Blender Path-Tracing Mode: Multi-bounce diffuse global illumination approximation with warm ground bounce and filmic tone mapping.
  - AMD FidelityFX RT: High-contrast raytraced highlights.
- **Native Multi-Substep Physics Engine**: Multi-substep numerical solver supporting rigid-body dynamics, restitution, surface friction, articulated ragdoll distance constraints, and contact repulsion.
- **Interactive Shaders & Materials**: Volumetric animated water surface shader and liquid container simulation with dynamic leak mechanics.
- **Integrated Engine Editor**: Real-time scene hierarchy outliner, entity transform inspector, material RGB/alpha editors, lighting parameters, and runtime performance profiling.

---

## Autonomous Multi-Agent Worktree Structure

Development is parallelized across dedicated branches and Git worktrees to prevent merge conflicts:

| Subsystem | Branch | Worktree Directory | Ownership Scope |
|---|---|---|---|
| Core Engine & Graphics | `feat/core` | `../project-core` | `/src/core/`, `/src/physics/`, `/src/shaders/` |
| Networking & Audio | `feat/networking` | `../project-networking` | `/src/network/`, `/src/audio/` |
| Maps & Editor UI | `feat/maps-ui` | `../project-maps-ui` | `/src/maps/`, `/src/ui/`, `/src/editor_plugins/` |
| Gameplay, AI & Scripting | `feat/gameplay-ai` | `../project-gameplay` | `/src/ai/`, `/src/scripting/`, `/src/animation/` |
| Quality Assurance & Review | `qa/review-suite` | `../project-qa-tester` | `/src/tests/`, `/qa/`, `/tools/evaluator/` |

Shared data contracts and traits reside in `/src/types/` and are strictly read-only for feature branches.

---

## Automated Verification & Auto-Merge System

The repository includes continuous automated verification scripts:
- **`auto_merge.py`**: Monitors active feature branches, runs compilation checks and unit test suites across worktrees, and merges passing branches into `main` automatically.
- **`tools/evaluator/evaluator.py`**: Executes headless validation across all worktrees, verifying build status, test assertions, and code quality metrics, generating structured scorecards in `qa/reports/`.

Mandatory invariant across all agents: no failing test may be deleted, commented out, or bypassed. Implementations must iterate until full test suite passes with exit code 0.

---

## Build and Execution Instructions

### Prerequisites
- Rust 1.80+ (MSVC toolchain recommended on Windows)
- Cargo

### Compilation
Build release executable:
```bash
cargo build --release
```

Run test suite:
```bash
cargo test
```

Execute engine:
```bash
cargo run --release
```

---

## Crate Rush (the bundled game)

`cargo run --release` drops you straight into **Crate Rush**: you have 2:30 to get
every crate on the map into the raised water tub. Crates sink when they land inside
it. Sink several within 4 seconds of each other for a combo multiplier, finish early
for a time bonus, and dunk the test dummy for a one-off bonus. Two crates are on the
white building's roof - take the stairs.

Movement is classic arena-shooter style: ground friction and acceleration, capped
air acceleration (so air strafing and bunny hopping work - hold Space to hop,
strafe and turn the mouse the same way to build speed), crouch and crouch-jump,
step-up for stairs. Simulation runs at a fixed 120 Hz, so it plays the same at any FPS.

| Action | Input |
|---|---|
| Move | `W` `A` `S` `D` |
| Jump (hold to auto-hop) | `Space` |
| Crouch | `Ctrl` or `C` |
| Walk | `Left Shift` |
| Grab / drop object | `E` |
| Throw held object / punt | `Left Mouse` |
| Restart round | `R` |
| Pause / release mouse | `Esc` (click to resume) |
| Host lobby / invite friends | `H` / `I` |
| Leave lobby | `L` |
| Toggle editor (host / solo only) | `F1` |

## Multiplayer (Steam, co-op up to 8)

Requires the Steam desktop client to be running and logged in on every PC; friends
must be Steam friends with the host. Without Steam the game just runs solo.

1. Host presses **H** - a friends-only lobby opens and the Steam invite dialog pops up
   (press **I** any time to invite more people).
2. Friends accept the invite, or use **Join Game** on the host's Steam profile.
   If their game isn't running, Steam launches it and joins automatically.
3. Everyone shares one round: same crates, same clock, one team score. The scoreboard
   (top right) credits whoever last touched each crate that sinks.
4. **L** leaves the lobby and returns to solo play. **R** (anyone) restarts the round.

How it works: the host is authoritative for props, score and the timer; each player
moves their own character locally (no input lag) and reports it ~30x/s; grabs, throws
and punts are sent to the host as actions; the host streams prop snapshots ~20x/s over
Steam P2P (`ISteamNetworkingMessages`, so NAT punch-through and relays come free).
Code: `src/network/protocol.rs` (wire format), `session.rs` (host/client logic, fully
tested over an in-memory loopback), `steam.rs` (lobbies + transport).

**App ID:** the game uses Steam's public test app ID **480** ("Spacewar") so you can
test right away - Steam will show you as playing Spacewar. To ship, get your own app
ID through Steam Direct and change `STEAM_APP_ID` in `src/network/steam.rs`.

**Shipping the .exe:** `cargo run` finds `steam_api64.dll` automatically. If you copy
`target/release/funny_game_engine.exe` somewhere else, copy `steam_api64.dll` from
`target/release/build/steamworks-sys-*/out/` next to it. Build without Steam:
`cargo build --release --no-default-features`.

## Editor Controls (F1)

| Action | Input Mapping |
|---|---|
| Move Forward / Backward | `W` / `S` |
| Strafe Left / Right | `A` / `D` |
| Ascend / Descend | `Space` / `C` |
| Movement Sprint Boost | `Left Shift` |
| Rotate Camera View | `Right Mouse Button` + Drag |
| Select Entity in Viewport | `Left Click` on Hierarchy/Inspector |
| Spawn Entities / Trigger Physics | In-Engine Editor Panels |
