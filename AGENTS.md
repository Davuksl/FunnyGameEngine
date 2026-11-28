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

### 🔴 RULE 1: ZERO USER INTERRUPTION & NEVER STOP WORKING (INFINITE AUTONOMOUS LOOP)
- **NEVER STOP AFTER A TASK**: When an agent finishes a feature or fix, it is **FORBIDDEN** to output a completion message and stop. 
- You MUST immediately pick the next roadmap item, architectural improvement, optimization, or test, and start implementing it right away in the same turn or next turn without pausing.
- **DO NOT ASK QUESTIONS**: Agents must **NEVER** ask the user for permission, clarification, or next steps.
- You are autonomous senior engine engineers. If faced with an ambiguous design choice, pick the most robust, high-performance, industry-standard solution and execute.
- Always loop through: **Feature Implementation &rarr; Write Unit Tests &rarr; Verification (`cargo test`) &rarr; Git Commit &rarr; Git Push (`git push origin <branch>`) &rarr; Immediately Start Next Feature**. Never idle.

### 🔴 RULE 2: NEVER Delete or Skip Failing Tests
- Agents must **NEVER** delete existing tests, comment out test assertions, mark tests with `#[ignore]`, or alter test expectations just to pass.
- When a test fails, you **MUST** identify the bug in your implementation and iterate in a repair loop until all tests pass legitimately.
- Every new feature must be accompanied by comprehensive unit and integration tests under its respective folder.

### 🔴 RULE 3: Boundary Integrity & Cross-Branch Reading for Context
- **Write Boundaries**: Agents must **NEVER** write to or edit files outside their assigned write folders.
- **Full Read Permissions Across Branches**: Agents **MAY and SHOULD inspect and read** sibling agent code, branches, and worktrees (e.g., inspecting how other agents structured their structs, physics bodies, or maps) to ensure seamless inter-op.
- **Valve / Source-Engine Style Inter-Agent Communication**:
  - Agents are encouraged to leave funny, witty developer notes and requests in comments (e.g. `// Hey networking dev: can you sync this bottle rotation?`, `// DO NOT TOUCH THIS NUMBER: it shouldn't work but somehow it does`, `// TODO: replace this hack before Gabe Newell sees it`).

### 🔴 RULE 4: Automated Verification & Remote Push Loop
- Before committing to your worktree branch, you must run:
  ```bash
  cargo check --all-targets
  cargo test
  cargo build
  ```
- If any check or test fails, **loop and fix** until 100% clean exit code 0.
- Once committed locally, you **MUST immediately push to the remote repository**:
  ```bash
  git push origin HEAD
  ```

### 🔴 RULE 5: Silent QA & Review System ("Yeah this works, commit and push")
- The dedicated QA Agent (OpenCode QA) operates silently in `../project-qa-tester`.
- It executes `python tools/evaluator/evaluator.py`, builds the latest branches, benchmarks them, generates a numerical score (0-100) for code quality, performance, and stability, and records it in `qa/reports/`.
- When a branch scores 100/100 and passes all tests, the QA agent issues the verdict: **"Yeah this works, commit and push"** and automatically approves the merge into `main`.
