# AGENTS.md: Autonomous Multi-Agent Worktree Guidelines

## 1. Strict Folder Ownership Table

| Agent | Git Branch | Worktree Directory | Permitted Write Folders |
|---|---|---|---|
| **Antigravity** | `feat/core` | `../project-core` | `/src/core/`, `/src/physics/` |
| **OpenCode** | `feat/networking` | `../project-networking` | `/src/network/`, `/src/audio/` |
| **Codex** | `feat/maps-ui` | `../project-maps-ui` | `/src/maps/`, `/src/ui/` |

### ⚠️ Shared Core Interfaces: `/src/types/`
- **READ-ONLY**: No agent may modify `/src/types/` without an approved cross-agent architecture proposal.
- All agents implement the traits and types declared in `/src/types/`.

---

## 2. STRICT RULES & MANDATORY INVARIANTS

### 🔴 RULE 1: NEVER Delete or Skip Failing Tests
- Agents must **NEVER** delete existing tests, comment out test assertions, mark tests with `#[ignore]`, or alter test expectations just to pass.
- When a test fails, you **MUST** identify the bug in your implementation and iterate in a repair loop until all tests pass legitimately.
- Every new feature must be accompanied by comprehensive unit and integration tests under its respective folder.

### 🔴 RULE 2: Boundary Integrity
- Agents must **NEVER** modify or touch files outside their assigned folders.
- Do not modify files in sibling agent domains. If an API is required from another agent, consume it via the shared interfaces defined in `/src/types/`.

### 🔴 RULE 3: Build & Verification Loop
- Before committing to your worktree branch, you must run:
  ```bash
  cargo check --all-targets
  cargo test
  cargo build
  ```
- If any check or test fails, **loop and fix** until 100% clean exit code 0.

### 🔴 RULE 4: Clean Commits
- Commit messages must clearly state the subsystem touched, e.g.:
  - `feat(networking): implement UDP packet serialization and delta compression`
  - `feat(maps): add sandbox tile generator for GM Construct`
  - `feat(core): add raytraced refraction calculation to liquid shader`
