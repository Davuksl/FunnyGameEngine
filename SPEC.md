# Technical Specification: FunnyGameEngine Comprehensive Architecture

## 1. System Overview
FunnyGameEngine is a modular, high-performance next-generation 3D game engine.
It uses an autonomous multi-agent worktree architecture where agents run continuously and independently without human interruption.

## 2. Expanded Multi-Agent Subsystem Matrix

To scale into a full engine without merge conflicts, the codebase is split into dedicated functional domains:

| Subsystem Domain | Dedicated Worktree | Branch | Primary Permitted Write Directories |
|---|---|---|---|
| **Core & Graphics** (Antigravity) | `../project-core` | `feat/core` | `/src/core/`, `/src/physics/`, `/src/shaders/` |
| **Networking & Audio** (Nemotron / OpenCode Dev) | `../project-networking` | `feat/networking` | `/src/network/`, `/src/audio/` |
| **Maps, World & Editor UI** (Codex / GPT-6 Luna) | `../project-maps-ui` | `feat/maps-ui` | `/src/maps/`, `/src/ui/`, `/src/editor_plugins/` |
| **Engine Assets, AI & Scripting** | `../project-gameplay` | `feat/gameplay-ai` | `/src/ai/`, `/src/scripting/`, `/src/animation/` |
| **QA, Tester & Reviewer** (OpenCode QA / Silent Tester) | `../project-qa-tester` | `qa/review-suite` | `/src/tests/`, `/qa/`, `/tools/evaluator/` |

### ⚠️ Immutable Shared Contracts: `/src/types/`
- **READ-ONLY**: No agent may modify `/src/types/` without multi-agent contract consensus.
- All modules communicate strictly via traits and data structs defined in `/src/types/`.

---

## 3. Autonomous Continuous Execution Model
- **No Human Intervention**: Agents must never pause to ask the user confirmation questions, permission, or styling preferences. They make sound technical decisions autonomously, implement features, write unit tests, and commit.
- **Autonomous QA & Rating Loop**: The dedicated QA agent (OpenCode Tester) continuously pulls the latest builds, runs automated headless tests, benchmarks performance (FPS, memory, draw calls), inspects code quality, and writes structured rating reports to `qa/reports/`.
