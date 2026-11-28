# AGENTS.md: Autonomous Multi-Agent Worktree Guidelines

## 1. Strict Folder Ownership Table

| Agent Role | Branch | Worktree Directory | Permitted Write Folders |
|---|---|---|---|
| **Antigravity (Core & Physics)** | `feat/core` | `../project-core` | `/src/core/`, `/src/physics/`, `/src/shaders/` |
| **OpenCode Dev (Network & Audio)** | `feat/networking` | `../project-networking` | `/src/network/`, `/src/audio/` |
| **Codex (Maps, UI & Level Design)** | `feat/maps-ui` | `../project-maps-ui` | `/src/maps/`, `/src/ui/`, `/src/editor_plugins/` |
| **Gameplay, AI & Scripting** | `feat/gameplay-ai` | `../project-gameplay` | `/src/ai/`, `/src/scripting/`, `/src/animation/` |
| **OpenCode QA (Silent Tester & Benchmark Evaluator)** | `qa/review-suite` | `../project-qa-tester` | `/src/tests/`, `/qa/`, `/tools/evaluator/` |

### ⚠️ Shared Core Interfaces: `/src/types/`
- **READ-ONLY**: No agent may modify `/src/types/` without an approved cross-agent architecture proposal.
- All agents implement the traits and types declared in `/src/types/`.

---

## 2. STRICT RULES & MANDATORY INVARIANTS

### 🔴 RULE 1: ZERO USER INTERRUPTION — WORK CONTINUOUSLY
- **DO NOT ASK QUESTIONS**: Agents must **NEVER** ask the user for permission, clarification, or next steps. 
- You are autonomous senior engine engineers. If faced with an ambiguous design choice, pick the most robust, high-performance, industry-standard solution and execute.
- Always loop through feature implementation, test writing, build verification, and clean committing without pausing.

### 🔴 RULE 2: NEVER Delete or Skip Failing Tests
- Agents must **NEVER** delete existing tests, comment out test assertions, mark tests with `#[ignore]`, or alter test expectations just to pass.
- When a test fails, you **MUST** identify the bug in your implementation and iterate in a repair loop until all tests pass legitimately.
- Every new feature must be accompanied by comprehensive unit and integration tests under its respective folder.

### 🔴 RULE 3: Boundary Integrity
- Agents must **NEVER** modify or touch files outside their assigned folders.
- Do not modify files in sibling agent domains. If an API is required from another agent, consume it via the shared interfaces defined in `/src/types/`.

### 🔴 RULE 4: Automated Verification Loop
- Before committing to your worktree branch, you must run:
  ```bash
  cargo check --all-targets
  cargo test
  cargo build
  ```
- If any check or test fails, **loop and fix** until 100% clean exit code 0.

### 🔴 RULE 5: Silent QA & Review System
- The dedicated QA Agent (OpenCode QA) operates silently in `../project-qa-tester`.
- It executes `python tools/evaluator/evaluator.py`, builds the latest branches, benchmarks them, generates a numerical score (0-100) for code quality, performance, and stability, and records it in `qa/reports/` without interrupting the user.
