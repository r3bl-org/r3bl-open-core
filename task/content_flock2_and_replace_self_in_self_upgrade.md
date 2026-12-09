# Task: Eliminating Linux `ETXTBSY` Races with `flock(2)` When Testing `self_replace` and Staging Executables

<!-- BEGIN mktoc -->

- [Task: Eliminating Linux `ETXTBSY` Races with `flock(2)` When Testing `self_replace` and Staging Executables](#task-eliminating-linux-etxtbsy-races-with-flock2-when-testing-self_replace-and-staging-executables)
- [Overview](#overview)
    - [Companion Tutorials & Tasks](#companion-tutorials--tasks)
    - [Narrative Arc](#narrative-arc)
    - [Tone & Style Rules](#tone--style-rules)
    - [Workspace Crate Showcase](#workspace-crate-showcase)
- [Tutorial Blueprint](#tutorial-blueprint)
    - [Section 1: Real-World Origin](#section-1-real-world-origin)
    - [Section 2: Problem Domain](#section-2-problem-domain)
    - [Section 3: Mental Model](#section-3-mental-model)
    - [Section 4: Solution Patterns](#section-4-solution-patterns)
    - [Section 5: Decision Reference](#section-5-decision-reference)
- [Implementation Plan](#implementation-plan)
    - [Phase 1: Blueprint & Narrative Alignment](#phase-1-blueprint--narrative-alignment)
    - [Phase 2: Draft & Verify Tutorial](#phase-2-draft--verify-tutorial)
    - [Phase 3: Community Publicity](#phase-3-community-publicity)
    - [Phase 4: YouTube Video Companion](#phase-4-youtube-video-companion)

<!-- END mktoc -->

## Overview

This task file contains the blueprint and authoring instructions for generating a
[developerlife.com](https://developerlife.com) tutorial on two tightly connected systems
engineering problems in Rust: safely testing destructive in-place binary replacement
([`self_replace`](https://docs.rs/self-replace)) via subprocess isolation, and
deterministically eliminating the notorious Linux `ETXTBSY` (`"Text file busy"`)
`fork()`/`execve()` race using standard library `std::fs::File::lock()`
([`flock(2)`](https://man7.org/linux/man-pages/man2/flock.2.html)) with zero `unsafe`,
zero sleeps, and zero retry loops.

**Real-World Origin:** Anchor the tutorial in our firsthand experience building and
testing the shared self-upgrade engine and hermetic execution harness in
[`r3bl-open-core`](https://github.com/r3bl-org/r3bl-open-core). When we wrote end-to-end
integration tests for `r3bl-cmdr`'s `self_upgrade` binary swap (`self_replace`), we could
not run `self_replace` in-process without clobbering `cargo test`'s own test runner inside
`target/debug/deps/`. Adopting a Coordinator/Worker pattern (copying `env::current_exe()`
into a disposable `TempDir` and immediately spawning it) solved binary isolation, yet
immediately exposed intermittent Linux `ETXTBSY` launch failures under parallel
`cargo test`. The exact same kernel race also surfaced whenever `r3bl_tui`'s
`HermeticExecContext::try_write_exec_file` staged mock CLI binaries (`cargo`, `rustup`,
`sudo`) into a temporary `PATH` directory and ran them right away. Digging into the Linux
kernel's file descriptor vs. Open File Description (`OFD`) semantics led to a clean,
deterministic `flock(2)` drain barrier in `tui/src/core/script/exec_file_flock2.rs` that
eliminates the race completely.

**Target Audience:** Intermediate-to-advanced Rust and systems programmers who write
integration tests that copy or generate executables, build self-updating CLI binaries,
stage mock toolchains in hermetic test harnesses, or debug intermittent `ETXTBSY` failures
under multi-threaded runtimes and `cargo test`.

**YouTube Video Companion Potential:** This tutorial is an especially strong candidate to
adapt into a companion **YouTube video**. It has an immediate visual hook (running a tiny
zero-dependency Rust reproducer in the terminal that explodes with `ETXTBSY` within
milliseconds), a clear step-by-step kernel visualization (`fd -> OFD -> inode` and the
`t = 0 µs` to `t = 31 µs` timeline), and a deeply satisfying payoff (flipping 15 lines of
pure `std` Rust with `File::lock()` and watching the exact same stress loop pass 100%).
See [Phase 4: YouTube Video Companion](#phase-4-youtube-video-companion) below.

### Companion Tutorials & Tasks

This tutorial extends the `r3bl-open-core` `self_upgrade` systems series and distills
testing and Linux kernel lessons from `r3bl_tui` and `r3bl-cmdr`:

- **Companion Tutorials:**
    1. [`task/content_typestate_machine.md`](content_typestate_machine.md): Architectural
       capstone covering the 9-state `UpgradeJourney<State>` typestate machine whose
       release-archive `self_replace` paths triggered this investigation.
    2. [`task/content_error_design_pattern_article.md`](content_error_design_pattern_article.md):
       Covers the structured `*Error` / `*Outcome` / `*Report` hierarchy used across
       `UpgradeError`, `FilePermissionsError`, and `HermeticExecContextError`.
    3. [`task/content_const_expr_witness_token_article.md`](content_const_expr_witness_token_article.md):
       Covers compile-time package metadata capture (`upgrade_journey!`) feeding the
       self-upgrade engine.
    4. [`task/content_two_static_meanings_article.md`](content_two_static_meanings_article.md):
       Establishes the `'static` thread-boundary mental model used by `self_upgrade`
       background checks and test helper threads.
- **Source Engineering Tasks & Canonical Code Anchors:**
    1. [`task/task_binaries_self_upgrade_support.md`](task_binaries_self_upgrade_support.md):
       Core `self_upgrade` engine, release-archive extraction, and `self_replace` swap.
    2. [`task/task_fix_cross_platform_windows_tests.md`](task_fix_cross_platform_windows_tests.md):
       Cross-platform test hardening across Linux, macOS, and Windows
       (`HermeticExecContext` and isolated `self_replace` subprocess tests).
    3. `tui/src/core/script/exec_file_flock2.rs`: Canonical `flock(2)` drain implementation
       (`try_copy_exec_file_using_flock2`, `try_write_exec_file_using_flock2`,
       `try_create_file_and_then`, and
       `test_flock2_drain_blocks_until_inherited_fd_closes`).
    4. `cmdr/src/self_upgrade/upgrade/swap.rs`: Production `try_apply_extracted_binaries`
       invoking `self_replace::self_replace` and atomic sibling-binary replacement.
    5. `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
       & `self_replace_unhappy_paths.rs`: Coordinator/Worker subprocess isolation tests
       with fork-bomb recursion guards.
    6. `tui/src/core/script/hermetic_exec_context/context.rs`:
       `HermeticExecContext::try_write_exec_file` staging mock executables with the
       `flock(2)` drain.

### Narrative Arc

Follow a five-stage progression where the Coordinator/Worker isolation pattern and the
`flock(2)` kernel drain emerge organically from real `cargo test` failure modes rather
than abstract syscall trivia:

```text
┌──────────────────────┐    ┌──────────────────────┐    ┌──────────────────────┐
│ 1. Real-World Origin │───►│  2. Problem Domain   │───►│   3. Mental Model    │
│ (Testing self_replace│    │ (Subprocess isolation│    │ (fd vs. OFD refcount,│
│  & hermetic mocks)   │    │  + Linux ETXTBSY)    │    │  flock(2) barrier)   │
└──────────────────────┘    └──────────────────────┘    └──────────┬───────────┘
                                                                   │
                            ┌──────────────────────┐    ┌──────────▼───────────┐
                            │ 5. Decision Reference│◄───│ 4. Solution Patterns │
                            │ (Rejected options,   │    │ (flock2 drain, swap  │
                            │  OS matrix & tree)   │    │  isolation, dup test)│
                            └──────────────────────┘    └──────────────────────┘
```

### Tone & Style Rules

- **Constructive, grounded engineering voice:** Write from firsthand experience debugging
  flaky Linux tests in `r3bl-open-core` ("When we added integration tests for
  `self_replace`, our test binary kept intermittently failing before the child even
  started..."). Clarify that the bug lives at the boundary between `cargo test`'s
  multi-threaded architecture and Linux `fork()`/`execve()` semantics, not in
  `self_replace` itself. Avoid hyperbolic or dismissive language.
- **Domain-agnostic framing:** Make clear that the `flock(2)` drain applies anywhere a
  multi-threaded Unix process creates or copies an executable and immediately spawns it
  (plugin loaders, JIT/AOT code generators, build tools, self-updaters, and integration
  test harnesses), not solely TUI or CLI crates.
- **Formatting guardrails:**
    - Use ASCII / Unicode box-drawing diagrams with font-safe glyphs from `docs/boxes.md`
      (never Mermaid diagrams).
    - Use ASCII hyphens (`-`) only for list bullets, table borders, code, and compound
      words (`self-upgrade`, `multi-threaded`, `read-only`, `cross-platform`, `in-place`,
      `fork-bomb`, `close-on-exec`, `zero-sleep`, `open-file`). Never use em-dashes,
      en-dashes, or hyphens to connect clauses or sentences.
    - Never use `$` or LaTeX math delimiters in prose.

### Workspace Crate Showcase

Ground every pattern in production code from `r3bl-open-core` and link directly to GitHub
source files, `crates.io`, and `docs.rs` so readers can inspect live implementations and
discover all five workspace crates:

- **`r3bl_tui`** (Library):
    - **Role:** Async TUI/CLI engine, process & `PTY` orchestration, hermetic execution
      contexts (`HermeticExecContext`), `flock(2)` executable staging primitives
      (`tui/src/core/script/exec_file_flock2.rs`), HTTP/git scripting, and zero-copy gap
      buffer.
    - **Links:** [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/tui) ·
      [crates.io](https://crates.io/crates/r3bl_tui) · [docs.rs](https://docs.rs/r3bl_tui)
- **`r3bl-cmdr`** (Library + Binaries: `giti`, `edi`, `env-source`):
    - **Role:** Async developer tools for interactive Git workflows, Markdown editing,
      shell env loading, and the shared `self_upgrade` engine with `self_replace`
      integration tests (`cmdr/src/self_upgrade/`).
    - **Links:** [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/cmdr) ·
      [crates.io](https://crates.io/crates/r3bl-cmdr) ·
      [docs.rs](https://docs.rs/r3bl-cmdr)
- **`r3bl-build-infra`** (Library + Binary: `cargo-rustdoc-fmt`):
    - **Role:** Rust workspace developer tooling and lossless CST-based rustdoc formatter
      subcommand consuming the shared `self_upgrade` workflow.
    - **Links:**
      [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/build-infra) ·
      [crates.io](https://crates.io/crates/r3bl-build-infra) ·
      [docs.rs](https://docs.rs/r3bl-build-infra)
- **`r3bl-rust-analyzer-mcp-server`** (Library + Binary: `rust-analyzer-mcp-server`):
    - **Role:** Long-running JSON-RPC `MCP` server wrapping `rust-analyzer` LSP for AI
      coding agents, also upgraded via `self_upgrade`.
    - **Links:**
      [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/rust-analyzer-mcp-server)
      · [crates.io](https://crates.io/crates/r3bl-rust-analyzer-mcp-server) ·
      [docs.rs](https://docs.rs/r3bl-rust-analyzer-mcp-server)
- **`r3bl_analytics_schema`** (Library):
    - **Role:** Pure wire-protocol schema shared between client binaries (`r3bl-cmdr`) and
      backend services.
    - **Links:**
      [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/analytics_schema) ·
      [crates.io](https://crates.io/crates/r3bl_analytics_schema) ·
      [docs.rs](https://docs.rs/r3bl_analytics_schema)

---

## Tutorial Blueprint

### Section 1: Real-World Origin

- **Hook (Anchored in `r3bl-open-core`):** Tell the story of the two places where
  `r3bl-open-core` creates or copies an executable file and immediately spawns it under
  `cargo test`:
    1. **Testing `self_replace` in isolation (`r3bl-cmdr`):** When verifying release
       archive downloads, SHA-256 verification, `.tar.gz` extraction, and in-place binary
       swapping (`cmdr/src/self_upgrade/upgrade/swap.rs`), tests copy `env::current_exe()`
       into a `TempDir` as `isolated_exe` and immediately spawn
       `Command::new(&isolated_exe)` so `self_replace` overwrites the disposable copy
       rather than `cargo test`'s runner.
    2. **Staging mock executables (`r3bl_tui` & `r3bl-cmdr`):** Integration tests using
       `HermeticExecContext::try_write_exec_file`
       (`tui/src/core/script/hermetic_exec_context/context.rs`) write fake `cargo`,
       `rustup`, or `sudo` scripts/binaries into a temporary `PATH` directory and execute
       them immediately.
- **The Mystery Failure:** Under parallel `cargo test` on Linux,
  `Command::new(&isolated_exe)` intermittently failed to launch with
  `ErrorKind::ExecutableFileBusy` (`ETXTBSY`, `"Text file busy"`) before `isolated_exe`
  ever executed a single instruction (long before `self_replace` was even reached).
- **Introduce the `r3bl-open-core` Crate Map:** Present the five-crate showcase with
  direct links to `tui/src/core/script/exec_file_flock2.rs` and `cmdr/src/self_upgrade/`.

### Section 2: Problem Domain

Walk through the two compounding systems challenges so readers understand both the test
architecture and the exact Linux kernel race:

1. **Challenge 1: Why Testing `self_replace` Requires Subprocess Isolation:**
    - `try_apply_extracted_binaries` (`cmdr/src/self_upgrade/upgrade/swap.rs`) inspects
      `std::env::current_exe()` and calls `self_replace::self_replace` to replace the
      running binary in place alongside sibling binaries (`edi`, `env-source`).
    - Running in-process would clobber the compiled `cargo test` binary inside
      `target/debug/deps/`, breaking subsequent tests and test output.
    - Therefore the test splits into a **Coordinator** (copies `current_exe()` into
      `temp_dir/bin/<exe_name>`, spawns the copy with `--exact`, an isolation env var, and
      `--test-threads 1`, then verifies the overwritten bytes on disk) and a **Worker**
      (detects the env var and runs `UpgradeJourney::start` against an ephemeral
      `127.0.0.1:0` archive server).
    - Explain the fork-bomb hazard if the worker accidentally invokes the coordinator
      directly without returning early, and how the explicit recursion-guard `assert!`
      prevents `/tmp` copy storms.
2. **Challenge 2: Why Copying or Writing an Executable Races with `fork()` on Linux
   (`ETXTBSY`):**
    - **Multi-threaded `cargo test` architecture:** All tests in a test binary run
      concurrently as threads inside one OS process, sharing one file descriptor table.
    - **Plain `fs::copy` / `fs::write` returns too early:** Rust's `std::fs` opens the
      destination for writing with `O_CLOEXEC`, writes bytes, closes the parent's fd, and
      returns immediately.
    - **Why `O_CLOEXEC` is not enough:** Linux has no `O_CLOFK` ("close-on-`fork`") flag;
      [`O_CLOEXEC`](https://linuxvox.com/blog/when-should-i-use-o-cloexec-when-i-open-file-in-linux/)
      fires only when a child reaches `execve()`. Inside the microsecond
      window between another thread's `fork()` and that child's `execve()`, an unrelated
      **Child B** holds an inherited writable fd to `isolated_exe`.
    - **Microsecond Race Timeline (ASCII Diagram):** Reproduce and explain the exact
      `t = 0 µs` through `t = 30 µs` timeline from `tui/src/core/script/exec_file_flock2.rs`
      showing Thread A (`fs::copy`), Thread B (`Command::new("/bin/sh").spawn()`), Child B
      holding writable `fd #7`, Child A hitting `ETXTBSY` at `t = 16 µs`, and Child B's
      `execve()` closing `fd #7` 14 µs too late.
    - **Upstream Ecosystem Context & Reference Links:** Cite
      [`rust-lang/rust#114554`](https://github.com/rust-lang/rust/issues/114554) and
      [`golang/go#22315`](https://github.com/golang/go/issues/22315) to show this is a
      well-known Linux kernel + multi-threaded runtime interaction across languages, along
      with [`flock(2)`](https://man7.org/linux/man-pages/man2/flock.2.html),
      [`O_CLOEXEC`](https://linuxvox.com/blog/when-should-i-use-o-cloexec-when-i-open-file-in-linux/),
      and [`self_replace`](https://docs.rs/self-replace).
    - **Contrived Minimal Reproducer (Trigger `ETXTBSY` Immediately on Linux):** Include a
      self-contained, zero-dependency `std`-only Rust snippet (`src/main.rs`) readers can
      copy, run with `cargo run`, and watch hit `ErrorKind::ExecutableFileBusy`
      (`os error 26: Text file busy`) in under a second:
        - Spawn 4 background threads in a tight loop executing
          `Command::new("/bin/true").status()` (simulating concurrent `cargo test` threads
          calling `fork()` + `execve()`).
        - On the main thread, loop up to 2,000 iterations: write `#!/bin/sh\nexit 0\n` to
          a temp file with plain `fs::write`, mark it `0o755`, and immediately run
          `Command::new(&script_path).status()`.
        - Print the iteration count and `io::Error` as soon as
          `err.kind() == io::ErrorKind::ExecutableFileBusy` triggers (typically within the
          first few dozen iterations on Linux), demonstrating that the parent already
          closed its writable fd yet `execve()` still fails.
        - Reuse this exact same reproducer in Subsection 4.1 (swapping `fs::write` for the
          `flock(2)` drain) so readers can run the before-and-after comparison themselves
          (and reuse the live terminal capture in the YouTube video).

### Section 3: Mental Model

Build a crystal-clear kernel mental model explaining _why_ `flock(2)` solves the race
without a single line of `unsafe` or any timing heuristics:

1. **File Descriptor (`fd`) vs. Open File Description (`OFD`) vs. Inode:**
    - Draw an ASCII kernel-object diagram showing the three layers:
        - Per-process **file descriptor** (`fd #7` in parent, inherited `fd #7` in Child
          B).
        - Kernel **Open File Description (`OFD #1`)** created by `open(2)`
          (`File::create`), carrying the access mode (`O_WRONLY`/`O_RDWR`), reference
          count, and any `flock(2)` lock.
        - Underlying filesystem **inode**, whose write-open count Linux checks on
          `execve()` to decide whether to return `ETXTBSY`.
    - Calling `fork()` duplicates the fd entry pointing to the **same** `OFD #1`
      (`refcount: 1 -> 2`). Calling `File::open()` creates a **brand-new** `OFD #2`
      (read-only) pointing to the same inode.
2. **Why `std::fs::File::lock()` (`flock(2)`) Creates an Exact Barrier:**
    - On Unix, `File::lock()` invokes `flock(2)` (not `fcntl` POSIX record locks, which
      have process-scoped release-on-any-close hazards). `flock(2)` locks bind directly to
      the **Open File Description (`OFD`)** and remain held until the OFD's reference
      count drops to zero.
    - **Step 1 (Write under lock):** Create `destination_file` via `File::create`
      (`OFD #1`, writable, `O_CLOEXEC`), acquire `LOCK_EX` via `dst_file.lock()`, write
      bytes and apply permissions via `fchmod` (`dst_file.set_permissions`), then **drop
      `dst_file` WITHOUT calling `File::unlock()`**. Dropping closes only the parent's
      `fd #7`; if Child B inherited `fd #7`, `OFD #1` keeps `refcount >= 1` and its
      `LOCK_EX` alive. Note an important subtlety: even if `fork()` ran between
      `File::create()` and `dst_file.lock()`, Child B still shares `OFD #1`, so `LOCK_EX`
      still attaches to the shared description!
    - **Step 2 (Read-only lock barrier):** Open `destination_file` read-only via
      `File::open` (creating a distinct `OFD #2`) and call `ro_file.lock()`. The kernel
      sees `OFD #1` still holds `LOCK_EX` and blocks Thread A for the exact microseconds
      until every racing child crosses `execve()`, firing `O_CLOEXEC`, dropping `OFD #1`'s
      refcount to 0, and waking Thread A immediately.
    - **Step 3 (Drop read-only handle & spawn):** Drop `ro_file`. Zero writable fds exist
      anywhere. Even if a third thread (`Thread C`) forked during Step 2, `OFD #2` is
      read-only and never triggers `ETXTBSY`.
    - **Replay Timeline (ASCII Diagram):** Include the step-by-step `t = 0 µs` to
      `t = 31 µs` replay diagram from `tui/src/core/script/exec_file_flock2.rs` proving
      `OFD #1` vs. `OFD #2` handoff.

### Section 4: Solution Patterns

Walk through four production code patterns directly from `r3bl-open-core`:

1. **Subsection 4.1: The Shared `flock(2)` Drain Primitive (`r3bl_tui`):**
    - Show `try_create_file_and_then`, `try_copy_exec_file_using_flock2`,
      and `try_write_exec_file_using_flock2` in `tui/src/core/script/exec_file_flock2.rs`.
    - Highlight the closure-based design
      (`post_create_fn: impl FnOnce(&mut fs::File) -> io::Result<()>`) that keeps the
      open/lock/drop/barrier lifecycle in one single Unix helper shared by both copy
      (bytes + `fchmod`) and raw-byte write paths.
    - Explain why callers of `try_write_exec_file_using_flock2` can safely call
      `try_set_file_executable` afterward: `chmod(2)` modifies inode metadata directly and
      never opens a writable file descriptor.
    - Explain the `#[cfg(unix)]` vs. `#[cfg(not(unix))]` split (Linux & macOS run the
      `flock(2)` drain; Windows delegates straight to `fs::copy` / `fs::write` because
      Windows does not use `fork()`).
    - **Before-and-After Reproducer Proof:** Swap `fs::write` for the `flock(2)` drain in
      the Section 2 minimal reproducer (for example via a `--fix` CLI flag or toggle) and
      show all 2,000 iterations completing with zero `ETXTBSY` errors under the same
      concurrent `fork()` load.
2. **Subsection 4.2: Subprocess Isolation for `self_replace` (`r3bl-cmdr`):**
    - Walk through `run_self_replace_happy_test`, `run_self_replace_happy_coordinator`,
      and `run_self_replace_happy_worker` in
      `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
      plus the unhappy-path suite (`ChecksumMismatch`, `HTTP 500`, `EmptyArchive`,
      `ArchiveExtractFailed`) in `self_replace_unhappy_paths.rs`.
    - Show how `try_copy_exec_file_using_flock2(&current_exe, &isolated_exe)` plugs
      directly into the coordinator before `Command::new(&isolated_exe)`.
    - Show the fork-bomb recursion guard (`assert!(env::var(...).is_err())`) and its
      dedicated negative test
      (`test_self_replace_happy_coordinator_panics_on_nested_spawn`).
    - Show how the coordinator asserts on disk that `self_replace::self_replace` in
      `cmdr/src/self_upgrade/upgrade/swap.rs` replaced both the isolated main binary and
      sibling binaries (`edi`, `env-source`) on happy paths, and preserved the exact
      original SHA-256 digest on unhappy paths.
3. **Subsection 4.3: Hermetic Mock Executable Staging (`r3bl_tui`):**
    - Show `HermeticExecContext::try_write_exec_file` in
      `tui/src/core/script/hermetic_exec_context/context.rs` composing `TempDir::try_join`
      (path-traversal guard) + `try_write_exec_file_using_flock2` +
      `try_set_file_executable` to stage fake `cargo`, `rustup`, and `sudo` executables
      without `ETXTBSY` flakes under parallel `cargo test`.
4. **Subsection 4.4: Deterministically Testing the `flock(2)` Barrier Without Timing
   Flakes:**
    - Walk through `test_flock2_drain_blocks_until_inherited_fd_closes` in
      `tui/src/core/script/exec_file_flock2.rs`: instead of trying to provoke a probabilistic
      `fork()` race, the test calls `dst_file.try_clone()?` (`dup(2)`), which creates a
      second fd referencing the **exact same `OFD #1`** just like `fork()`.
    - A helper thread holds `inherited_fd` for 30 ms, sends a signal on an `mpsc::channel`
      right before `drop(inherited_fd)`, and the main thread asserts
      `rx.try_recv().is_ok()` immediately after `try_create_file_and_then`
      returns, proving the read-only barrier truly blocked until the inherited OFD closed.

### Section 5: Decision Reference

- **Chosen Pattern vs. Rejected Alternatives Table:** Compare the 5 approaches side by
  side (Mechanism, Deterministic?, Zero `unsafe`?, Handles Unrelated
  `fork()`/`forkpty()`?, Cross-Platform?, Verdict):
    1. **`File::lock()` (`flock(2)`) drain (Chosen):** Deterministic, zero `unsafe`, zero
       sleeps/retries, immune to unrelated tests or third-party `forkpty()`.
    2. **Bounded `ETXTBSY` retry + sleep loop (Rejected):** Masks the symptom with
       arbitrary backoff delays instead of draining the kernel race.
    3. **Global spawn `Mutex` around `Command` (Rejected):** Fragile; any single unwrapped
       `Command::spawn` or `portable-pty` `forkpty()` reintroduces the race.
    4. **`#[serial]` on executable-copying tests (Rejected):** Serializes only marked
       tests; unrelated non-serial tests in the same binary still call `fork()`.
    5. **Copy in a helper subprocess (Rejected):** Extra process overhead and lacks a
       uniform cross-platform copy binary on Windows.
- **Cross-Platform Behavior Matrix:** Summarize Linux (`ETXTBSY` prevented via `flock(2)`
  drain), macOS (same Unix `flock(2)` drain semantics), and Windows (direct `fs::copy` /
  `fs::write`, no `fork()` fd-inheritance race, plus `suppress_wer_dialogs()` for crash
  dialog hygiene in subprocess tests).
- **Quick-Reference ASCII Decision Tree:** When to use plain `fs::copy`/`fs::write` vs.
  `try_copy_exec_file_using_flock2` / `try_write_exec_file_using_flock2` vs.
  Coordinator/Worker subprocess isolation.

---

## Implementation Plan

### Phase 1: Blueprint & Narrative Alignment

- [x] Author the five-section tutorial blueprint anchored in
      `tui/src/core/script/exec_file_flock2.rs`, `cmdr/src/self_upgrade/`, and
      `tui/src/core/script/hermetic_exec_context/context.rs`.
- [x] Register this task in `task/task_prepare_v0_8_0_meta_task.md` alongside the
      `task/content_*` articles and cross-link it in `task/content_typestate_machine.md`.
- [ ] **Mandatory manual review:** Verify the tutorial blueprint and authoring
      instructions before drafting the article.
    - [ ] `task/content_flock2_and_replace_self_in_self_upgrade.md`
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
    - [ ] `task/content_typestate_machine.md`

### Phase 2: Draft & Verify Tutorial

- [ ] Confirm target output file path (or `developerlife.com` repo path) for the tutorial
      markdown draft.
- [ ] Verify all extracted code snippets, Rust stdlib `File::lock()` stabilization
      details, upstream & reference links (`rust-lang/rust#114554`, `golang/go#22315`,
      `flock(2)` man page, `O_CLOEXEC` explainer, `self_replace` docs.rs), and GitHub /
      `crates.io` / `docs.rs` URLs against `r3bl-open-core` `main`.
- [ ] Empirically compile and run the Section 2 contrived minimal reproducer on Linux to
      confirm it triggers `ErrorKind::ExecutableFileBusy` (`ETXTBSY`) rapidly with plain
      `fs::write` and passes 100% cleanly when toggled to the `flock(2)` drain.
- [ ] Draft Sections 1 through 5 following the `Tutorial Blueprint` and
      `Tone & Style Rules`.
- [ ] Format markdown with `prettier --write` and audit for link accuracy, font-safe ASCII
      diagrams, and prose rules.
- [ ] **Mandatory manual review:** Verify every file created or modified in this phase.
    - [ ] `task/content_flock2_and_replace_self_in_self_upgrade.md`

### Phase 3: Community Publicity

Once the tutorial is live on `developerlife.com`, draft channel-tailored copy and share
across developer communities:

- [ ] **This Week in Rust (TWiR):**
    - Pull latest `main` in `/home/nazmul/github/this-week-in-rust`, create a feature
      branch, add the `developerlife.com` tutorial entry under
      `Updates from Rust Community` (`Rust Walkthroughs` or `Observations/Thoughts`) in
      the upcoming draft issue, and open a PR to `rust-lang/this-week-in-rust`.
- [ ] **Hacker News (HN):**
    - Submit the `developerlife.com` URL with a concise, factual title (e.g.,
      `Eliminating Linux ETXTBSY Races in Rust Tests with flock(2)`) and prepare a brief
      first comment summarizing the `O_CLOEXEC` vs. `OFD` insight, `self_replace`
      subprocess isolation, and `r3bl-open-core` source links.
- [ ] **Reddit:**
    - **`r/rust` (Primary):** Follow Rule 2 (descriptive title, no `[Blog]` tag) and Rule
      6 (at most 1 self-promotion post per week) with `Article` / `Tutorial` flair; pair
      the link with a concise technical summary covering `File::lock()`, the read-only
      `OFD` barrier, `dup`-based deterministic unit testing, and direct `r3bl-open-core`
      links.
    - **`r/linux` & `r/programming`:** Share the `developerlife.com` article emphasizing
      the Linux `fork()` / `O_CLOEXEC` / `OFD` / `flock(2)` kernel mechanics and
      cross-language relevance (`rust-lang/rust#114554`, `golang/go#22315`).
- [ ] **LinkedIn:**
    - Draft an engineering post anchored in debugging flaky Linux `cargo test` runs while
      testing `self_replace` across `r3bl-open-core`, highlighting the microsecond
      `fork()`/`execve()` race and linking to both the `developerlife.com` tutorial and
      the GitHub monorepo.
- [ ] **Mandatory manual review:** Review all drafted submission blurbs and social posts
      before publishing.
    - [ ] `task/content_flock2_and_replace_self_in_self_upgrade.md`

### Phase 4: YouTube Video Companion

Turn the published `developerlife.com` article into a concise, high-signal YouTube
engineering deep dive (similar to the `Flat2DArray` / SIMD video workflow):

- [ ] Draft a dedicated YouTube script (`task/yt_script_flock2_etxtbsy_plan.md`) adapted
      from Sections 1 through 5:
    - **Hook (0:00 to 1:00):** Live terminal demo running the contrived zero-dependency
      reproducer and hitting `os error 26: Text file busy` (`ETXTBSY`) immediately despite
      the parent already closing the file.
    - **Context (1:00 to 2:30):** Real-world origin in `r3bl-open-core` (testing
      `self_replace` via Coordinator/Worker subprocess isolation and staging mock
      executables in `HermeticExecContext`).
    - **Kernel Deep Dive (2:30 to 5:30):** Visual walkthrough of `O_CLOEXEC` (no
      `O_CLOFK`), `fd -> OFD -> inode` refcounting across `fork()`, and the `t = 0 µs` to
      `t = 30 µs` race timeline.
    - **The `flock(2)` Drain Fix (5:30 to 8:00):** Walkthrough of dropping the writable
      `File` without calling `File::unlock()`, reopening read-only (`OFD #2`) as a
      microsecond-exact kernel barrier, and flipping the reproducer to `--fix` live to see
      2,000/2,000 passes.
    - **Testing & Takeaways (8:00 to 10:00):** Deterministic `File::try_clone()` (`dup`)
      unit test (`test_flock2_drain_blocks_until_inherited_fd_closes`), rejected
      alternatives (`#[serial]`, retry loops, global mutex), and links to the
      `developerlife.com` tutorial and `r3bl-open-core` repo.
- [ ] Record live terminal demos (contrived reproducer failing vs. passing, plus running
      the real `r3bl_tui` `test_flock2_drain_blocks_until_inherited_fd_closes` test).
- [ ] Cross-link the published YouTube video at the top of the `developerlife.com` article
      and link the article in the video description.
- [ ] **Mandatory manual review:** Review the YouTube script and demo plan before
      recording.
    - [ ] `task/content_flock2_and_replace_self_in_self_upgrade.md`
