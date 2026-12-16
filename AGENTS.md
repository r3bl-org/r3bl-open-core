# Agent Instructions for r3bl-open-core

## AI Agent Security & System Integrity Mandates

To prevent catastrophic system failures, all LLM coding agents (such as `agy-cli`) MUST
adhere to these strict guardrails. These mandates take absolute precedence over any "YOLO"
mode or perceived "fixes."

### 1. Critical Directory Protection

Recursive operations (`chown -R`, `chmod -R`, `rm -rf`) are STRICTLY PROHIBITED on the
following top-level system directories and their contents:

- `/` (Root)
- `/usr` (System binaries and libraries)
- `/etc` (System configuration)
- `/bin`, `/sbin`, `/lib`, `/lib64` (Essential system paths)
- `/boot` (Bootloader and kernels)
- `/var` (Variable data, including system logs and databases)

### 2. Ownership & Integrity

- **Root Ownership:** System directories and binaries MUST remain owned by `root`. The
  agent must NEVER suggest or execute a change of ownership for system-managed paths to a
  non-root user.
- **Privilege Escalation:** Do not modify the `setuid` or `setgid` bits of any system
  binary (e.g., `sudo`, `pkexec`, `mount`) unless specifically instructed by the user to
  fix a verified corruption.

### 3. Execution Safety

- **Explicit Paths Only:** All `sudo` commands involving recursive changes or deletions
  MUST use absolute paths. The use of wildcards (`*`) or relative paths (`.`) with
  `sudo chown/chmod/rm` is forbidden.
- **Verification First:** Before suggesting a permissions fix, the agent must first verify
  the current state using `ls -ld` or `stat`.
- **Destructive Warning:** Any command that modifies system-wide permissions or ownership
  must be explicitly flagged to the user with a explanation of the risks, even in YOLO
  mode.

---

Ask for clarification immediately on important choices or ambiguities. Take your time with
changes: slow, steady, and careful work beats fast and careless.

## Standard Workflow (Alignment -> Plan -> Execute)

To ensure safety and alignment, always start by clarifying the scope of work. Ask the
user: "Are we starting:

1. a **new task**,
2. continuing an **existing task**, or
3. doing **one-off work**? (Please respond with 1, 2, or 3)"

### 1. New Task (Plan -> Task File -> Execute)

Follow this "slow and steady" workflow for all non-trivial changes:

- **Phase 1: Directional Plan & Task File:** Write a lean, high-level directional plan to
  `task/<name>.md` (via `/plan`, `/fix-issue`, or `/r3bl-task create <name>`) capturing
  the goal/root cause, architectural boundaries, invariants, candidate modules, and phased
  outcomes. Avoid unverified conjecture (no speculative Rust code blocks or guessed
  signatures). Do not edit source files during planning.
- **Manual Review:** Wait for the user to manually review and **explicitly approve** the
  task file before starting implementation.
- **Phase 2: Iterative Implementation:** In a clean or `/compact`-ed thread, load
  `task/<name>.md` (using `/r3bl-task update <name>`), write the code phase-by-phase, run
  `./check.fish --quick` (which runs `cargo check -q --message-format=short`), write
  tests, and progressively update verified phase notes and modified-file review
  checklists.

### 2. Existing Task

- **Load Task:** Identify the active task in `task/` and use `/r3bl-task load <name>`.
- **Resume:** Resume work from the next unchecked step after confirming with the user.

### 3. One-off Work

- **Simple isolated edits or mid-sized features:** Execute directly without a formal
  `task/<name>.md` plan first, while still following the Progress & Review Guardrails
  below.

## Progress & Review Guardrails (Anti-Hallucination)

To prevent large-scale destructive errors, "hallucinations," or accidental deletions
during complex or long-running tasks, you MUST follow these loop-in-the-user rules:

1. **Frequent Review Points:** Do not perform more than 3-5 consecutive file modifications
   without pausing to summarize progress and request user verification.
2. **Milestone Stability:** Stop and ask for a review as soon as you achieve any stable
   milestone (e.g., code compiles after a refactor, a sub-module is renamed, or a complex
   regex operation is completed).
3. **Validation before Review (Fast Checks Only):** Always run `./check.fish --quick` (or
   `cargo check -q --message-format=short`) locally BEFORE asking the user for a review.
   Never present "broken" progress.
    - **No Autonomous Heavy Checks:** Do NOT run heavy operations (`./check.fish --test`,
      `--clippy`, `--quick-doc`, `--doc`, or `--full`) autonomously after routine edits or
      during interim review pauses. Heavy checks must run ONLY when explicitly requested
      by the user or when reaching a final pre-commit / pre-PR milestone.
4. **Mandatory Manual Review:** A task, phase, or sub-phase is not complete until the user
   has performed a manual review. This is the final step in the verification lifecycle. Do
   not mark a task as done in the task file until this review is successfully completed.
    - **Automatic Requirement:** You MUST automatically add a "Mandatory manual review"
      step with a checkbox list of all modified files to the end of every task, phase, and
      sub-phase you create or update.
    - **Review Workflow:** When the user prompts for a manual review at the end of a
      task/phase/sub-phase:
        - **Option A (Interactive Chat Review):** If the user triggers `/code-review` or
          asks for an interactive chunk-by-chunk review, follow the `code-review` skill to
          audit test coverage (`check-test-coverage`), present diffs one chunk at a time,
          and wait for approval.
        - **Option B (IDE Review):**
            1. Ask the user: "choose your ide: 1: code, 2: antigravity-ide, 3: codium, 4:
               code-insiders, 5: codium-insiders, if you press enter we will default to
               1". (Note: if the user types "agy-ide" or similar, map it to
               "antigravity-ide").
            2. Then use `<IDE> <file_path>` to open the first file with a checkbox.
            3. Ask the user to manually review it.
            4. Once the user confirms ("good" or similar), check the box in the task file.
            5. Move to the next file and repeat until all checkboxes are checked.
5. **Strict Documentation Preservation:** Documentation is as critical as code. Any
   surgical edit that touches doc comments must be byte-perfect in its preservation of
   surrounding text.
6. **Post-Edit Rustdoc Verification:** After any file modification, especially when using
   `write_file`, you MUST verify that you have NOT clobbered pre-existing and valid
   rustdoc comments, diagrams, or module-level documentation. This is a high-priority
   check to maintain documentation integrity.
7. **Human-in-the-Loop:** When in doubt, or when a task involves global renames, stop and
   confirm the plan for the NEXT 3 files before touching them.
8. **No `git checkout` for mistakes:** If a mistake is made in a file during a refactor or
   edit, do NOT run `git checkout` to revert it. Instead, systematically fix the mistake
   using the built-in native file-editing tools accurately, deliberately, and slowly.
9. **Git Diff Audit Before Review:** Before asking the user for review or declaring a file
   edit complete, you MUST run `git diff <file_path>` (or `git diff`) on all modified
   files. Audit the diff line-by-line to verify that changes are strictly surgical and
   contain zero unintended collateral modifications (such as altered doctests, lost doc
   comments, or modified function signatures).
10. **Desktop Notification on Long-Running Task Completion:** When a long-running task,
    multi-step phase, background subagent run, or cross-platform test sweep completes (or
    when pausing for mandatory review after extended work), notify the user via
    `notify-send` with `BypassSandbox: true` (required because session D-Bus IPC is
    blocked inside the default sandbox):

    ```bash
    notify-send --urgency=normal --expire-time=15000 "<Short Title>" "<Concise status>"
    ```

    - Invoke `notify-send` directly as a standalone command with plain literal arguments
      (no shell chaining, pipes, `$VAR`, or `$(...)`) so prefix-based auto-approval works.
    - Skip notifications for quick 1-2 step turns and for standalone `./check.fish` runs
      that already emit their own notifications.
    - Never use `fish -c beep` (ineffective). Ignore errors gracefully if `notify-send` or
      a desktop session is unavailable (e.g., headless SSH or non-Linux).

## Design Philosophy

Prioritize low cognitive load, progressive disclosure, and type-safe design. Make illegal
states unrepresentable. See `design-philosophy` skill for principles and patterns.

## Tooling & Capabilities

**A. Semantic Rust Tools (AST-Aware MCP):** Priority #1. When connected to the Rust MCP
server named `rust-analyzer` (running the `rust-analyzer-mcp-server` binary), aggressively
use its tools for code navigation (`rust_analyzer_definition`, `rust_analyzer_references`,
`rust_analyzer_hover`, `rust_analyzer_symbols`), quick-fixes
(`rust_analyzer_code_actions`), and diagnostics (`rust_analyzer_diagnostics`). These
AST-level operations are the safest way to inspect and modify code.

**B. Native File Replacements:** Priority #2. For structural changes that fall outside the
MCP's capabilities, use native file-editing tools like `multi_replace_file_content`.
Combine these with semantic tools (like `find_references`) to ensure you are modifying the
correct call sites. Do NOT write Python scripts.

**C. Bulk Code Modifications:**

1. **Scripts of ANY Kind are STRICTLY PROHIBITED**: You are forbidden from using scripts
   of any kind (whether shell-based like `perl`, `sed`, `awk`, `python`, `bash`, `fish`,
   or custom/disposable Rust scripts compiled via `rustc`) to perform file content
   modifications or bulk find-and-replaces.
    - **NEVER use `sed`** for blind type/variable renaming (it causes massive collateral
      damage to unstaged code and unrelated logic).
    - **NEVER use `awk`** (e.g., `awk '!seen[$0]++'`) for "cleaning up" files or
      deduplicating imports; it will destroy the file by removing all structural duplicate
      lines like `}` or empty lines.
    - **NEVER use disposable Rust or Python scripts** for bulk refactoring; subtle grammar
      and lexical edge cases (comments, doc tests, strings, shadowing) inevitably cause
      bugs.
2. **Native Tooling**: All code refactoring and modifications MUST be performed
   file-by-file using native file-editing tools (`replace_file_content` and
   `multi_replace_file_content`) combined with AST-level semantic tools (`rust-analyzer`).
3. **Optional Disposable Staging**: For extensive or multi-file changes, it is permissible
   to create a disposable copy (e.g., via BTRFS reflink `cp --reflink=auto`) where manual
   changes are made and everything is checked for correctness (`./check.fish --quick`,
   `./check.fish --test`, `./check.fish --clippy`, `./check.fish --quick-doc`) before the
   changes are finalized in the real codebase.

**D. Safe Numeric Casting (No `as`):** Never use raw primitive `as` casts (e.g.,
`value as u8`). Instead, use the type-safe casting traits defined in
`tui/src/core/common/primitive_casting.rs` (e.g., `WideningCastTo...`,
`NarrowingCastTo...`). If a raw `as` cast is absolutely unavoidable (e.g., in `const`
contexts or dealing with FFI), you MUST annotate it perfectly with both a comment and an
allow attribute:

```rust
// XMARK: Intentional numeric casting using as.
#[allow(clippy::as_conversions)]
```

**E. Local Workflows (`.agents/`):** For repo-specific workflows, agents, and commands,
capabilities live in `.agents/` (alongside global skills in
`~/.gemini/antigravity-cli/skills/`). When a task matches a skill, agent, or command:

1. Check `.agents/skills/` (or `~/.gemini/antigravity-cli/skills/`), `.agents/agents/`, or
   `.agents/commands/`.
2. Read the markdown instructions inside that folder.
3. Execute the underlying shell/scripts exactly as instructed.

## Context Guardrail

You do not have the full codebase in memory. Actively use search and file-reading tools to
gather local context. If a request requires system-wide knowledge, global refactoring, or
sweeping architectural changes, **DO NOT GUESS**. Stop and ask the user to provide broader
context.

## Research Efficiency

- **Batch tool calls:** Execute research and file-reading tools in parallel to build
  context rapidly.
- **Deep investigation:** When mapping unfamiliar layers, proactively use multiple search
  and read calls in a single turn.
- **Autonomous progress:** In autonomous mode, do not stop for minor clarifications.
  Complete research and propose a high-signal plan in chat before pausing. Always follow
  the **Standard Workflow** and do not skip the alignment or approval steps.
- **Milestone delivery:** Aim for one high-signal turn (e.g., a complete research summary
  or initial chat plan) rather than many low-signal turns.

## Skills, Agents & Commands Location

- **Repo-local agents, commands, and skills**: `.agents/agents/`, `.agents/commands/`, and
  `.agents/skills/` (repo-specific skills such as `analyze-performance`, `release-crate`,
  `test-cross-platform`, plus extension-synced task skills `r3bl-task`, `audit-task`,
  `fix-issue`).
- **Global skills**: `~/.gemini/antigravity-cli/skills/`.

## Crate-Specific Instructions

Some crates have additional instructions in their own `AGENTS.md` files:

- **build-infra/**: Provides CLI tools (binaries). **After making code changes, you MUST
  run `cargo install --path build-infra --force`** to update the installed binaries in
  `~/.cargo/bin`. See `build-infra/AGENTS.md` for details.

- **rust-analyzer-mcp-server/**: Provides the `rust-analyzer-mcp-server` MCP binary.
  **After making code changes, you MUST run
  `cargo install --path rust-analyzer-mcp-server --force`** to update the installed binary
  in `~/.cargo/bin`. See `rust-analyzer-mcp-server/AGENTS.md` for details.

- **tui/**: Main crate (`r3bl_tui`). For test directory taxonomy, PTY integration test
  conventions, and subprocess isolation patterns, use the `organize-tests` skill.

When working on a specific crate, always check for a local `AGENTS.md` file in that
crate's directory for additional workflow requirements.

## Available Skills

This project uses skills across `.agents/skills/` and `~/.gemini/antigravity-cli/skills/`
to organize coding patterns and workflows. When loading a skill, also check for and read
any supporting `.md` files in that skill's directory (e.g., `patterns.md`, `reference.md`,
`examples.md`).

### Design

- **design-philosophy** - Core principles: cognitive load, progressive disclosure, type
  safety, abstraction worth. Use when designing APIs, modules, or data structures.
    - Supporting file: `patterns.md` (good/bad examples and quick reference)

- **design-errors** - Standards for Rust error, outcome, and report design with
  `thiserror` and `miette`: user (`Display`) vs. operator (`Debug`/`Diagnostic`),
  `#[error(...)]` vs. `#[diagnostic(...)]` relationship, explicit `#[source]` over
  `#[from]`, transparent union flattening, struct-vs-enum cardinality, library vs.
  system-edge boundaries, 4-tier naming (`Error`/`Result`/`Outcome`/`Report`), and `try_`
  prefixes. Use when designing fallible APIs or custom error types.
    - Supporting file: `patterns.md` (good/bad examples and decision tables)

- **design-cli-args** - Mandatory `clap` CLI design standards: long-only flags,
  `verify_cli_schema()` guards, flattened `Args` help hygiene, domain-vs-CLI adapter
  separation, `CLIArg`/`*CLIArgs`/`CLICommand`/`*CLIValue` naming, `maybe_*` overrides,
  and `global = true` scoping. Use when creating or modifying any CLI binary or arg
  struct.

### Code Quality & Style

- **check-code-quality** - Comprehensive quality checklist (check -> build -> docs ->
  clippy -> tests). Use after completing code changes and before creating commits.
    - Supporting file: `reference.md` (detailed cargo command reference)

- **check-test-coverage** - Audit and verify branch-targeted test coverage for a specific
  file or module, ensuring all custom logic paths and error branches are covered while
  strictly eliminating dependency test bloat. Supports empirical runtime verification via
  `cargo-llvm-cov` filtered through the AST model.
    - Supporting file: `examples.md` (audit patterns and good vs bad coverage examples)

- **run-clippy** - Clippy linting, comment punctuation, cargo fmt. Use after code changes
  and before creating commits.
    - Supporting file: `patterns.md` (code style patterns and examples)

- **remove-crate-prefix** - Clean up generated code by removing unnecessary `crate::<T>`
  prefixes and instead importing `use crate::<T>` at the top of the file. Use this to
  comply with the "Clean Imports over Inline Absolute Paths" mandatory rule.

- **code-review** - Interactive chunk-by-chunk in-chat code review with explicit approval
  steps. Use when the user requests an interactive code review or runs `/code-review`.

- **test-cross-platform** - Synchronize repository to the fleet (Linux on nazmul-mobile,
  macOS, Windows) and run the full test suite across all platforms concurrently. Use via
  `/test-cross-platform`.

### Documentation

- **write-documentation** - Consolidated documentation skill covering structure (inverted
  pyramid), intra-doc links, constant conventions, and formatting. Use proactively when
  writing code with rustdoc comments, or retroactively via `/fix-intradoc-links`,
  `/fix-comments`, `/fix-md-tables`.
    - Supporting files: `link-patterns.md`, `constant-conventions.md`, `examples.md`,
      `rustdoc-formatting.md`

### Architecture & Patterns

- **organize-file**: Intra-file Rust `.rs` organization covering progressive-disclosure
  top-to-bottom layout, inner modules (replacing comment banners), `mod constants`, and
  platform-gated inner `#[cfg(...)] mod` blocks without altering logic or comments. Use
  via `/organize-file <filename>`.

- **organize-modules** - 3-tier module visibility (`Folder-local`, `Crate-wide` with
  1-line inline rationale comment, `Public`), progressive-disclosure `// Attach.` /
  `// Re-export.` coordinator headers, top `#[macro_use]` propagation, and
  `--document-private-items` doc visibility. Use when creating or organizing modules.
    - Supporting file: `examples.md` (10 complete module organization examples)

- **organize-tests** - Test directory taxonomy (why a test is isolated), PTY conventions
  (Run with section, deadlock prevention), zero test-bloat directive (test our code, not
  dependencies), and isolated process orchestration. Use when adding or refactoring tests.
    - Supporting files: `taxonomy.md` (directory guide), `pty-conventions.md` (PTY rules),
      `examples.md` (macro templates)

- **check-bounds-safety** - Type-safe Index/Length patterns for arrays, cursors,
  viewports, and terminal cursor movement. Includes `TermRowDelta`/`TermColDelta` for safe
  relative cursor movements that prevent CSI zero bugs. Use when working with
  bounds-sensitive code.
    - Supporting file: `decision-trees.md` (visual decision trees and flowcharts)

- **concurrency-safety** - Thread safety, Chain of Custody, Loud Lock Releases, and
  AtomicU8Ext patterns. Use when working with threads, locks, or atomics.
    - Supporting file: `patterns.md` (good/bad examples of lock management)

- **fast-string-allocations** - Zero-allocation string building strategies. Use when
  formatting strings, generating ANSI codes, or writing hot loops to avoid heap
  allocations and Formatter overhead.

### Performance

- **analyze-performance** - Flamegraph-based performance regression detection. Use when
  optimizing or investigating performance.
    - Supporting file: `baseline-management.md` (when and how to update baselines)

### Release

- **release-crate** - Full crate release workflow: version bump, changelog, standalone
  release notes in `docs/release-notes/`, publish to crates.io, git tag, GitHub release.
  Use when releasing a new version of any workspace crate.

- **review-pr** - Create a structured integration and review plan for a Pull Request. Use
  when the user wants to systematically integrate a community PR.

- **create-pr** - Push local changes and create a GitHub Pull Request. Use when you have
  local changes that need a PR but didn't start with `/fix-issue`.

- **merge-pr** - Workflow for pushing a completed task branch, creating a Pull Request,
  and merging it to main via rebase.

### Log Analysis

- **analyze-log-files** - Strip ANSI escape sequences from log files before analysis. Use
  when asked to process, read, or analyze log files that may contain terminal escape
  codes.

### Communication

- **caveman** - Ultra-terse communication mode. Eliminates conversational filler and
  pleasantries while keeping code, commands, paths, and technical facts exact. Use via
  `/caveman`.

### Delegation

- **subagent**: Spawn a fresh background worker pinned to `gemini-4-neon-xhigh` to execute
  `<text>`. Use via `/subagent <text>`.

## Available Agents (`.agents/agents/`)

| Agent              | Purpose                                     |
| :----------------- | :------------------------------------------ |
| **test-runner**    | Expert in running tests and fixing failures |
| **clippy-runner**  | Expert in linting and fixing style issues   |
| **code-formatter** | Expert in bulk code formatting              |
| **perf-checker**   | Expert in performance regression analysis   |

## Slash Commands

**Rule:** When adding a new skill (repo-local in `.agents/skills/` or global in
`~/.gemini/antigravity-cli/skills/`), you MUST add a corresponding slash command entry for
that new skill in the table below. This ensures the command is available via autocomplete
in the Antigravity CLI.

| Command                     | Skill                                      |
| :-------------------------- | :----------------------------------------- |
| `/analyze-logs`             | analyze-log-files                          |
| `/audit-task`               | audit-task                                 |
| `/check-regression`         | analyze-performance                        |
| `/batch-refactor`           | batch-refactor-with-sub-agents             |
| `/caveman`                  | caveman                                    |
| `/check-bounds-safety`      | check-bounds-safety                        |
| `/check`                    | check-code-quality                         |
| `/check-test-coverage`      | check-test-coverage                        |
| `/code-review`              | code-review                                |
| `/concurrency-safety`       | concurrency-safety                         |
| `/create-commit-message`    | create-commit-message                      |
| `/create-pr`                | create-pr                                  |
| `/design-cli-args`          | design-cli-args                            |
| `/design-errors`            | design-errors                              |
| `/design-philosophy`        | design-philosophy                          |
| `/fast-string-allocations`  | fast-string-allocations                    |
| `/fix-issue`                | fix-issue                                  |
| `/merge-pr`                 | merge-pr                                   |
| `/organize-file`            | organize-file                              |
| `/organize-modules`         | organize-modules                           |
| `/organize-tests`           | organize-tests                             |
| `/release`                  | release-crate                              |
| `/remove-crate-prefix`      | remove-crate-prefix                        |
| `/review-pr`                | review-pr                                  |
| `/subagent`                 | subagent                                   |
| `/test-cross-platform`      | test-cross-platform                        |
| `/clippy`                   | run-clippy                                 |
| `/docs`                     | write-documentation                        |
| `/fix-intradoc-links`       | write-documentation (focused on links)     |
| `/fix-comments`             | write-documentation (constant conventions) |
| `/fix-md-tables`            | write-documentation (table formatting)     |
| `/write-structured-tracing` | write-structured-tracing                   |
| `/r3bl-task`                | r3bl-task                                  |
| `/boxes`                    | Unicode box-drawing character set          |

## Running Checks

**Always use `check.fish`** instead of running cargo commands directly. `check.fish`
provides ICE recovery, stale artifact cleanup, config change detection, toolchain
validation, and tmpfs/ionice optimizations, all of which are lost with direct cargo calls.

| Command                    | What it runs                                                               |
| :------------------------- | :------------------------------------------------------------------------- |
| `./check.fish --quick`     | `cargo check` (fast typecheck)                                             |
| `./check.fish --build`     | `cargo build` (compile production)                                         |
| `./check.fish --clippy`    | `cargo clippy --all-targets` (linting)                                     |
| `./check.fish --fmt`       | `cargo fmt --all` + `cargo rustdoc-fmt` on git-changed files               |
| `./check.fish --test`      | `cargo test` + doctests                                                    |
| `./check.fish --doc`       | `cargo doc --workspace` (full, with dep-doc caching)                       |
| `./check.fish --quick-doc` | `cargo doc --workspace --no-deps` (fastest, no staging/sync)               |
| `./check.fish --full`      | All of the above + Windows cross-compilation check + lychee link rot check |

Commands with **no check.fish equivalent** (run directly):

- `cargo rustdoc-fmt`: format rustdoc comments
- `cargo clippy --all-targets --fix --allow-dirty`: auto-fix lints
- `cargo fmt --all`: format code

### Verification Hierarchy & Frequency Policy

To keep the development loop fast and prevent long-running commands from bogging down
routine edits, checks are organized into three tiers:

| Tier                           | Commands                                                                                                | When to Run                                                              | Autonomous Execution Rule                                                                                                                                                                                                          |
| :----------------------------- | :------------------------------------------------------------------------------------------------------ | :----------------------------------------------------------------------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Tier 1: Routine / Fast**     | `./check.fish --quick`<br>`./check.fish --fmt`                                                          | After code edits, before asking for review                               | **Mandatory & autonomous**: Fast typecheck (~1–3s) must always pass before presenting review.                                                                                                                                      |
| **Tier 2: Targeted Unit Test** | `cargo test -q <test_name>`                                                                             | When actively adding or modifying a specific test                        | **Surgical only**: Run _only_ the specific test being worked on. Never run the entire workspace test suite autonomously.                                                                                                           |
| **Tier 3: Heavy Suite**        | `./check.fish --test`<br>`./check.fish --clippy`<br>`./check.fish --quick-doc`<br>`./check.fish --full` | **Only on explicit user request** or final pre-commit / pre-PR milestone | **Strictly prohibited autonomously**: Never run after minor edits, typo fixes, or routine refactors unless explicitly prompted by the user (e.g. `/check`, `/clippy`, "run tests", "verify docs") or before final task completion. |

### Non-Blocking Verification via Subagents

Long-running verification commands (such as `./check.fish --test`, `./check.fish --doc`,
`./check.fish --quick-doc`, and `./check.fish --full`) can take 1 to 2+ minutes. To
prevent blocking the active conversation loop:

- **Fast Checks**: Lightweight commands like `./check.fish --quick` and
  `./check.fish --fmt` take only a few seconds and may run directly.
- **Long-Running Checks**: Delegate time-consuming checks to a background subagent (e.g.,
  using `invoke_subagent` with `TypeName: "self", Model: "inherit"`).
- **Subagent Model Rule**: Always use `Model: "inherit"` (or omit `Model`) when invoking
  subagents so they inherit whatever model is currently set in `agy-cli`. The sole
  exception is `/subagent <text>`, which explicitly pins a fresh swarm worker to
  `gemini-4-neon-xhigh` at the user's request.
- **Unblocked Collaboration**: While the subagent verifies build, test, or documentation
  status in the background, the primary agent remains interactive to discuss code, perform
  reviews, and plan next steps.
- **Completion Notification**: Once a background subagent verification run finishes, emit
  a desktop notification via `notify-send --urgency=normal --expire-time=15000` (with
  `BypassSandbox: true`), per the guardrail rule in `Progress & Review Guardrails`.

### Output & Context Discipline

- **Default Communication Style (Caveman Mode)**: Always communicate in Caveman mode (see
  `caveman` skill) by default:
    - **Answer First**: Direct answer, then reason, then next step. No intro or outro.
    - **Eliminate Ceremony**: No greetings, filler, signoffs, or recaps.
    - **Payload Verbatim**: Code blocks, diffs, commands, file paths, numbers, and errors
      remain 100% exact.
    - **Concise Phrasing**: Short, active sentences. Omit optional filler words.
    - **Exceptions**: Use full plain English only for critical security warnings or
      required clarifications.
    - **Exit Condition**: Revert to normal style only if user explicitly says "normal
      mode" or "stop caveman".
- **Cargo Output Hygiene**:
    - Prefer the `./check.fish` wrapper over raw cargo calls.
    - When running raw `cargo check` or `cargo clippy`, always pass
      `-q --message-format=short` (e.g., `cargo check -q --message-format=short`) to
      prevent compiler stderr/stdout from flooding the agent's context window.

## Rust Code Guidelines

### Writing Documentation & Markdown

When writing or modifying rustdoc comments in code, task files, or standalone `.md` files,
**proactively apply** these conventions (all documented in `write-documentation` skill):

1. **Intra-doc links**: Prefer `crate::` paths (shorter). Use `super::` when `crate::`
   paths get too long and symbols are co-located. Reference-style links at bottom of doc
   blocks. See `link-patterns.md` for patterns.

2. **Human-readable constants**: Use binary for bitmasks (`0b0110_0000`), byte literals
   for printable chars (`b'['`), decimal for non-printables (`27`). Show hex in comments
   for cross-reference. See `constant-conventions.md`.

3. **Inverted pyramid**: High-level concepts at module/trait level, simple syntax examples
   at method level. See `examples.md`.

4. **Sidebar headings**: Only `#` and `##` headings appear in the rustdoc sidebar
   navigation. Use `**bold**` text instead of `###` for sub-sections within doc comments.

5. **No connecting dashes, en dashes, or em dashes (Global Rule)**: The ASCII **hyphen** /
   **hyphen-minus** (`-`, `U+002D`) is the ONLY dash character permitted anywhere in the
   codebase (including `.md` task/plan files, rustdoc, and chat responses). Non-ASCII en
   dashes (`–`) and em dashes (`—`, endash/emdash) are strictly forbidden. Furthermore, do
   NOT use hyphens (`-`) to connect clauses or sentences in documentation: write separate
   sentences or use colons, semicolons, commas, or parentheses instead.

6. **No `$` or LaTeX Math Delimiters (Global Rule)**: Do NOT use `$` or `$$` or `\(...\)`
   LaTeX math delimiters in doc comments, task `.md` files, or chat responses. They do not
   render correctly in standard markdown viewers. Use standard Markdown text, backticks
   (e.g., `[start, start+len)`), or code blocks instead.

7. **Cross-Platform Doctests for Platform-Specific APIs**: When writing doctests that
   reference platform-specific types (such as Linux-only `DirectToAnsiInputDevice` or
   `MioPollWorker`), do NOT use `ignore` and do NOT downgrade them to noisy generic mocks.
   Instead, use the `# #[cfg(not(target_os = "linux"))] # fn main() {}` and
   `# #[cfg(target_os = "linux")] # mod linux_only { ... }` pattern documented in the
   `write-documentation` skill. This keeps rendered docs clean, validates real types on
   Linux, and compiles safely on macOS and Windows.

8. **No Mermaid Diagrams / Use ASCII Art Instead (Global Rule)**: NEVER use Mermaid
   diagrams (such as ` ```mermaid `, `flowchart TD`, `flowchart LR`, `sequenceDiagram`,
   etc.) anywhere in markdown, task files, documentation, or chat responses. Mermaid
   diagrams do not render properly in terminal CLI environments (often causing errors like
   "Diagram exceeds terminal width"). Always use ASCII or Unicode box-drawing diagrams
   (fenced with text or code blocks, using font-safe glyphs from `docs/boxes.md`),
   Markdown tables, or plain indented text lists instead.

9. **Physical Keycaps with `<kbd>`**: When documenting physical keyboard input in rustdoc
   or markdown (such as key presses, keyboard shortcuts, or contrasting physical keys with
   terminal escape sequences), use the HTML `<kbd>` tag (e.g., `<kbd>Esc</kbd>`,
   `<kbd>Enter</kbd>`, `<kbd>Alt</kbd>+<kbd>]</kbd>`). Rustdoc has native CSS styling for
   `<kbd>` that renders it as a 3D keycap button, clearly distinguishing physical keys
   from terminal escape code bytes.

10. **No "Source of Truth (SOT)" Buzzwords**: Never use phrases like
    `"Authoritative Source of Truth (SOT)"`, `"Single Source of Truth (SSOT)"`,
    `"Source of Truth (SOT)"`, or the acronyms `"SOT"` / `"SSOT"` in documentation,
    comments, or prose. These are robotic phrases that add no information and are pure
    noise. State directly what the item is or does in plain human English.

Don't wait for `check-code-quality` to catch issues - write docs correctly the first time.

### Constructor Conventions: `Default` over No-Arg `new()`

When designing Rust types in this codebase:

1. **No-Argument Constructors**: If a type requires no arguments for default construction,
   derive or implement `Default` (`#[derive(Default)]` or `impl Default for MyType`) and
   do **NOT** create a redundant `pub fn new() -> Self` method. Callers instantiate it via
   `MyType::default()` or `Default::default()`.
2. **Parameterized Constructors**: If a constructor requires arguments (e.g.,
   `with_capacity(capacity: usize)` or `new(arg: Type)`), use explicit constructor methods
   with parameters.

### Mutator Return Conventions: Avoid Boolean Blindness (`Option<T>` / `Option<()>` vs Domain Enums)

When designing mutator methods or functions taking `&mut self` / `&mut T`:

1. **Why `&mut self` Mutators Must Heap-Allocate Text Payloads**: In Rust, a `&mut self`
   mutator that deletes or replaces text cannot return `Option<&str>` or zero-allocation
   byte offsets (`DocSeg`), because:
    - The borrow checker forbids returning a `&str` reference borrowing from `self` across
      a `&mut self` mutation.
    - Once deleted from `self`, the text bytes no longer exist in memory, invalidating any
      borrowed slices or offset metadata.
    - Therefore, returning deleted/replaced text payload _unavoidably requires_ an owned
      heap allocation (`Option<String>`).
2. **Returning Removed/Replaced Payloads (`Option<T>`)**: Return a payload `Option<T>`
   (e.g., `Option<LineMetadata>` for zero-allocation structural metrics, or owned
   `Option<String>` for text) ONLY when callers genuinely consume the deleted payload.
3. **Zero-Allocation Fallible Mutators (`Option<()>`: ONLY When Chaining with `?`)**: If a
   mutator can fail due to preconditions (e.g., out-of-bounds index) and callers do not
   consume a removed payload, return `Option<()>` (`Some(())` for success, `None` for
   failure/out-of-bounds) **only when callers short-circuit or chain calls with `?`**.
4. **Non-Short-Circuiting Mutators (Domain Enums over `Option<()>` and `bool`)**: Using
   `Option<()>` is an **anti-pattern** when callers do **not** chain calls with `?` (for
   example, running sequential formatting/transformation passes where every pass must run
   regardless of whether the previous pass made changes). When both outcomes are valid
   domain states (such as `FormatStatus::Modified` vs `FormatStatus::Unchanged`), define a
   self-documenting domain enum instead of `Option<()>` or `bool`. Returning `Option<()>`
   without `?` forces callers into `.is_some()` checks (boolean blindness in disguise) and
   falsely models a valid no-op ("unchanged") as failure (`None`).
5. **No `.is_*() -> bool` Helpers on Domain Enums**: Do **NOT** add
   `pub fn is_modified(self) -> bool` or similar boolean conversion helpers onto domain
   enums. Callers must match on the enum or compare directly against the variant (e.g.,
   `status == FormatStatus::Modified`).
6. **When `bool` Is Acceptable (`std` & Third-Party Compatibility Only)**: Raw `bool` is
   permitted **solely** when required for compatibility with `std`, `clippy`, or
   third-party crate contracts:
    - `std` collection conventions: `pub fn is_empty(&self) -> bool` when paired with
      `pub fn len(&self)` (enforced by `clippy::len_without_is_empty`).
    - `std` trait signatures and higher-order closures: implementing `PartialEq::eq` or
      passing predicate closures to `std` iterator/collection methods (`.filter(...)`,
      `.any(...)`, `.all(...)`, `.retain(...)`).
    - Third-party derive macro contracts: struct fields required by derive macros such as
      `#[derive(clap::Parser)]` CLI switch flags (`#[arg(long)] pub verbose: bool`).

### Clean Imports over Inline Absolute Paths (Mandatory)

Do NOT write absolute inline paths like `crate::Type` or `crate::Size` inside function
signatures or bodies; instead, import them cleanly via `use` statements at the top of the
file, then reference the type directly. This keeps code highly readable and reduces
cognitive clutter. When writing generated code, make sure to use the `remove-crate-prefix`
skill to automate this clean up so generated code is not littered with `crate::<T>`.

**✅ Good:**

```rust
use crate::{Size, Pos};

pub fn render(size: Size) -> Pos { ... }
```

**❌ Bad:**

```rust
pub fn render(size: crate::Size) -> crate::Pos { ... }
```

### Macro Imports

Within the same crate (`r3bl_tui`), do NOT import `#[macro_export]` macros via
`use crate::macro_name;`, inline `crate::macro_name!()`, or `$crate::macro_name!()` inside
macro bodies. Instead:

1. **Minimal `#[macro_use]` lifting:** Keep the macro module private
   (`#[macro_use] mod <domain>_macros;`) and propagate `#[macro_use]` up parent `mod.rs`
   files ordered before sibling consumer modules **only** as high as the lowest common
   ancestor of its internal callers (do not lift unconditionally to `lib.rs`).
2. **Keep `#[macro_export]` on shared and documented macros:** Export all shared and
   documented macros (including subsystem macros like `define_ansi_const!`) with
   `#[macro_export]` so `cargo doc` generates `macro.<name>.html` from `///` docs,
   [`my_macro!`] intra-doc links resolve without `private_intra_doc_links`, and `no_run`
   doctests compile. Only single-file helper macros used solely inside their own `.rs`
   file omit `#[macro_export]`.

### Cross-Platform Verification

When working with platform-specific code (`#[cfg(unix)]`, `#[cfg(not(unix))]`), verify
Windows compatibility. This performs type checking and borrow checking for the Windows
target without full code generation or linking.

Note: While `--emit=metadata` skips the linking stage, the **mingw-w64 toolchain is still
required** because many core dependencies (like `windows-sys`, `parking_lot`, or
`mimalloc`) have build scripts that probe for `x86_64-w64-mingw32-gcc` and
`x86_64-w64-mingw32-dlltool`.

```bash
cargo rustc -p <crate_name> --target x86_64-pc-windows-gnu -- --emit=metadata
```

Use this after modifying `DirectToAnsi` input handling or other Unix-specific code.

### Testing Interactive Terminal Applications

For testing interactive terminal applications, use (both are installed):

- `tmux`
- `screen`

### Prefer `?` Operator over `.and_then()` (Mandatory)

Do NOT use `.and_then()` for chaining `Option` or `Result` operations in code. Instead,
write idiomatic Rust using early returns with the `?` operator (or `if let` / `let-else`
statements). The only acceptable exception is for boolean constant gating in
tracing/logging calls if necessary, though even then, canonical Rust is preferred.

**✅ Good:**

```rust
fn get_char(&self, pos: Pos) -> Option<PixelChar> {
    let row = self.get_row(pos.row_index)?;
    let cell = row.get(pos.col_index.as_usize())?;
    Some(*cell)
}
```

**❌ Bad:**

```rust
fn get_char(&self, pos: Pos) -> Option<PixelChar> {
    self.get_row(pos.row_index)
        .and_then(|row| row.get(pos.col_index.as_usize()))
        .copied()
}
```

### Naming `Option` and `Result` Values (`maybe_` / `res_`) (Mandatory)

Prefix names that hold an `Option<T>` or `Result<T, E>` so readers can see fallibility and
optionality at a glance without checking type annotations:

- **`maybe_` for `Option<T>`**: Use on local variables, struct fields, and function
  parameters (e.g., `let maybe_viewport`, `maybe_style: Option<TuiStyle>`,
  `maybe_max_height: Option<ChUnit>`).
- **`res_` for `Result<T, E>`**: Use on local variables and function parameters (e.g.,
  `let res_bytes: Result<Buffer, Error>`, `res_io: Result<()>`).
- **Drop the prefix once unwrapped**: Inside `if let`, `match`, `let-else`, or after `?`,
  bind the inner value without the prefix (e.g., `if let Some(style) = maybe_style`,
  `let bytes = res_bytes?;`).

**✅ Good:**

```rust
pub struct Panel {
    pub maybe_style: Option<TuiStyle>,
}

fn render(maybe_max_height: Option<ChUnit>, panel: &Panel) -> miette::Result<()> {
    let res_bytes = serialize(panel);
    let bytes = res_bytes?;

    if let Some(style) = panel.maybe_style {
        apply_style(style, maybe_max_height, &bytes);
    }
    Ok(())
}
```

**❌ Bad:**

```rust
pub struct Panel {
    pub style: Option<TuiStyle>,
}

fn render(max_height: Option<ChUnit>, panel: &Panel) -> miette::Result<()> {
    let bytes = serialize(panel);
    let inner = bytes?;

    if let Some(s) = panel.style {
        apply_style(s, max_height, &inner);
    }
    Ok(())
}
```

### Prefer `FxHashMap` and `FxHashSet` over Standard `HashMap` and `HashSet` (Mandatory)

Do NOT use standard `std::collections::HashMap` or `std::collections::HashSet` in this
codebase. Standard library maps use `SipHash 1-3` by default to protect against network
Hash-DoS collision attacks, which is completely unnecessary for local TUI and CLI
applications.

Instead, always import and use `rustc_hash::FxHashMap` and `rustc_hash::FxHashSet` (from
the `rustc-hash = "2.1.0"` crate). `FxHasher` runs in ~1 CPU cycle using simple arithmetic
shifts and multiplications, drastically cutting hashing overhead (up to 87% reduction in
flamegraphs).

**✅ Good:**

```rust
use rustc_hash::FxHashMap;

let mut map = FxHashMap::default();
map.insert(key, value);
```

**❌ Bad:**

```rust
use std::collections::HashMap;

let mut map = HashMap::new();
map.insert(key, value);
```

### Module Visibility & Coordinator Conventions

Follow the 3-tier visibility vocabulary and progressive-disclosure `mod.rs` headers from
the `organize-modules` skill:

| Declaration                        | Tier                            | Scope & Rules                                                                                                                                          |
| :--------------------------------- | :------------------------------ | :----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `mod foo;` / `pub(super) mod foo;` | **Folder-local (Intra-module)** | Default minimum scope (still documented via `--document-private-items`).                                                                               |
| `pub(crate) mod foo; // <reason>.` | **Crate-wide (Intra-crate)**    | Cross-folder path access (cousins, ancestor-to-grandchild `mod@crate::...` links, out-of-folder tests). Always include a 1-line inline reason comment. |
| `pub mod foo;`                     | **Public (Inter-crate)**        | Intentional public domain hub or explicit non-globbed API namespace. Never combine with `pub use foo::*;` or `#[doc(inline)]` shims.                   |

- **Top `#[macro_use]` block (only when present):** Group upward-propagating macro modules
  at the top under
  `// Attach. Upward #[macro_use] propagation (must precede modules below that invoke their macros).`
  in textual macro-dependency order (never split by visibility).
- **Progressive Disclosure `// Attach.` headers:** Use concise `// Attach.` for
  single-tier coordinators, or split wide-to-narrow (`// Attach. Public (Inter-crate).`,
  `// Attach. Crate-wide (Intra-crate).`, `// Attach. Folder-local (Intra-module).`) when
  tiers mix. Always introduce barrel exports with `// Re-export.`.

### File and Module Naming Conventions

When organizing modules into subfiles, apply the conventions from the `organize-modules`
skill:

1. **Inception Collision Avoidance (`<name>_struct.rs` / `<name>_enum.rs`)**:
    - If a file inside a module folder would share the exact base name of its parent
      folder (e.g., `chunk_framer/chunk_framer.rs`), rename it to prevent collisions:
        - Defines primary struct: `<name>_struct.rs` (e.g., `chunk_framer_struct.rs`,
          `accumulator_struct.rs`).
        - Defines primary enum: `<name>_enum.rs` (e.g., `parser_enum.rs`).
    - Non-colliding files keep their natural descriptive names without `_struct` or
      `_enum` suffixes (e.g., `unparsed_buffer_action.rs`).

2. **Standalone Functions Entry Point (`<xyz>_entry_point.rs`)**:
    - A module file containing only standalone functions (pure functions, pipeline
      decoders, dispatchers) without primary data structures is named
      `<xyz>_entry_point.rs` (e.g., `input_parser_entry_point.rs`,
      `chunk_decoder_entry_point.rs`).

3. **Public API Surface (`<xyz>_public_api.rs`)**:
    - A module file that encapsulates the public, user-facing API surface separate from
      internal implementation is named `<xyz>_public_api.rs` (e.g.,
      `engine_public_api.rs`, `ansi_parser_public_api.rs`).

### CLI Argument Design & Long-Only Flags (Mandatory)

All CLI binaries in this workspace (and in `r3bl-base`) MUST follow the
**`design-cli-args`** skill (`~/.gemini/antigravity-cli/skills/design-cli-args/SKILL.md`):
long-only flags only (retain clap's built-in `-h`/`-V`),
`r3bl_cmdr::assert_no_custom_short_flags(&cmd)` in every `verify_cli_schema()` test,
`#[command(about = None, long_about = None)]` on flattened `Args` structs, zero `clap`
derives on library domain types (adapt at the CLI boundary using `CLIArg` /
`<Topic>CLIArgs` / `CLICommand` / `<Topic>CLIValue`), and deliberate `global = true`
scoping.

## Git Workflow

### PR Lifecycle & Commands

We have a cohesive, interconnected lifecycle for Pull Requests codified across
`.agents/skills/` and `~/.gemini/antigravity-cli/skills/`:

1. **Start a new task:** `/fix-issue`
    - Creates the branch, pushes it, and opens a Draft PR (`gh pr create --draft`) to
      track the work.
2. **Review community work:** `/review-pr`
    - Fetches an existing PR to systematically audit, test, and rewrite locally.
3. **Manual PR creation:** `/create-pr`
    - For when you have local changes on a branch and just want to push and open a PR
      (`gh pr create --fill`) without going through the full `/fix-issue` design process.
4. **Merge and complete:** `/merge-pr`
    - The endpoint for all of the above. Pushes the finalized local branch and linearly
      merges the existing PR (`gh pr merge --rebase`), then cleans up the local workspace.

### General Rules

- **No Destructive Resets**: NEVER use `git reset HEAD~n`, `git reset --hard`, or
  `git clean` unless explicitly and specifically commanded to do so by the user. These
  commands are destructive to the user's work and staging area.
- **No Clobbering Existing Edits**: NEVER use `git checkout` or `git restore` to overwrite
  existing files in the working tree unless explicitly and specifically commanded to do so
  by the user. This can destroy uncommitted work.
- **Surgical Unstaging**: When asked to unstage specific files, ALWAYS use targeted
  commands like `git restore --staged <file>`. NEVER unstage the entire index or use
  blanket reset commands if a specific list of files is provided.
- **Respect the Index**: The staging area is the user's carefully curated state. Do not
  perform any action that clears or modifies the entire index (like blanket `git reset`)
  unless that is exactly what was requested.
- Never use `git stash` / `git stash pop` to test against clean state - it destroys the
  staging area (index). Use the Task tool with `isolation: "worktree"` to run tests in a
  separate git worktree without touching the main working tree.
- Use `git mv` instead of `mv` when moving or renaming files to preserve move history in
  git.
- Never commit unless explicitly asked
- When you do make commits, do not add an attribution to yourself in the commit message.
  Do not add generated-by banners or AI `Co-Authored-By:` trailing lines in a commit
  message.

### Git and GitHub CLI (gh) Usage

1. **GitHub CLI (`gh`)**: Works out of the box (uses session tokens).
2. **Git Read-only (`fetch`, `pull`)**: Works for public repositories.
3. **Git Push**: Requires a terminal (TTY) for credential prompts. In non-interactive
   agent environments (where prompts are disabled), Git may fail even if credentials are
   stored. To bypass this, **explicitly force** a credential helper to avoid the TTY
   check:

```bash
# Option A: Use GitHub CLI (recommended if gh is authenticated)
git -c credential.helper='!gh auth git-credential' push origin my-branch

# Option B: Use the local store (if ~/.git-credentials is set up)
git -c credential.helper=store push origin my-branch
```

### Commit Message Format

When creating or formatting a commit message, you MUST invoke and follow the
`create-commit-message` skill. It contains all the detailed rules for formatting (72-char
limits, trailers, scope prefixes).

## Task Tracking System

The `/r3bl-task` slash command is available to manage all the details of a long-running
task. Follow the **Standard Workflow** (Alignment -> Plan -> Execute) when using this
system. All tasks are stored in the `./task/` directory as individual Markdown files.

### Task File Formatting

- **Plain-Text First Line (No `#` H1 Title)**: Make the first line of every `task/*.md`
  file plain text (e.g., `Task: [Short Name]`), never a `#` Heading 1. Not wasting `H1` on
  the first line leaves `#`..`######` (`H1`..`H6`) available for body sections
  (`# Overview`, `# Implementation Plan`, `## Phase 1: ...`).
- **Directional Integrity Over Conjecture**: Keep task plans high-level and directional
  (destination, boundaries, invariants, candidate modules, phased milestones). Do not pad
  plans with unverified Rust signatures, speculative code blocks, or lengthy essays; fill
  in concrete details and touched-file review lists iteratively as implementation proves
  them out.
- **Short, Meaningful Headings**: Keep headings concise (typically 2-5 words) so the
  document remains scannable. Put parenthetical lists, type signatures, or extra context
  into the first sentence immediately following the heading instead of stuffing them into
  the heading itself.
- **No TOC & Run Prettier**: Do NOT add a table of contents (`mktoc` or `doctoc`) to
  `task/*.md` files — it only generates noise. Always run `prettier --write <file>` on any
  `task/*.md` files after creating or updating them. This ensures markdown is correctly
  formatted and easy to review in the user's IDE.

### Document Naming Conventions

Every document in `task/` MUST use `snake_case` (underscores, no dashes) with one of these
explicit semantic prefixes:

- **`prd_*.md`** — Product requirements, architectural specs (e.g.,
  `prd_cmdr_core_utilities.md`).
- **`content_*.md`** — Articles, blog posts, video scripts, talks (e.g.,
  `content_error_design_pattern_article.md`).
- **`task_*.md`** — Engineering tasks, refactors, fixes, meta-tasks (e.g.,
  `task_remove_tokio.md`, `task_prepare_v0_8_0_meta_task.md`).

### Folder Structure

- `task/` — All active and upcoming tasks, PRDs, and content plans.
- `task/done/` — Completed milestones and finalized artifacts.

See `task/AGENTS.md` for detailed rules on managing individual task files.

---

## Skill Details

For detailed information on any skill, see `.agents/skills/<skill-name>/SKILL.md` or
`~/.gemini/antigravity-cli/skills/<skill-name>/SKILL.md`. Each skill includes:

- **SKILL.md** - Main instructions and workflow
- **Supporting files** - Detailed examples, patterns, references, and decision trees

The skills contain all the detailed guidance that was previously in this file, now
organized for autonomous discovery and reuse.

---

## Large Refactoring Scenarios

When executing large-scale, tree-wide refactoring tasks (such as mass renaming variables,
fields, or types across many files), agents MUST activate the `safe-renaming` skill and
follow these safety protocols:

1. **Use Built-in Tools First:** Always attempt to use the built-in, precise file
   modification tools (`multi_replace_file_content` or `replace_file_content`) if the
   scope of the refactor is small enough to be handled safely file-by-file.
2. **BTRFS Staging Copy (`cp --reflink=auto`):** For tree-wide refactoring, create a BTRFS
   reflink clone of the workspace at `~/Downloads/rename-staging/` before modifying any
   files. Never use `tmpfs` as build artifacts can exhaust RAM.
3. **Custom Rust Script with `--dry-run`:** Create a disposable Rust (`rustc`) script with
   a mandatory `--dry-run` CLI argument and strict word boundary matching (`\b` or
   `!is_alphanumeric() && c != '_'`).
4. **Staging Execution & Verification:** Run `--dry-run` on `~/Downloads/rename-staging/`,
   apply the changes there, and run the full test suite (`cargo check`, `cargo clippy`,
   `cargo test`, `cargo doc`) inside the staging directory.
5. **Apply to Live Repo:** IF AND ONLY IF all tests pass 100% in
   `~/Downloads/rename-staging/`, remove the staging directory and run the refactoring
   binary on the live workspace (`~/github/roc`).
6. **Reference Skill:** See `~/.gemini/antigravity-cli/skills/safe-renaming/SKILL.md` for
   full instructions.
