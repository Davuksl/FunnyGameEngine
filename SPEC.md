# Technical Specification: FunnyGameEngine Architecture

## 1. System Overview
FunnyGameEngine is a high-performance 3D engine built on Rust, `wgpu`, and `egui`. It features a custom WGSL shader pipeline with multi-render profiles (Normal, RTX CUDA/RT, Cycles Blender Path-Tracing, AMD FidelityFX), Rubikon-inspired multi-substep physics, ragdoll constraints, zero-lag liquid meniscus/wave shaders, and an integrated editor UI.

## 2. Directory Layout & Subsystem Ownership
The engine uses isolated subsystem folders to enable simultaneous multi-agent autonomous engineering without merge collisions:

```
FunnyGameEngine/
├── src/
│   ├── types/          <-- [READ-ONLY] Shared core types, enums, & traits
│   ├── core/           <-- [Antigravity] Graphics, Render pipelines, Shaders
│   ├── physics/        <-- [Antigravity] Rubikon rigid-bodies, joints, ragdolls
│   ├── network/        <-- [OpenCode] Multiplayer replication, sockets, sync
│   ├── audio/          <-- [OpenCode] Spatial sound, sound effects, audio bus
│   ├── maps/           <-- [Codex] World generation, level schemas, GM Construct
│   ├── ui/             <-- [Codex] In-game HUD, tools, editor inspectors
│   ├── main.rs         <-- Application entry point & loop
│   └── lib.rs          <-- Library root & module exports
├── SPEC.md             <-- Architecture specification
├── AGENTS.md           <-- Strict agent rules, boundaries, and test invariants
├── PROMPTS.md          <-- Copy-paste launch prompts for each agent
└── auto_merge.py       <-- Autonomous worktree test & merge daemon
```

## 3. Subsystem Breakdown

### 3.1 Shared Types (`/src/types/`)
- Read-only contract for all branches.
- Houses shared math structures, entity category enums, synchronization packet interfaces (`NetworkSyncPacket`), map generator traits (`MapGenerator`), and editor plugin traits (`EditorPlugin`).

### 3.2 Renderer & Physics (`feat/core`) - Agent 1: Antigravity
- Hardware-accelerated graphics backend (`wgpu`).
- Multi-render profiles (CUDA, RTX RT cores, Cycles path-tracing approximations).
- Rubikon physics solver, substep collision detection, constraints, and joint relaxation.

### 3.3 Networking & Audio (`feat/networking`) - Agent 2: OpenCode
- Peer-to-peer / Client-Server state serialization.
- Packet framing, snapshot interpolation, latency compensation.
- Spatial 3D audio listener/emitter system.

### 3.4 Maps & UI (`feat/maps-ui`) - Agent 3: Codex
- World builder, level formats, GM Construct playground extensions, entity templates.
- Interactive editor UI panels (`egui`), property inspectors, camera gizmos, asset outliner.
