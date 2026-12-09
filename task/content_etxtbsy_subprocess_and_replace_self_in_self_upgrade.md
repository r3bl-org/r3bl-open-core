# Task: Eliminating Linux `ETXTBSY` Races with Subprocess Isolation When Testing `self_replace` and Staging Executables

<!-- BEGIN mktoc -->

- [Task: Eliminating Linux `ETXTBSY` Races with Subprocess Isolation When Testing `self_replace` and Staging Executables](#task-eliminating-linux-etxtbsy-races-with-subprocess-isolation-when-testing-self_replace-and-staging-executables)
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
    - [Section 5: Decision Reference (Graveyard of Rejected Strategies)](#section-5-decision-reference-graveyard-of-rejected-strategies)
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
eliminating the notorious Linux `ETXTBSY` (`"Text file busy"`) `fork()`/`execve()` race
using single-threaded subprocess file creation with zero `unsafe`, zero sleeps, and zero
retry loops (plus the empirical war story of why an initially promising
[`flock(2)`](https://man7.org/linux/man-pages/man2/flock.2.html) barrier failed under
multi-core stress testing due to Linux `__fput()` teardown ordering).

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
`sudo`) into a temporary `PATH` directory and ran them right away.

Our first fix (`std::fs::File::lock()` / `flock(2)` read-only lock draining) looked
airtight on paper and reduced failures by ~6,600x. When we built an adversarial
`fork()`-storm stress test to verify it under real multi-core Linux CPU saturation,
however, `flock(2)` still flaked because Linux's `fs/file_table.c` `__fput()` releases
`flock(2)` locks (`locks_remove_file()`) **before** calling `put_write_access(inode)`!
Moving writable executable creation into a single-threaded Unix helper subprocess
(`tui/src/core/script/exec_file_subprocess.rs`) leverages Linux `kernel/exit.c`
`do_exit()` ordering (`exit_files()` -> `__fput()` -> `put_write_access(inode)` before
`exit_notify()` wakes `waitpid()`) and passed **50,000+ adversarial spawns and full
cross-platform Linux/macOS/Windows fleet runs with 0 `ETXTBSY` failures**.

**Target Audience:** Intermediate-to-advanced Rust and systems programmers who write
integration tests that copy or generate executables, build self-updating CLI binaries,
stage mock toolchains in hermetic test harnesses, or debug intermittent `ETXTBSY` failures
under multi-threaded runtimes and `cargo test`.

**YouTube Video Companion Potential:** This tutorial is an especially strong candidate to
adapt into a companion **YouTube video**. It has an immediate visual hook (running a
zero-dependency Rust reproducer in the terminal that explodes with `ETXTBSY` 66/400 times
in 0.11 seconds), a dramatic real-world engineering plot twist (building a clever
`flock(2)` drain, stress-testing it, and catching Linux `__fput()` releasing the lock
before `put_write_access(inode)`!), and a deeply satisfying payoff (isolating writes in a
single-threaded subprocess backed by `do_exit()` ordering and watching 100/100 storm runs
= 40,000 spawns pass with 0 failures). See
[Phase 4: YouTube Video Companion](#phase-4-youtube-video-companion) below.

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
       (`HermeticExecContext`, isolated `self_replace` subprocess tests, and Phase 16
       subprocess-isolated executable staging).
    3. `tui/src/core/script/exec_file_subprocess.rs`: Canonical subprocess-isolated
       implementation (`try_copy_exec_file_via_subprocess`,
       `try_write_exec_file_via_subprocess`, and
       `test_subprocess_prevents_etxtbsy_under_concurrent_fork_storm`).
    4. `cmdr/src/self_upgrade/upgrade/swap.rs`: Production `try_apply_extracted_binaries`
       invoking `self_replace::self_replace` and atomic sibling-binary replacement.
    5. `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
       & `self_replace_unhappy_paths.rs`: Coordinator/Worker subprocess isolation tests
       with fork-bomb recursion guards.
    6. `tui/src/core/script/hermetic_exec_context/context.rs`:
       `HermeticExecContext::try_write_exec_file` staging mock executables via
       `try_write_exec_file_via_subprocess`.

### Narrative Arc

Follow a five-stage progression where the Coordinator/Worker isolation pattern, the Linux
`fork()`/`O_CLOEXEC` root cause, the single-threaded subprocess fix, and the graveyard of
rejected strategies (including our empirical `flock(2)` post-mortem) emerge organically
from real `cargo test` failure modes rather than abstract syscall trivia:

```text
┌──────────────────────┐    ┌──────────────────────┐    ┌──────────────────────┐
│ 1. Real-World Origin │───►│  2. Problem Domain   │───►│   3. Mental Model    │
│ (Testing self_replace│    │ (Subprocess isolation│    │ (Single-threaded     │
│  & hermetic mocks)   │    │  + Linux ETXTBSY)    │    │  child + do_exit())  │
└──────────────────────┘    └──────────────────────┘    └──────────┬───────────┘
                                                                   │
                            ┌──────────────────────┐    ┌──────────▼───────────┐
                            │ 5. Decision Reference│◄───│ 4. Solution Patterns │
                            │ (Graveyard: flock(2) │    │ (cp/sh+cat, swap     │
                            │  __fput bug & matrix)│    │  isolation, storm)   │
                            └──────────────────────┘    └──────────────────────┘
```

### Tone & Style Rules

- **Constructive, grounded engineering voice:** Write from firsthand experience debugging
  flaky Linux tests in `r3bl-open-core` ("When we added integration tests for
  `self_replace`, our test binary kept intermittently failing before the child even
  started..."). Clarify that the bug lives at the boundary between `cargo test`'s
  multi-threaded architecture and Linux `fork()`/`execve()` semantics, not in
  `self_replace` itself. Share the `flock(2)` false summit candidly to reinforce why
  empirical stress testing beats clever-looking kernel assumptions.
- **Domain-agnostic framing:** Make clear that subprocess-isolated executable creation
  applies anywhere a multi-threaded Unix process creates or copies an executable and
  immediately spawns it (plugin loaders, JIT/AOT code generators, build tools,
  self-updaters, and integration test harnesses), not solely TUI or CLI crates.
- **Formatting guardrails:**
    - Use ASCII / Unicode box-drawing diagrams with font-safe glyphs from `docs/boxes.md`
      (never Mermaid diagrams).
    - Use ASCII hyphens (`-`) only for list bullets, table borders, code, and compound
      words (`self-upgrade`, `multi-threaded`, `single-threaded`, `read-only`,
      `cross-platform`, `in-place`, `fork-bomb`, `close-on-exec`, `zero-sleep`,
      `open-file`). Never use em-dashes, en-dashes, or hyphens to connect clauses or
      sentences.
    - Never use `$` or LaTeX math delimiters in prose.

### Workspace Crate Showcase

Ground every pattern in production code from `r3bl-open-core` and link directly to GitHub
source files, `crates.io`, and `docs.rs` so readers can inspect live implementations and
discover all five workspace crates:

- **`r3bl_tui`** (Library):
    - **Role:** Async TUI/CLI engine, process & `PTY` orchestration, hermetic execution
      contexts (`HermeticExecContext`), subprocess-isolated executable staging primitives
      (`tui/src/core/script/exec_file_subprocess.rs`), HTTP/git scripting, and zero-copy
      gap buffer.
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
  direct links to `tui/src/core/script/exec_file_subprocess.rs` and `cmdr/src/self_upgrade/`.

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
      fires only when a child reaches `execve()`.
    - **Why an unrelated `Child B` accidentally holds our writable fd:** Explain the
      three-step quirk from `tui/src/core/script/exec_file_subprocess.rs` (another test
      thread spawns `git status` or `/bin/sh`; `fork()` blindly copies every open fd in
      `cargo test`, including our writable `fd #7`, into `Child B`; `Child B` keeps
      `fd #7` open during post-fork setup until its own `execve()` fires `O_CLOEXEC`).
    - **Microsecond Race Timeline (ASCII Diagram):** Reproduce and explain the exact
      `t = 0 us` through `t = 30 us` timeline from
      `tui/src/core/script/exec_file_subprocess.rs` showing Thread A (`fs::copy`), Thread
      B (`Command::new("/bin/sh").spawn()`), Child B holding writable `fd #7`, Child A
      hitting `ETXTBSY` at `t = 16 us`, and Child B's `execve()` closing `fd #7` 14 us
      too late.
    - **Upstream Ecosystem Context & Reference Links:** Cite
      [`rust-lang/rust#114554`](https://github.com/rust-lang/rust/issues/114554) and
      [`golang/go#22315`](https://github.com/golang/go/issues/22315) to show this is a
      well-known Linux kernel + multi-threaded runtime interaction across languages, along
      with [`O_CLOEXEC`](https://linuxvox.com/blog/when-should-i-use-o-cloexec-when-i-open-file-in-linux/)
      and [`self_replace`](https://docs.rs/self-replace).
    - **Contrived Minimal Reproducer (Trigger `ETXTBSY` Immediately on Linux):** Include a
      self-contained, zero-dependency `std`-only Rust snippet (`src/main.rs`) modeled on
      our real benchmark:
        - Spawn 8 background threads hammering `Command::new("/bin/sh").args(["-c", ":"])`
          with `.current_dir(...)` (simulating concurrent `cargo test` threads calling
          `fork()` + post-fork `chdir` + `execve()`).
        - Concurrently run 4 writer threads × 50 iterations writing and copying a ~64 KiB
          shell script via plain `fs::copy` / `fs::write` and immediately executing it.
        - Cite our real empirical Linux measurement: **66/400 spawns (16.5%: 39/200 copy,
          27/200 write) hit `ErrorKind::ExecutableFileBusy` (`os error 26`) in 0.11s**!
        - Reuse this exact same reproducer in Subsection 4.1 (swapping in subprocess
          isolation) and Section 5 (showing how `flock(2)` still cracked under full
          16-core saturation).

### Section 3: Mental Model

Build a crystal-clear kernel mental model explaining _why_ single-threaded subprocess
isolation makes `ETXTBSY` mathematically impossible with zero `unsafe` and zero retries:

1. **Eliminate Writable Fds from the Multi-Threaded Parent Entirely:**
    - Any writable fd ever opened in the multi-threaded parent process can be inherited by
      a concurrent `fork()`. Instead of trying to chase or drain inherited descriptors
      after the fact, **never open `destination_file_path` for writing in the parent
      process at all**.
    - Delegate creation to a short-lived, strictly **single-threaded** child subprocess
      (`cp -pf --` for copy; `/bin/sh -c 'exec cat > "$1"'` over `stdin` for write).
      Because the child has only one thread, no concurrent `fork()` inside the child can
      ever duplicate its writable fd.
    - Note the `exec` optimization in `/bin/sh -c 'exec cat > "$1"'`: `exec` replaces
      `/bin/sh` with `cat` in place without forking an inner grandchild, and passing the
      destination path via positional argument `"$1"` avoids shell quoting pitfalls.
2. **Natural `stdin` Pipe Drain on the Write Path:**
    - If another thread in `cargo test` calls `fork()` while the parent still holds the
      write end of the child's `stdin` pipe, `Child B` inherits only the pipe write end,
      never `destination_file_path`. `cat` simply waits microseconds for `EOF` until
      `Child B` crosses `execve()`, closes `destination_file_path`, and exits.
3. **Why Linux `kernel/exit.c` `do_exit()` Guarantees `inode->i_writecount == 0`:**
    - Draw an ASCII kernel lifecycle diagram contrasting `do_exit()` teardown order:
        1. `exit_files(tsk)` closes every open fd and runs `__fput()` to completion
           (including `put_write_access(inode)`, dropping `inode->i_writecount` from `1`
           to `0`).
        2. `exit_task_work(tsk)` flushes any deferred task work.
        3. **Only afterward**, `exit_notify(tsk)` transitions the child to `EXIT_ZOMBIE`
           and wakes the parent's `waitpid()`.
    - Therefore, by the instant `Command::output()` or `Child::wait_with_output()` returns
      in the parent, `inode->i_writecount == 0` is a strict kernel invariant.
    - **Replay Timeline (ASCII Diagram):** Include the step-by-step `t = 0 us` to
      `t = 16 us` replay diagram from `tui/src/core/script/exec_file_subprocess.rs`.

### Section 4: Solution Patterns

Walk through four production code patterns directly from `r3bl-open-core`:

1. **Subsection 4.1: Subprocess-Isolated Copy & Write Primitives (`r3bl_tui`):**
    - Show `try_copy_exec_file_via_subprocess` (`cp -pf --`) and
      `try_write_exec_file_via_subprocess` (`/bin/sh -c 'exec cat > "$1"'` with `stdin`
      streaming and `BrokenPipe` handling) in
      `tui/src/core/script/exec_file_subprocess.rs`.
    - Explain why ignoring `BrokenPipe` during `stdin.write_all` before
      `wait_with_output()` surfaces the child's real `stderr` error when the target parent
      directory does not exist or the destination is a directory.
    - Explain why callers of `try_write_exec_file_via_subprocess` can safely call
      `try_set_file_executable` afterward: `chmod(2)` modifies inode metadata directly and
      never opens a writable file descriptor.
    - Explain the `#[cfg(unix)]` vs. `#[cfg(not(unix))]` split: Linux and macOS use POSIX
      `cp` and `/bin/sh` + `cat`; Windows delegates straight to `std::fs::copy` /
      `std::fs::write` because Windows does not use `fork()`, so zero Windows helper
      plumbing is needed!
    - **Before-and-After Reproducer Proof:** Swap plain `fs::copy` / `fs::write` for
      `try_copy_exec_file_via_subprocess` / `try_write_exec_file_via_subprocess` and show
      100/100 storm runs (40,000 spawns) completing with **0 `ETXTBSY` errors**.
2. **Subsection 4.2: Subprocess Isolation for `self_replace` (`r3bl-cmdr`):**
    - Walk through `run_self_replace_happy_test`, `run_self_replace_happy_coordinator`,
      and `run_self_replace_happy_worker` in
      `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
      plus the unhappy-path suite (`ChecksumMismatch`, `HTTP 500`, `EmptyArchive`,
      `ArchiveExtractFailed`) in `self_replace_unhappy_paths.rs`.
    - Show how `try_copy_exec_file_via_subprocess(&current_exe, &isolated_exe)` plugs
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
      (path-traversal guard) + `try_write_exec_file_via_subprocess` +
      `try_set_file_executable` to stage fake `cargo`, `rustup`, and `sudo` executables
      without `ETXTBSY` flakes even when spawned indirectly via `PATH` or `portable-pty`.
4. **Subsection 4.4: Empirical Fork-Storm Stress Testing (`r3bl_tui`):**
    - Walk through `test_subprocess_prevents_etxtbsy_under_concurrent_fork_storm` in
      `tui/src/core/script/exec_file_subprocess.rs`: 8 background `/bin/sh` storm threads
      synchronized via `std::sync::Barrier` with 4 writer threads executing 50 copy + 50
      write cycles of a 64 KiB script (400 freshly created executable spawns per run).
    - Present the full empirical verification table:
        - Plain `fs::copy` / `fs::write`: **66/400 `ETXTBSY` (16.5%)** in 0.11s.
        - `flock(2)` read-only lock barrier: **1/40,000** isolated, **2/400 on Run 1** of
          full 16-core `r3bl_tui` suite.
        - Subprocess isolation: **0/40,000** (100/100 storm soak), **0/8,350** (50/50
          `r3bl-cmdr` lib soak @16T & @32T), **0** across 25× full `r3bl_tui` runs, plus
          0 failures across Linux (`nazmul-mobile.local`), macOS (`nazmul-mac.local`), and
          Windows (`nazmul-win.local`).

### Section 5: Decision Reference (Graveyard of Rejected Strategies)

Present the full graveyard of strategies we evaluated (including the one we actually
shipped, stress-tested, and refuted!) so readers understand every trade-off:

- **Chosen Pattern vs. Rejected Alternatives Table:** Compare all 6 approaches side by
  side (Mechanism, Eliminates `ETXTBSY`?, Zero `unsafe`?, Protects Indirect
  `PATH`/`forkpty()`?, Cross-Platform?, Verdict):
    1. **Single-threaded helper subprocess on Unix + plain `fs` on Windows (Chosen):**
       Mathematically 0% `ETXTBSY` (parent never holds a writable fd; Linux `do_exit()`
       completes `put_write_access(inode)` before `waitpid()`), zero `unsafe`, zero
       retries, works on every filesystem (`tmpfs`, `ext4`, `btrfs`, `FUSE`, `NFS`,
       containers), protects all indirect `PATH`/`portable-pty` callers, and needs zero
       Windows helper binaries.
    2. **`File::lock()` (`flock(2)`) read-only lock barrier (Graveyard: Tried &
       Empirically Refuted!):**
        - Explain the appealing `fd -> OFD #1` vs. `OFD #2` theory (write under `LOCK_EX`,
          drop without `.unlock()`, block on read-only `ro_file.lock()` until `Child B`
          crosses `execve()`).
        - Reveal the real Linux kernel bug in `fs/file_table.c` `__fput()` that broke it
          under our stress test:
          ```text
          Linux fs/file_table.c: __fput(struct file *file):
            1. locks_remove_file(file);          <-- Releases flock(2) & WAKES Thread A on CPU 1!
            2. ima_file_free(file);              <-- Runs AFTER flock(2) is released
            3. file->f_op->release(inode, file); <-- Runs AFTER flock(2) is released
            4. put_write_access(inode);          <-- FINALLY drops i_writecount (1 -> 0)!
          ```
        - Under 16-core CPU saturation, `Child B` on CPU 2 gets preempted between steps 1
          and 4 while Thread A wakes on CPU 1 and calls `execve()`, hitting `ETXTBSY`!
          Also highlight why all 3 observed failures hit `copied` (0 syscalls after
          `ro_file.lock()`) while `written` accidentally escaped due to `statx` + `chmod`
          buying a few microseconds.
    3. **`flock(2)` + Linux `fcntl(F_SETLEASE, F_RDLCK)` probe (Rejected):** Probes
       `atomic_read(&inode->i_writecount) > 0` in Linux `generic_setlease()` to close the
       `__fput()` tail, but requires Linux-only `unsafe` FFI (`rustix` does not wrap
       `F_SETLEASE`) and fails with `EINVAL`/`EOPNOTSUPP`/`EACCES` on some `FUSE`, `NFS`,
       or restricted container mounts.
    4. **Bounded `ETXTBSY` retry + sleep loop at spawn sites (Rejected):** Masks the
       symptom with arbitrary backoff delays and cannot protect indirect spawns via `PATH`
       or third-party `portable-pty` (`forkpty()`).
    5. **Global spawn `Mutex` around `Command` (Rejected):** Fragile; any single unwrapped
       `Command::spawn` or `portable-pty` `forkpty()` reintroduces the race.
    6. **`#[serial]` on executable-copying tests (Rejected):** Serializes only marked
       tests; unrelated non-serial tests in the same binary still call `fork()`.
- **Cross-Platform Behavior Matrix:** Summarize Linux (subprocess `cp -pf --` /
  `/bin/sh -c 'exec cat > "$1"'`, guaranteed `i_writecount == 0` via `do_exit()`), macOS
  (same POSIX subprocess path on APFS), and Windows (direct `std::fs::copy` /
  `std::fs::write`, no `fork()` fd-inheritance race, plus `suppress_wer_dialogs()` for
  crash dialog hygiene in subprocess tests).
- **Quick-Reference ASCII Decision Tree:** When to use plain `fs::copy`/`fs::write` vs.
  `try_copy_exec_file_via_subprocess` / `try_write_exec_file_via_subprocess` vs.
  Coordinator/Worker subprocess isolation.

---

## Implementation Plan

### Phase 1: Blueprint & Narrative Alignment

- [x] Author and update the five-section tutorial blueprint anchored in
      `tui/src/core/script/exec_file_subprocess.rs`, `cmdr/src/self_upgrade/`, and
      `tui/src/core/script/hermetic_exec_context/context.rs`, moving `flock(2)` into the
      Graveyard of Rejected Strategies with the Linux `__fput()` empirical post-mortem.
- [x] Register this task in `task/task_prepare_v0_8_0_meta_task.md` alongside the
      `task/content_*` articles and cross-link it in `task/content_typestate_machine.md`.
- [ ] **Mandatory manual review:** Verify the tutorial blueprint and authoring
      instructions before drafting the article.
    - [ ] `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
    - [ ] `task/content_typestate_machine.md`

### Phase 2: Draft & Verify Tutorial

- [ ] Confirm target output file path (or `developerlife.com` repo path) for the tutorial
      markdown draft.
- [ ] Verify all extracted code snippets, upstream & reference links
      (`rust-lang/rust#114554`, `golang/go#22315`, `flock(2)` man page, `O_CLOEXEC`
      explainer, `self_replace` docs.rs), Linux kernel source references (`fs/file_table.c`
      `__fput()`, `kernel/exit.c` `do_exit()`), and GitHub / `crates.io` / `docs.rs` URLs
      against `r3bl-open-core` `main`.
- [ ] Empirically compile and run the Section 2 contrived minimal reproducer on Linux to
      verify before-and-after terminal captures (plain `fs` failing with `ETXTBSY`,
      `flock(2)` failing under saturation, subprocess isolation passing 100%).
- [ ] Draft Sections 1 through 5 following the `Tutorial Blueprint` and
      `Tone & Style Rules`.
- [ ] Format markdown with `prettier --write` and audit for link accuracy, font-safe ASCII
      diagrams, and prose rules.
- [ ] **Mandatory manual review:** Verify every file created or modified in this phase.
    - [ ] `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`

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
      `Why flock(2) Wasn't Enough for Linux ETXTBSY in Rust Tests (and What Actually Worked)`)
      and prepare a brief first comment summarizing the `O_CLOEXEC` race, the Linux
      `__fput()` `locks_remove_file()` vs. `put_write_access()` discovery, subprocess
      isolation, and `r3bl-open-core` source links.
- [ ] **Reddit:**
    - **`r/rust` (Primary):** Follow Rule 2 (descriptive title, no `[Blog]` tag) and Rule
      6 (at most 1 self-promotion post per week) with `Article` / `Tutorial` flair; pair
      the link with a concise technical summary covering `self_replace` isolation, the
      fork-storm test that refuted `flock(2)`, subprocess isolation, and direct
      `r3bl-open-core` links.
    - **`r/linux` & `r/programming`:** Share the `developerlife.com` article emphasizing
      the Linux `fork()` / `O_CLOEXEC` / `__fput()` / `do_exit()` kernel mechanics and
      cross-language relevance (`rust-lang/rust#114554`, `golang/go#22315`).
- [ ] **LinkedIn:**
    - Draft an engineering post anchored in debugging flaky Linux `cargo test` runs while
      testing `self_replace` across `r3bl-open-core`, highlighting why stress testing
      caught a subtle Linux `__fput()` kernel race in our first `flock(2)` fix and how
      single-threaded subprocess isolation solved it cleanly.
- [ ] **Mandatory manual review:** Review all drafted submission blurbs and social posts
      before publishing.
    - [ ] `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`

### Phase 4: YouTube Video Companion

Turn the published `developerlife.com` article into a concise, high-signal YouTube
engineering deep dive (similar to the `Flat2DArray` / SIMD video workflow):

- [ ] Draft a dedicated YouTube script (`task/yt_script_etxtbsy_subprocess_plan.md`)
      adapted from Sections 1 through 5:
    - **Hook (0:00 to 1:00):** Live terminal demo running the contrived zero-dependency
      reproducer and hitting `os error 26: Text file busy` (`ETXTBSY`) 66/400 times in
      0.11s despite the parent already closing the file.
    - **Context (1:00 to 2:30):** Real-world origin in `r3bl-open-core` (testing
      `self_replace` via Coordinator/Worker subprocess isolation and staging mock
      executables in `HermeticExecContext`).
    - **Kernel Deep Dive (2:30 to 5:00):** Visual walkthrough of `O_CLOEXEC` (no
      `O_CLOFK`), why an unrelated `Child B` accidentally inherits `fd #7`, and the
      `t = 0 us` to `t = 30 us` race timeline.
    - **The Plot Twist: Why `flock(2)` Broke Under Stress (5:00 to 7:00):** Walkthrough
      of our first `flock(2)` read-only lock barrier, watching the fork-storm stress test
      catch it failing under 16-core saturation, and inspecting Linux `fs/file_table.c`
      `__fput()` calling `locks_remove_file()` before `put_write_access(inode)`.
    - **The Real Fix: Single-Threaded Subprocess Isolation (7:00 to 9:00):** Walkthrough
      of `cp -pf --` and `/bin/sh -c 'exec cat > "$1"'`, Linux `kernel/exit.c`
      `do_exit()` ordering guaranteeing `i_writecount == 0` before `waitpid()`, and
      watching 100/100 storm runs (40,000 spawns) pass live.
    - **Graveyard & Takeaways (9:00 to 10:30):** Quick tour of the rejected strategies
      (`flock(2)`, `F_SETLEASE`, retry loops, global mutex, `#[serial]`), cross-platform
      behavior on Linux/macOS/Windows, and links to the `developerlife.com` tutorial and
      `r3bl-open-core` repo.
- [ ] Record live terminal demos (plain `fs` failing, `flock(2)` failing under load, and
      the real `r3bl_tui` `test_subprocess_prevents_etxtbsy_under_concurrent_fork_storm`
      passing 100/100).
- [ ] Cross-link the published YouTube video at the top of the `developerlife.com` article
      and link the article in the video description.
- [ ] **Mandatory manual review:** Review the YouTube script and demo plan before
      recording.
    - [ ] `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`
