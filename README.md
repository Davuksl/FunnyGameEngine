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

## Control Reference

| Action | Input Mapping |
|---|---|
| Move Forward / Backward | `W` / `S` |
| Strafe Left / Right | `A` / `D` |
| Ascend / Descend | `Space` / `C` |
| Movement Sprint Boost | `Left Shift` |
| Rotate Camera View | `Right Mouse Button` + Drag |
| Select Entity in Viewport | `Left Click` on Hierarchy/Inspector |
| Spawn Entities / Trigger Physics | In-Engine Editor Panels |
