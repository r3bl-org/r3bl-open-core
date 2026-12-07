---
name: check-code-quality
description: Run comprehensive Rust code quality checks including compilation, linting, documentation, and tests. Use after completing code changes and before creating commits.
---

# Rust Code Quality Checks

## When to Use

- When user explicitly invokes `/check` or says "check code quality", "run quality
  checks", "make sure code is good", etc.
- Before creating commits or opening pull requests (final milestone verification)
- After completing an entire task or major feature phase (with user confirmation)

> [!IMPORTANT] **Do NOT run this skill or its heavy checks (`--test`, `--clippy`,
> `--quick-doc`, `--full`) after minor or routine edits.** For routine edits and interim
> review points, run ONLY fast checks (`./check.fish --quick` and `./check.fish --fmt`).
>
> **ALWAYS pass `BypassSandbox: true` to `run_command` whenever executing `./check.fish`**
> (for all flags, whether run directly or inside a background subagent). Networked tests,
> `lychee`, `star-history`, `$HOME` fish shell state, and tmpfs/build tooling require
> running outside the default sandbox.

## Non-Blocking Execution via Subagents

Long-running verification commands (such as `./check.fish --test`, `./check.fish --doc`,
`./check.fish --quick-doc`, and `./check.fish --full`) can take multiple minutes. To keep
the primary conversation responsive and unblocked:

1. **Always Bypass Sandbox for `check.fish`**: Every `./check.fish` invocation via
   `run_command` MUST set `BypassSandbox: true`, including fast checks and commands
   delegated to subagents.
2. **Fast Synchronous Checks**: Lightweight checks like `./check.fish --quick` (fast
   typecheck) and `./check.fish --fmt` take only a few seconds and can run directly in the
   conversation (with `BypassSandbox: true`).
3. **Long-Running Checks via Subagent**: Delegate time-consuming checks to a background
   subagent using `invoke_subagent` with `TypeName: "self", Model: "inherit"`, and
   instruct the subagent to run `./check.fish` with `BypassSandbox: true`.
4. **Continuous Collaboration**: While the subagent runs tests or builds docs in the
   background, the primary agent remains completely free to converse, review diffs, answer
   questions, or plan next steps with the user.

## Quick Approach (Recommended)

Run the comprehensive check script with `BypassSandbox: true`, which handles everything
automatically:

```bash
./check.fish --full
```

This runs **all checks** in order: typecheck → build → clippy → tests → doctests → docs

**Benefits of using `check.fish --full`:**

- **ICE recovery**: Automatically cleans cache and retries on Internal Compiler Errors
- **Toolchain escalation**: If ICE persists, escalates to `rust-toolchain-update.fish` to
  find a stable nightly
- **Config change detection**: Auto-cleans stale artifacts when Cargo.toml or toolchain
  changes
- **Performance optimized**: Uses tmpfs, ionice, and parallel jobs for speed

### Other check.fish Commands

For granular control, use individual commands:

| Command                    | What it runs                                           |
| :------------------------- | :----------------------------------------------------- |
| `./check.fish --quick`     | `cargo check` (fast typecheck)                         |
| `./check.fish --build`     | `cargo build` (compile production)                     |
| `./check.fish --clippy`    | `cargo clippy --all-targets` (linting)                 |
| `./check.fish --fmt`       | `cargo fmt` + `cargo rustdoc-fmt` on git-changed files |
| `./check.fish --test`      | `cargo test` + doctests                                |
| `./check.fish --doc`       | `cargo doc --no-deps` (quick docs)                     |
| `./check.fish --quick-doc` | `cargo doc --no-deps` (fastest, no staging/sync)       |
| `./check.fish --full`      | All of the above + lychee link rot check               |

## Step-by-Step Approach (Alternative)

If you need more control or want to run checks manually:

### 1. Fast Typecheck

```bash
./check.fish --quick
# (runs: cargo check)
```

Quickly verifies the code compiles without generating artifacts.

### 2. Compile Production Code

```bash
./check.fish --build
# (runs: cargo build)
```

Ensures production code builds successfully.

### 3. Review & Format Rustdoc Comments

Review rustdoc comments on modified files using a strict **two-pass order**:

1. **Pass 1 (Rust `std` lib baseline):** Make sure rustdoc prose, structure, and sections
   are written in the style of the Rust standard library (`std::fs::File`,
   `std::process::Command`, `std::vec::Vec`, `std::sync::MutexGuard`):
    - Separate 1-sentence summary paragraph describing what the item *is* (or *does* for
      methods and functions).
    - Calm, plain declarative follow-up sentences with explicit subjects (no dense
      parenthetical run-on summaries).
    - Explicit drop and lifecycle semantics where applicable.
    - Standard Rustdoc sections (`# Examples`, `# Errors`, `# Panics`, `# Safety`).
2. **Pass 2 (R3BL conventions overlay):** Apply the `write-documentation` skill on top of
   that `std` baseline (reference-style intra-doc links at the bottom of each comment
   block, no connecting dashes/en dashes/em dashes, backticked wire/OS acronyms vs. plain
   prose initialisms, pedagogical links like `[RAII]`, `<kbd>` tags, font-safe Unicode
   diagrams, inverted pyramid) and run `cargo rustdoc-fmt` (or `./check.fish --fmt`).

### 4. Generate Documentation

```bash
./check.fish --quick-doc
# (runs: cargo doc --no-deps, directly to serving dir - fastest for iteration)
```

Verify there are no documentation build warnings or errors. Use `--quick-doc` for fast
feedback during development. Use `--doc` for final verification before commits (includes
staging/sync).

If there are link warnings, use the `/fix-intradoc-links` command to resolve them.

**Heading Anchor (Slug) Integrity**: If you modified any heading text (e.g.,
`# My Heading`), the automatically generated HTML anchor (e.g., `#my-heading`) will
change.

- **Identify Changes**: Look for changed headings in git-dirty files.
- **Proactive Search**: Use `grep_search` to find any existing links (e.g.,
  `path#old-slug`) that point to the old anchors and update them.
- **Validation**: While `cargo doc` warns about many broken fragments, proactive searching
  prevents "orphan" links in external documentation or complex intra-doc paths.

**CRITICAL: Never remove intra-doc links to fix warnings.** When you encounter:

- Unresolved link to a symbol → Fix the path using `crate::` prefix (see
  `write-documentation` skill)
- Unresolved link to a test module → Add `#[cfg(any(test, doc))]` visibility (see
  `organize-modules` skill)
- Unresolved link to a platform-specific module → Use
  `#[cfg(all(any(test, doc), target_os = "..."))]`

Links provide refactoring safety - `cargo doc` catches stale references. Converting to
plain backticks removes this protection.

### 5. Link Rot Check (External URLs)

Included automatically in `./check.fish --full`. Runs `lychee` on git-modified files to
detect broken external URLs in rustdoc comments.

`cargo doc --no-deps` (step 4) validates intra-doc links but not external HTTP/HTTPS URLs.
lychee fills that gap. Config in `lychee.toml` (repo root) excludes known false positives
(example `file://` URIs, test fixture URLs, sites that block automated requests).

If lychee reports 404s, fix the URL by finding the new location. See the task file
`task/done/add-lychee-to-detect-link-rot.md` for the full categorization of findings.

### 6. Clean Inline Crate Prefixes

Invoke the `remove-crate-prefix` skill to ensure the codebase follows the strict "Clean
Imports over Inline Absolute Paths" rule before finalizing quality checks.

### 7. Git Diff Audit (Surgical Precision)

```bash
git diff
```

Inspect `git diff` on all modified files to audit line-by-line that only intended
modifications were made and zero collateral formatting, lost comments, or doc section
drift occurred.

### 8. Linting

```bash
./check.fish --clippy
# or invoke the `run-clippy` skill
```

Runs clippy and enforces code style standards. **You MUST fix all warnings.** Do not just
report them. If `./check.fish --clippy` reports warnings, use
`cargo clippy --all-targets --fix --allow-dirty` to auto-fix where possible, and manually
fix any remaining warnings. Never ignore warnings during a quality check.

### 9. Concurrency Safety Check

Invoke the `concurrency-safety` skill to verify thread-safety patterns.

**Checklist:**

- **Loud Lock Releases**: Are `drop(guard)` calls explicit and as early as possible?
- **Chain of Custody**: Are `MutexGuard`s passed and returned by value to prevent stale
  usage?
- **Ergonomic Atomics**: Is `AtomicU8Ext` used instead of raw `load`/`store`?
- **No Deadlocks**: Are locks released before calling macros or long-running async blocks?
- **Witness Seals & XMARKs**: Are RAII guards and split-borrowed handles sealed with
  `_witness: Witness` and tagged with `// XMARK: Witness ...`?

### 10. Bounds Safety Check

Invoke the `check-bounds-safety` skill to verify index and length handling.

**Checklist:**

- **Type Safety**: Are `Index` and `Length` types used instead of raw `usize`?
- **Correct Trait**: Is `ArrayBoundsCheck` used for buffer access and `CursorBoundsCheck`
  for positioning?
- **CSI Zero Prevention**: Are `TermRowDelta` and `TermColDelta` used for relative cursor
  movement?
- **Off-by-One**: verify `index < length` for access and `index <= length` for cursor.

### 11. Audit Test Coverage (Zero Bloat) on Modified Files

For every source file that is modified in the current working tree, invoke the
`check-test-coverage` skill:

- **Branch-Targeted Verification**: Ensure all custom logic branches, match arms, error
  paths, and state transitions are covered by tests.
- **Eliminate Test Bloat**: Confirm zero test bloat (no redundant tests asserting standard
  library behaviors, compiler derives like `#[derive(Default)]`, or third-party macros
  like `strum` and `clap`).
- **One Test per Branch**: Confirm that each test serves a distinct purpose covering our
  code.

### 12. Run All Tests

```bash
./check.fish --test
# (runs: cargo test --all-targets && cargo test --doc)
```

Runs all tests (unit, integration, doctests).

- **Test Scope Principle**: Ensure tests strictly target _our_ codebase's branches, state
  transitions, and logic paths (see `organize-tests` skill). Do NOT write redundant tests
  that merely re-verify standard library or third-party crate behaviors.
- If tests fail, use the Task tool or `invoke_subagent` with `subagent_type='test-runner'`
  and `Model: "inherit"` to fix failures.

### 13. Stress Test (Optional - After Major Refactors)

After major refactors or changes that affect process spawning, PTY tests, or async
infrastructure, run the full test suite 20 times back-to-back to detect flaky regressions:

```bash
for i in {1..20}; do echo "=== Run $i/20 ===" && cargo test --all-targets -- --nocapture 2>&1 | grep -E "^test result:" | head -3 || { echo "FAILED on run $i"; exit 1; }; done && echo "ALL 20 RUNS PASSED"
```

**When to run:**

- After refactoring PTY test infrastructure (`generate_pty_test!`,
  `spawn_controlled_in_pty`)
- After changes to process lifecycle, signal handling, or async I/O code
- After modifying the resilient reactor thread (RRT) restart logic
- Before merging large cross-cutting changes that touch many test files

### 14. Cross-Platform Verification (Optional)

For code with platform-specific `#[cfg]` gates (especially Unix-only code), verify Windows
compatibility:

```bash
cargo rustc -p <crate_name> --target x86_64-pc-windows-gnu -- --emit=metadata
```

This checks that `#[cfg(unix)]` and `#[cfg(not(unix))]` gates compile correctly on Windows
without needing a full cross-compiler toolchain.

**When to run:**

- After adding or modifying `#[cfg(unix)]` or `#[cfg(target_os = "...")]` attributes
- When working on platform-abstraction code
- Before committing changes to `DirectToAnsi` input handling or other Unix-specific code

### 15. Final Step: Manual Review

A task, phase, or sub-phase is not complete until a manual review has been performed by
the user. This is the final verification before marking a task as done.

- **Type-Safe Errors**: Did you use custom error types (enums/structs with `thiserror` and
  `miette`) instead of raw `String` for `Result` errors?
- **No `.and_then()`**: Did you avoid using `.and_then()` for Option/Result combinators,
  preferring idiomatic `?` operator early returns instead?
- **Technical Precision**: are terms like "parameter", "argument", "declaration", and
  "definition" used accurately in documentation and comments? See the [Terminology
  Precision] guide.
- **No Connecting Dashes/En Dashes/Em Dashes**: Are dashes, en dashes, or em dashes (`-`,
  `–`, or `—`) avoided when connecting sentences or clauses in doc comments? (Prefer
  separate sentences, colons, or semicolons).
- **Mandatory Checkbox List:** You MUST automatically add a "Mandatory manual review" step
  with a checkbox list of all modified files to the end of every task, phase, and
  sub-phase you create or update.
- **Review Workflow:** When the user prompts for a manual review at the end of a
  task/phase/sub-phase:
    1. Use `run_shell_command("codium-insider <file_path>")` to open the first file with a
       checkbox.
    2. Ask the user to manually review it.
    3. Once the user confirms ("good" or similar), check the box in the task file using
       `replace`.
    4. Move to the next file and repeat until all checkboxes are checked.
- **Completion:** Do not mark the task/phase as complete in the task file until ALL
  file-level checkboxes are checked and the user has given final approval.

[Terminology Precision]: ../write-documentation/terminology-precision.md

## ICE Recovery and Toolchain Escalation

The `./check.fish --full` command includes automatic recovery from Internal Compiler
Errors:

```
ICE detected → cleanup target/ → retry
                                   ↓
                            still ICE?
                                   ↓
              escalate to rust-toolchain-update.fish
              (searches 46 nightly candidates, validates each)
                                   ↓
                         new stable nightly installed
                                   ↓
                               retry checks
```

This is especially important since we use nightly Rust (for the parallel compiler
frontend). Nightly toolchains occasionally have ICE bugs, and this automatic escalation
finds a working version.

## Reporting Results

After running all checks, report results concisely to the user:

- ✅ All checks passed → "All quality checks passed! Ready to commit."
- ⚠️ Some checks failed → Summarize which steps failed and what needs fixing
- 🔧 Auto-fixed issues → Report what was automatically fixed

## Communication Guardrails (Anti-Hallucination)

When performing quality checks or complex refactorings:

1. **Frequent Status Reports:** Provide a concise summary of progress every 3-5 file
   modifications.
2. **Milestone Review Pauses:** Stop and request a manual review after any meaningful
   progress (e.g., refactoring is complete and `cargo check` passes).
3. **Validation First:** Never present broken code to the user. Always run
   `./check.fish --quick` or `cargo check` before asking for a review.
4. **Strict Documentation Preservation:** Maintain absolute byte-perfect integrity of
   surrounding documentation when performing surgical edits.
5. **Mandatory Manual Review:** Follow the file-by-file `codium-insider` review workflow
   described in the "Final Step" section above for all modified files.
6. **Desktop Notification on Completion:** When a full quality audit or multi-step check
   workflow finishes (skip for standalone `./check.fish` runs that already notify), send a
   desktop notification with `BypassSandbox: true`:
   ```bash
   notify-send --urgency=normal --expire-time=15000 "Quality Checks Complete" "<Concise summary>"
   ```

## Optional Performance Analysis

For performance-critical code changes, consider also running:

- `cargo bench` - Benchmarks (mark tests with `#[bench]`)
- `cargo flamegraph` - Profiling (requires flamegraph crate)
- Invoke the `analyze-performance` skill for flamegraph-based regression detection

## Supporting Files in This Skill

This skill includes additional reference material:

- **`reference.md`** - Comprehensive guide to all cargo commands used in the quality
  checklist. Includes detailed explanations of what each command does, when to use it,
  common flags, and build optimizations (wild linker, parallel frontend, tmpfs). **Read
  this when:**
    - You need to understand what a specific cargo command does
    - Troubleshooting build issues
    - Want to know about build optimizations in `.cargo/config.toml`
    - Understanding the difference between `cargo test --all-targets` and
      `cargo test --doc`

## Related Skills

- `write-documentation` - For rustdoc style review and formatting (step 3) and fixing doc
  link warnings (step 4)
- `run-clippy` - For linting and code style (step 8)
- `concurrency-safety` - For lock and atomic safety (step 9)
- `check-bounds-safety` - For type-safe index/length handling (step 10)
- `check-test-coverage` - For branch-targeted test coverage and zero bloat audit on
  modified files (step 11)
- `analyze-performance` - For optional performance checks
- `test-runner` agent - For fixing test failures (step 12)

## Related Commands

- `/check` - Explicitly invokes this skill
