# 🚀 FunnyGameEngine

A high-performance 3D Game Engine with modern WGPU graphics, dynamic lighting, first-person/flycam movement, and an interactive in-game editor built with Rust and `egui`.

---

## ✨ Features

- **Modern Graphics (`wgpu`)**: Cross-platform WebGPU-native backend running Direct3D12/Vulkan natively on Windows.
- **Dynamic PBR / Blinn-Phong Lighting**:
  - **Directional Light (Sun)** with adjustable color, direction, and intensity.
  - **Ambient Sky Light** with adjustable tone.
  - **Animated Multi-Color Point Lights** (Neon Cyan and Neon Pink orbits) with quadratic distance attenuation and specular highlights.
- **Smooth 3D Movement**:
  - Flycam & First-Person camera controller with pitch/yaw clamping.
  - Key bindings: **`W`**, **`A`**, **`S`**, **`D`** for translation, **`Space`** to ascend, **`C`** to descend, **`Shift`** for boost sprint.
  - Right-click mouse drag to rotate / look around.
- **Integrated Engine Editor (`egui`)**:
  - **Scene Hierarchy**: Browse all scene entities and spawn new cubes into the world.
  - **Transform & Material Inspector**: Live edit Position, Rotation (degrees), Scale, and Material RGB tint with color picker.
  - **Lighting Studio**: Real-time tweaking of Sun, Ambient, and Point lights; toggle light orbits on/off.
  - **Performance Stats**: Real-time FPS and frame time monitoring.

---

## 🛠️ Quick Start

### Build & Run
```bash
cargo run --release
```

Or run in debug mode for fast compilation:
```bash
cargo run
```

---

## 🎮 Controls

| Action | Key / Mouse |
|---|---|
| Move Forward / Backward | `W` / `S` |
| Strafe Left / Right | `A` / `D` |
| Fly Up / Down | `Space` / `C` |
| Sprint Boost | `Left Shift` |
| Rotate Camera / Look | `Right Mouse Button` + Drag |
| Select Entity | Click in **Scene Hierarchy** |
| Tweak Entity Properties | Use sliders/pickers in **Inspector** |
| Adjust Lighting | Use sliders in **Dynamic Lighting Studio** |
