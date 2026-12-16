# Task: Eliminating Linux `ETXTBSY` Races with Subprocess Isolation When Testing `self_replace` and Staging Executables

## Overview

This task file contains the blueprint and authoring instructions for generating a
[developerlife.com](https://developerlife.com) tutorial on two tightly connected systems
engineering problems in Rust: safely testing destructive in-place binary replacement
([`self_replace`](https://docs.rs/self-replace)) via subprocess isolation, and eliminating
both directions of the notorious Linux `ETXTBSY` (`"Text file busy"`) race (`fork()` fd
inheritance and live-ELF `MAP_DENYWRITE` overwrites) using single-threaded `/bin/cp`
subprocess isolation plus atomic same-mount `TempDir` staging (`std::fs::rename`), with
zero `unsafe`, zero sleeps, and zero retry loops (plus the empirical war story of why an
initially promising [`flock(2)`](https://manpages.debian.org/flock.2) barrier failed under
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
`sudo`) into a temporary `PATH` directory and ran or overwrote them right away.

Our first fix (`std::fs::File::lock()` / `flock(2)` read-only lock draining) looked
airtight on paper and reduced failures by ~6,600x. When we built an adversarial
`fork()`-storm stress test to verify it under real multi-core Linux CPU saturation,
however, `flock(2)` still flaked because Linux's `fs/file_table.c` `__fput()` releases
`flock(2)` locks (`locks_remove_file()`) **before** calling `put_write_access(inode)`!
Moving destination inode creation into a single-threaded `/bin/cp -pf --` subprocess
targeting a staged file inside a same-mount `TempDir` (`TempDir::try_new_in`,
`tui/src/core/script/exec_file.rs`) and publishing via atomic `std::fs::rename` leverages
Linux `kernel/exit.c` `do_exit()` ordering (`exit_files()` -> `__fput()` ->
`put_write_access(inode)` before `exit_notify()` wakes `waitpid()`), protects against
reverse `ETXTBSY` (`MAP_DENYWRITE`) on live ELF overwrites, and passes our canary-verified
true-`fork()` storm, live-ELF overwrite, and concurrent same-path contention stress suite
with **0 failures**.

**Target Audience:** Intermediate-to-advanced Rust and systems programmers who write
integration tests that copy or generate executables, build self-updating CLI binaries,
stage mock toolchains in hermetic test harnesses, or debug intermittent `ETXTBSY` failures
under multi-threaded runtimes and `cargo test`.

**YouTube Video Companion Potential:** This tutorial is an especially strong candidate to
adapt into a companion **YouTube video**. It has an immediate visual hook (running a
zero-dependency Rust true-`fork()` reproducer in the terminal that proves plain
`fs::copy`, `fs::write`, and even `fs::write(tmp) + fs::rename` all blow up with `ETXTBSY`
/ `os error 26`), a dramatic real-world engineering plot twist (building a clever
`flock(2)` drain, stress-testing it, and catching Linux `__fput()` releasing the lock
before `put_write_access(inode)`, plus catching `posix_spawnp` bypassing `fork()` when
`.current_dir()` is used on modern `glibc`), and a deeply satisfying payoff (combining
`/bin/cp -pf --` same-mount `TempDir` staging with atomic `std::fs::rename` backed by
`do_exit()` ordering, passing forward-`ETXTBSY`, live-ELF `MAP_DENYWRITE` overwrites, and
concurrent same-path contention with 0 failures). See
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
    2. [`task/task_fix_cross_platform_tests.md`](task_fix_cross_platform_tests.md):
       Cross-platform test hardening across Linux, macOS, and Windows
       (`HermeticExecContext`, isolated `self_replace` subprocess tests, and Phase 16
       subprocess-isolated executable staging).
    3. [`task/task_harden_exec_file_etxtbsy.md`](task_harden_exec_file_etxtbsy.md): Atomic
       same-mount `TempDir` staging (`TempDir::try_new_in`), fallible spawn
       handling, and 3-canary contention suite.
    4. `tui/src/core/script/exec_file.rs` & `tui/src/core/script/temp_dir/`: Canonical
       subprocess-isolated implementation (`TempDir::try_new_in`,
       `resolve_destination_parent_dir`, `try_copy_exec_file`, `try_write_exec_file`,
       `ForkStorm`, `test_fork_storm_canary_triggers_etxtbsy_with_unhardened_std_fs`,
       `test_subprocess_prevents_forward_etxtbsy_under_verified_fork_storm`,
       `test_atomic_overwrite_of_running_elf_prevents_reverse_etxtbsy`,
       `test_concurrent_same_path_overwrites_and_executions_never_flake`, and
       `test_direct_cp_canary_fails_under_concurrent_same_path_execution`).
    5. `cmdr/src/self_upgrade/upgrade/swap.rs`: Production `try_apply_extracted_binaries`
       invoking `self_replace::self_replace` and atomic sibling-binary replacement.
    6. `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
       & `self_replace_unhappy_paths.rs`: Coordinator/Worker subprocess isolation tests
       with fork-bomb recursion guards.
    7. `tui/src/core/script/hermetic_exec_context/context.rs`:
       `HermeticExecContext::try_write_exec_file` staging mock executables via
       `try_write_exec_file`.

### Narrative Arc

Follow a five-stage progression where the Coordinator/Worker isolation pattern, the Linux
`fork()`/`O_CLOEXEC` and `MAP_DENYWRITE` root causes, the `/bin/cp` + `std::fs::rename`
atomic same-mount staging fix, and the graveyard of rejected strategies (including our
empirical `flock(2)`, `write + mv`, and direct `/bin/cp` post-mortems) emerge organically
from real `cargo test` failure modes rather than abstract syscall trivia:

```text
┌──────────────────────┐    ┌──────────────────────┐    ┌────────────────────────┐
│ 1. Real-World Origin │───►│  2. Problem Domain   │───►│    3. Mental Model     │
│ (Testing self_replace│    │ (Subprocess isolation│    │ (/bin/cp + rename(2)   │
│  & hermetic mocks)   │    │  + fwd/rev ETXTBSY)  │    │  + do_exit() ordering) │
└──────────────────────┘    └──────────────────────┘    └───────────┬────────────┘
                                                                    │
                            ┌──────────────────────┐    ┌───────────▼────────────┐
                            │ 5. Decision Reference│◄───│  4. Solution Patterns  │
                            │ (Graveyard: flock,   │    │ (Same-mount staging,   │
                            │  mv, direct cp)      │    │  swap, 3-canary suite) │
                            └──────────────────────┘    └────────────────────────┘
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
      (`tui/src/core/script/exec_file.rs`), HTTP/git scripting, and zero-copy gap buffer.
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
  direct links to `tui/src/core/script/exec_file.rs` and `cmdr/src/self_upgrade/`.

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
2. **Challenge 2: Why Copying, Writing, or Overwriting an Executable Races on Linux
   (Forward & Reverse `ETXTBSY`):**
    - **Multi-threaded `cargo test` architecture:** All tests in a test binary run
      concurrently as threads inside one OS process, sharing one file descriptor table.
    - **Forward `ETXTBSY` (`inode->i_writecount > 0` via `fork()` fd inheritance):**
        - **Plain `fs::copy` / `fs::write` returns too early:** Rust's `std::fs` opens the
          destination for writing with `O_CLOEXEC`, writes bytes, closes the parent's fd,
          and returns immediately.
        - **Why `O_CLOEXEC` is not enough:** Linux has no `O_CLOFK` ("close-on-`fork`")
          flag;
          [`O_CLOEXEC`](https://linuxvox.com/blog/when-should-i-use-o-cloexec-when-i-open-file-in-linux/)
          fires only when a child reaches `execve()`.
        - **Why an unrelated `Child B` accidentally holds our writable fd:** Explain the
          three-step quirk from `tui/src/core/script/exec_file.rs` (another test thread
          spawns a bare program with a custom `PATH` or calls `portable-pty` `forkpty()`;
          `fork()` blindly copies every open fd in `cargo test`, including our writable
          `fd #76`, into `Child B`; `Child B` keeps `fd #76` open during post-fork setup
          and `PATH` traversal until its own `execve()` fires `O_CLOEXEC`).
        - **Microsecond Race Timeline (ASCII Diagram):** Reproduce and explain the exact
          `t = 0 us` through `t = 30 us` timeline from `tui/src/core/script/exec_file.rs`
          showing Thread A (`fs::copy`), Thread B (`Command::new("sh").spawn()`), Child B
          holding writable `fd #76`, Child A hitting `ETXTBSY` at `t = 16 us`, and Child
          B's `execve()` closing `fd #76` 14 us too late.
    - **Reverse `ETXTBSY` (`inode->i_writecount < 0`, `MAP_DENYWRITE`) & torn
      overwrites:**
        - When Linux executes a native ELF binary, `fs/binfmt_elf.c` maps it with
          `MAP_DENYWRITE` (decrementing `inode->i_writecount < 0`). Any in-place
          `O_WRONLY | O_TRUNC` open on that actively executing binary fails with `ETXTBSY`
          in the reverse direction.
        - Even for `#!` scripts, overwriting an existing executable directly in place
          (including direct `/bin/cp -pf -- <src> <dst>`) truncates or
          unlinks-and-recreates `<dst>` non-atomically, exposing `ENOENT`, half-written
          scripts (`ENOEXEC` or torn output), or `0o644` `EACCES` permission windows to
          concurrent executors.
    - **Upstream Ecosystem Context & Reference Links:** Cite
      [`rust-lang/rust#114554`](https://github.com/rust-lang/rust/issues/114554) and
      [`golang/go#22315`](https://github.com/golang/go/issues/22315) to show this is a
      well-known Linux kernel + multi-threaded runtime interaction across languages, along
      with
      [`O_CLOEXEC`](https://linuxvox.com/blog/when-should-i-use-o-cloexec-when-i-open-file-in-linux/)
      and [`self_replace`](https://docs.rs/self-replace).
    - **Contrived Minimal Reproducer (True-`fork()` Canary on Modern Linux):** Include a
      self-contained, zero-dependency `std`-only Rust snippet (`src/main.rs`) modeled on
      our `ForkStorm` canary (`tui/src/core/script/exec_file.rs`):
        - Explain the critical `posix_spawnp` trap:
          `Command::new("/bin/sh").current_dir(&cwd)` no longer calls `fork()` on modern
          Linux (`glibc >= 2.29` / `musl`) because Rust's `std`
          (`library/std/src/sys/process/unix/unix.rs`) resolves
          `posix_spawn_file_actions_addchdir_np` and takes the `CLONE_VM | CLONE_VFORK`
          fast path!
        - Instead, spawn bare
          `Command::new("sh").args(["-c", ":"]).env("PATH", &storm_path)` where
          `storm_path` prepends dummy directories inside a `TempDir` before
          `/usr/bin:/bin`, and maintain a FIFO `VecDeque<Child>` of batched in-flight
          children across background threads. Because
          `env_saw_path() && !program_is_path()` is true in `std`, Rust bypasses
          `posix_spawnp` and executes **true `fork()`**, walking every dummy `PATH`
          directory via `execve()` in `Child B` before `O_CLOEXEC` fires (matching real
          `HermeticExecContext` `PATH` lookups).
        - Concurrently run 8 worker threads writing/copying a `256 KiB` `#!` script via
          all three unhardened `std::fs` strategies (`fs::copy`, `fs::write + chmod`, and
          `fs::write(sibling_tmp) + chmod + fs::rename`) and immediately spawning it.
        - Show how all three unhardened strategies reproduce
          `ErrorKind::ExecutableFileBusy` (`os error 26`), proving both that the storm
          triggers real kernel `ETXTBSY` and why in-process `write + rename/mv` fails
          without `/bin/cp`.
        - Also show the 10-line deterministic live-ELF reverse-`ETXTBSY` canary
          (`cp /bin/sh`, spawn `-c "echo ready; read _ || true"`, wait for `"ready\n"`,
          open for writing and catch `ExecutableFileBusy`).
        - Reuse these exact same canaries in Subsection 4.1, Subsection 4.4, and
          Section 5.

### Section 3: Mental Model

Build a crystal-clear kernel mental model explaining _why_ single-threaded `/bin/cp`
subprocess isolation plus atomic same-mount `std::fs::rename` eliminates **both** forward
and reverse `ETXTBSY` with zero `unsafe` and zero retries:

1. **Break Inode Identity via Single-Threaded `/bin/cp -pf --` (`i_writecount == 0`):**
    - Any writable fd ever opened to `<dst>`'s inode in the multi-threaded parent can be
      inherited by a concurrent `fork()`. Even writing to a temp file in the parent
      (`Inode A`) and calling `fs::rename(tmp, dst)` or `/bin/mv tmp dst` on the same
      mount still hits forward `ETXTBSY`, because same-mount `rename(2)` moves **that
      exact poisoned `Inode A`** onto `<dst>` while `Child B` holds a writable fd to it!
    - Instead, `try_copy_exec_file` and `try_write_exec_file` delegate destination inode
      creation to a short-lived, strictly **single-threaded** `/bin/cp -pf --` child
      subprocess (hardcoding `/bin/cp` so a mutated `PATH` cannot shadow it) writing to a
      staged `TempDirChildPath` (`staged_exec`) inside an exclusive same-mount `TempDir`
      created directly in `dst`'s parent directory via `TempDir::try_new_in`.
    - For in-memory bytes (`try_write_exec_file`), stage `content_bytes` via `fs::write`
      into an unexecuted temporary file inside a disposable `TempDir`
      (`TempDir::try_new()`, combining `generate_friendly_random_id` with atomic
      `fs::create_dir` and RAII drop cleanup), pre-apply `0o755` permissions via
      `fs::set_permissions` (`chmod(2)`, zero fds), and delegate to `try_copy_exec_file`.
      `/bin/cp -pf` opens the staging file read-only (`O_RDONLY`, unaffected by any forked
      child) and mints a **brand-new `Inode B`** (`0o755`) at `<staged_exec>`.
    - Contrast why staging + `/bin/cp` is cleaner and safer than streaming bytes over
      `Stdio::piped()` into `/bin/sh -c 'exec /bin/cat > "$1"'`: it eliminates shell
      spawning, `BrokenPipe` handling, and pipe write-end fd inheritance across concurrent
      `fork()`s (which delays `EOF` on Linux and risks permanent `EOF` hangs on macOS,
      where Darwin lacks atomic `pipe2(O_CLOEXEC)`).
2. **Swap the Directory Entry Atomically via In-Process `std::fs::rename` (Zero Fds):**
    - Once `/bin/cp` exits, `<staged_exec>` (`Inode B`, `i_writecount == 0`, already
      `0o755`) lives inside the staging `TempDir` on the exact same mount as `<dst>`.
    - Calling `std::fs::rename(&staged_exec, &dst)` executes a single in-process
      `rename(2)` VFS metadata syscall opening **zero file descriptors** (nothing for a
      concurrent `fork()` to inherit), and `TempDir::drop` (`remove_dir_all`) deletes the
      emptied staging directory automatically (or cleans up both the directory and any
      partial file on error).
    - Because `rename(2)` only updates the directory entry (`<dst> -> Inode B`) without
      opening the old inode for writing:
        - Live ELF binaries mapped with `MAP_DENYWRITE` (`i_writecount < 0`) continue
          executing uninterrupted on their old unlinked inode while new spawns invoke
          `Inode B` with zero reverse `ETXTBSY`.
        - Concurrent executors on `<dst>` never observe `ENOENT`, `0`-byte or half-written
          files (`ENOEXEC`), or transient `0o644` `EACCES` permission windows.
    - Explain why in-process `std::fs::rename` beats spawning `/bin/mv` after `/bin/cp`:
      `/bin/mv` on the same mount invokes the exact same `rename(2)` syscall while
      doubling subprocess `fork`/`exec` overhead, and `/bin/mv -f file existing_dir`
      silently moves `file` _inside_ `existing_dir`, whereas `std::fs::rename` atomically
      fails with `EISDIR`.
3. **Why Linux `kernel/exit.c` `do_exit()` Guarantees `inode->i_writecount == 0`:**
    - Draw an ASCII kernel lifecycle diagram contrasting `do_exit()` teardown order:
        1. `exit_files(tsk)` closes every open fd and runs `__fput()` to completion
           (including `put_write_access(inode)`, dropping `Inode B`'s `i_writecount` from
           `1` to `0`).
        2. `exit_task_work(tsk)` flushes any deferred task work.
        3. **Only afterward**, `exit_notify(tsk)` transitions the child to `EXIT_ZOMBIE`
           and wakes the parent's `waitpid()`.
    - Therefore, by the instant `Command::output()` returns in the parent, `Inode B`'s
      `i_writecount == 0` is a strict kernel invariant before `std::fs::rename` publishes
      `<dst>`.
    - **Replay Timeline (ASCII Diagram):** Include the updated `t = 0 us` to `t = 16 us`
      replay diagram from `tui/src/core/script/exec_file.rs` showing `/bin/cp` minting
      `Inode B` at `<staged_exec>` inside a same-mount `TempDir` + zero-fd
      `std::fs::rename(<staged_exec>, <dst>)`.

### Section 4: Solution Patterns

Walk through four production code patterns directly from `r3bl-open-core`:

1. **Subsection 4.1: Subprocess-Isolated Atomic Copy & Write Primitives (`r3bl_tui`):**
    - Show `TempDir::try_new_in` (`tui/src/core/script/temp_dir/temp_dir_struct.rs`),
      `resolve_destination_parent_dir`, `try_copy_exec_file` (pre-checks +
      `TempDir::try_new_in(parent_dir)` + `TempDirChildPath` `staged_exec` +
      `/bin/cp -pf --` + fallible spawn `io::Result` propagation + atomic
      `std::fs::rename` + automatic `TempDir::drop` cleanup), and `try_write_exec_file`
      (disposable `TempDir` via `TempDir::try_new()` + `fs::write` + pre-`chmod 0o755`
      via `fs::set_permissions` + `try_copy_exec_file` delegation) in
      `tui/src/core/script/exec_file.rs`.
    - Explain the boundary guards and RAII simplification in `try_copy_exec_file`:
        - `destination_file_path.is_dir()` (`stat(2)`, zero fds) returns
          `io::ErrorKind::IsADirectory` before touching anything.
        - `resolve_destination_parent_dir` validates `file_name()` (rejecting empty or
          terminal-less paths like `""` and `".."` with `io::ErrorKind::InvalidInput`) and
          normalizes empty `parent()` on bare relative paths like `"foo.sh"` to
          `Path::new(".")`.
        - Creating a same-mount `TempDir` via `TempDir::try_new_in(parent_dir)` validates
          `parent_dir` inside `TempDir`'s private `try_new_impl` chokepoint (rejecting
          empty or `..`-traversal paths with
          `io::ErrorKind::InvalidInput` and anchoring relative `.` via
          `std::path::absolute` before `std::fs::create_dir` runs so `TempDir::drop`
          stays safe across `CWD` changes), fails fast with `io::ErrorKind::NotFound` if
          `parent_dir` does not exist (never creating missing ancestors), handles
          non-UTF-8 Unix destination filenames cleanly (because the staged file uses plain
          ASCII `staged_exec` and only `fs::rename` touches `dst`), and reuses
          `TempDir::drop` (`remove_dir_all`) for automatic cleanup on both success and
          failure without any custom guard or `disarm()` flag.
        - Fallible `.map_err(...)` on `/bin/cp` spawn replaces process-crashing `panic!`
          under `EAGAIN`/`EMFILE`/`ENFILE` or non-FHS containers.
    - Explain why `try_write_exec_file` pre-applies `0o755` on `staging_file` before
      `/bin/cp -pf`: `<dst>` lands on disk already executable (`0o755`) at the exact
      atomic instant `rename(2)` publishes it, closing the `0o644` `EACCES` window while
      keeping downstream `try_set_file_executable` calls (such as `HermeticExecContext`)
      idempotent (`chmod(2)` opens zero fds).
    - Explain the `#[cfg(unix)]` vs. `#[cfg(not(unix))]` split: Linux and macOS unify both
      helpers inside `#[cfg(unix)] mod unix_impl` onto `/bin/cp -pf --` + same-mount
      `std::fs::rename`; Windows delegates straight to `std::fs::copy` / `std::fs::write`
      because Windows does not use `fork()`, so zero Windows helper plumbing is needed!
    - **Before-and-After Reproducer Proof:** Swap unhardened `std::fs` calls for
      `try_copy_exec_file` / `try_write_exec_file` under the verified true-`fork()`
      `ForkStorm` and live-ELF overwrite canary and show **0 errors** and **0 leftover
      staging directories**.
2. **Subsection 4.2: Subprocess Isolation for `self_replace` (`r3bl-cmdr`):**
    - Walk through `run_self_replace_happy_test`, `run_self_replace_happy_coordinator`,
      and `run_self_replace_happy_worker` in
      `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
      plus the unhappy-path suite (`ChecksumMismatch`, `HTTP 500`, `EmptyArchive`,
      `ArchiveExtractFailed`) in `self_replace_unhappy_paths.rs`.
    - Show how `try_copy_exec_file(&current_exe, &isolated_exe)` plugs directly into the
      coordinator before `Command::new(&isolated_exe)`.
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
      (path-traversal guard) + `try_write_exec_file` + idempotent
      `try_set_file_executable` to stage fake `cargo`, `rustup`, and `sudo` executables
      without `ETXTBSY` or `0o644` `EACCES` flakes even when spawned indirectly via `PATH`
      or `portable-pty`.
4. **Subsection 4.4: Canary-Verified True-`fork()` & Contention Stress Testing
   (`r3bl_tui`):**
    - Walk through all five adversarial tests and the shared fixture in
      `tui/src/core/script/exec_file.rs`:
        1. **Shared `ForkStorm` fixture (`#[cfg(unix)]`, zero `unsafe`):** Bare `"sh"` +
           `.env("PATH", ...)` with dummy prefix directories and batched `VecDeque<Child>`
           in-flight spawns, bypassing `posix_spawnp`.
        2. **Canary #1 (`test_fork_storm_canary_triggers_etxtbsy_with_unhardened_std_fs`,
           Linux):** Proves `ForkStorm` triggers `ErrorKind::ExecutableFileBusy` across
           all three unhardened strategies (`fs::copy`, `fs::write + chmod`, and
           `fs::write(sibling_tmp) + chmod + fs::rename`), preventing vacuous passes and
           empirically refuting in-process `write + mv/rename`.
        3. **Proof #1
           (`test_subprocess_prevents_forward_etxtbsy_under_verified_fork_storm`, Unix):**
           `4` writer threads × (`50` copy + `50` write) cycles = `400` immediate spawns
           of a `256 KiB` script under the exact verified `ForkStorm`, asserting **0
           errors** and **0 leftover staging directories**.
        4. **Canary #2 + Proof #2a
           (`test_atomic_overwrite_of_running_elf_prevents_reverse_etxtbsy`, Linux):**
           Zero `sleep` calls (uses piped `"ready\n"` synchronization); asserts in-place
           `OpenOptions::write(true)` on live `/bin/sh` fails with `ExecutableFileBusy`
           (`MAP_DENYWRITE`), then proves both `try_copy_exec_file` and
           `try_write_exec_file` overwrite it cleanly while running and leave **0 leftover
           staging directories**.
        5. **Proof #2b (`test_concurrent_same_path_overwrites_and_executions_never_flake`,
           Unix):** `4` writers (`2` copy, `2` write) hammer `200` concurrent overwrites
           onto one shared `shared_target.sh` path between `"v1"` and `"v2"` while `4`
           executors continuously spawn it under `ForkStorm` load, asserting **0
           `ETXTBSY`**, **0 `ENOENT`**, **0 `EACCES`**, **0 torn outputs**, and **0
           leftover staging directories**.
        6. **Canary #3
           (`test_direct_cp_canary_fails_under_concurrent_same_path_execution`, Linux):**
           Runs `4` writer threads executing direct `/bin/cp -pf --` onto a shared
           `256 KiB` script (omitting same-mount staging + `fs::rename`) against `4`
           concurrent executor threads and proves executors reproducibly observe
           non-atomic overwrite failures (`ETXTBSY`, `ENOENT`, `EACCES`, `ENOEXEC`,
           non-zero exit, or torn/empty `stdout`).

### Section 5: Decision Reference (Graveyard of Rejected Strategies)

Present the full graveyard of strategies we evaluated (including the ones we tried,
stress-tested, and refuted with our canary suite!) so readers understand every trade-off:

- **Chosen Pattern vs. Rejected Alternatives Table:** Compare all 8 approaches side by
  side (Mechanism, Eliminates Forward `ETXTBSY`?, Prevents Reverse `ETXTBSY` / Torn
  Writes?, Zero `unsafe`?, Protects Indirect `PATH`/`forkpty()`?, Verdict):
    1. **Single-threaded `/bin/cp -pf --` into a same-mount `TempDir`
       (`TempDir::try_new_in`) + atomic `std::fs::rename` on Unix + plain `fs`
       on Windows (Chosen):** Mathematically 0% forward `ETXTBSY` (`/bin/cp` breaks inode
       identity and Linux `do_exit()` finishes `put_write_access(inode)` before
       `waitpid()`), 0% reverse `ETXTBSY` and 0% torn overwrites (`fs::rename` swaps
       directory entry atomically with zero open fds and pre-applied `0o755`), zero
       `unsafe`, zero retries, automatic `TempDir::drop` cleanup, works on every
       filesystem (`tmpfs`, `ext4`, `btrfs`, `FUSE`, `NFS`, containers), protects all
       indirect `PATH`/`portable-pty` callers, and needs zero Windows helper binaries.
    2. **In-process `fs::write(tmp)` + `/bin/mv` or `std::fs::rename` without `/bin/cp`
       (Graveyard: Empirically Refuted by Canary #1!):** Writing `tmp` in the
       multi-threaded parent opens `Inode A` for writing, letting a concurrent `fork()`
       inherit a writable fd. On the same mount, `/bin/mv` and `std::fs::rename` preserve
       that exact poisoned `Inode A` onto `<dst>`, so immediate `execve()` still fails
       with forward `ETXTBSY`.
    3. **Direct `/bin/cp -pf -- <src> <dst>` without same-mount staging + `fs::rename`
       (Graveyard: Refuted by Canary #2 & Canary #3!):** Eliminates forward `ETXTBSY` on
       new files, yet overwrites `<dst>` non-atomically: truncating or unlinking `<dst>`
       mid-stream breaks live-ELF `MAP_DENYWRITE` overwrites and exposes `ENOENT`,
       half-written scripts, or `0o644` `EACCES` windows under concurrent readers.
    4. **`File::lock()` (`flock(2)`) read-only lock barrier (Graveyard: Tried &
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
    5. **`flock(2)` + Linux `fcntl(F_SETLEASE, F_RDLCK)` probe (Rejected):** Probes
       `atomic_read(&inode->i_writecount) > 0` in Linux `generic_setlease()` to close the
       `__fput()` tail, but requires Linux-only `unsafe` FFI (`rustix` does not wrap
       `F_SETLEASE`) and fails with `EINVAL`/`EOPNOTSUPP`/`EACCES` on some `FUSE`, `NFS`,
       or restricted container mounts.
    6. **Bounded `ETXTBSY` busy-retry + timeout loop at `copy`/`write` or `spawn` sites
       (Rejected):** Walk through the intuitive thought experiment ("Why not just
       anticipate `ETXTBSY` when copying, writing, or spawning an executable and retry
       with a max timeout?") and prove why it breaks down across four distinct Unix kernel
       behaviors:
        - **Causal inversion on forward `ETXTBSY` (`copy`/`write` retries never
          trigger):** Creating a new executable via `std::fs::copy` or `std::fs::write`
          succeeds 100% of the time with `Ok(())` and never returns `ETXTBSY`. While its
          writable fd was open in our multi-threaded parent, a concurrent `fork()`
          duplicated that writable fd into an unrelated `Child B`, so `copy`/`write`
          returns `Ok(())` on attempt #1 while silently handing back a poisoned inode
          (`inode->i_writecount > 0`). `ETXTBSY` only explodes later when a caller invokes
          `execve()`.
        - **Uncontrolled indirect `execve()` sites (`spawn` retries miss external
          callers):** Moving the retry loop to `Command::spawn` only helps direct Rust
          callers. When `HermeticExecContext::try_write_exec_file` stages mock executables
          (`cargo`, `rustup`, `sudo`) into a temporary `PATH` directory, `execve()`
          happens inside a child shell (`/bin/sh` immediately aborts with exit status
          `126: Text file busy`), a subcommand walking `PATH`, or third-party
          `portable-pty` (`forkpty()`), none of which run our retry loop.
        - **Process-lifetime lockouts on reverse `ETXTBSY` (`copy`/`write` retries time
          out or deadlock):** The only case where `copy` or `write` itself receives
          `ETXTBSY` is overwriting an actively running native ELF binary in place
          (`MAP_DENYWRITE`, `inode->i_writecount < 0`). That kernel lock stays active for
          the entire lifetime of the running process (seconds, minutes, or indefinitely if
          blocked on `stdin` or performing a self-upgrade), so a bounded retry loop spins
          until its timeout and fails (or deadlocks if the running process awaits the
          writer). By contrast, same-mount staging plus `std::fs::rename` succeeds in 0 ms
          with zero retries because `rename(2)` atomically replaces the directory entry
          without opening the running inode for writing.
        - **Silent torn execution on `#!` scripts (no `ETXTBSY` returned to retry):**
          Linux only sets `MAP_DENYWRITE` on native ELF binaries (`fs/binfmt_elf.c`), not
          on `#!` scripts (`fs/binfmt_script.c`). Overwriting a `#!` script in place
          (`O_TRUNC`, chunked writes, then `chmod`) never raises `ETXTBSY`; concurrent
          executors instead silently execute a `0`-byte truncated file (`EOF` with empty
          `stdout`), hit half-written shell commands (`ENOEXEC` or syntax errors), or hit
          transient `0o644` `EACCES` errors that an `ETXTBSY` retry loop never detects.
    7. **Global spawn `Mutex` around `Command` (Rejected):** Fragile; any single unwrapped
       `Command::spawn` or `portable-pty` `forkpty()` reintroduces the race.
    8. **`#[serial]` on executable-copying tests (Rejected):** Serializes only marked
       tests; unrelated non-serial tests in the same binary still call `fork()`.
- **Cross-Platform Behavior Matrix:** Summarize Linux (subprocess `/bin/cp -pf --` into a
  same-mount `TempDir` created via `TempDir::try_new_in` + `TempDirChildPath`
  + atomic `std::fs::rename` directly for copy and via an unexecuted `/tmp` pre-`chmod`ed
  `0o755` staging file for write, with `is_dir()` `stat(2)` guard,
  `resolve_destination_parent_dir` validation, automatic `TempDir::drop` RAII cleanup, and
  guaranteed `i_writecount == 0` via `do_exit()`), macOS (same POSIX `/bin/cp` +
  `fs::rename` path on APFS), and Windows (direct `std::fs::copy` / `std::fs::write`, no
  `fork()` fd-inheritance race, plus `suppress_wer_dialogs()` for crash dialog hygiene in
  subprocess tests).
- **Quick-Reference ASCII Decision Tree:** When to use plain `fs::copy`/`fs::write` vs.
  `try_copy_exec_file` / `try_write_exec_file` vs. Coordinator/Worker subprocess
  isolation.

---

## Implementation Plan

### Phase 1: Blueprint & Narrative Alignment

- [x] Author and update the five-section tutorial blueprint anchored in
      `tui/src/core/script/exec_file.rs`, `cmdr/src/self_upgrade/`, and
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
      explainer, `self_replace` docs.rs), Linux kernel source references
      (`fs/file_table.c` `__fput()`, `kernel/exit.c` `do_exit()`), and GitHub /
      `crates.io` / `docs.rs` URLs against `r3bl-open-core` `main`.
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
    - **Hook (0:00 to 1:00):** Live terminal demo running the true-`fork()` canary
      (`Command::new("sh").env("PATH", ...)` + batched in-flight children) and watching
      plain `fs::copy`, `fs::write`, and even `fs::write(sibling_tmp) + fs::rename` all
      hit `os error 26: Text file busy` (`ETXTBSY`) despite the parent already closing the
      file (and contrasting why `Command::new("/bin/sh").current_dir(...)` silently takes
      `posix_spawnp` on `glibc >= 2.29`).
    - **Context (1:00 to 2:30):** Real-world origin in `r3bl-open-core` (testing
      `self_replace` via Coordinator/Worker subprocess isolation and staging/overwriting
      mock executables in `HermeticExecContext`).
    - **Kernel Deep Dive (2:30 to 5:00):** Visual walkthrough of both directions: forward
      `ETXTBSY` (`O_CLOEXEC` with no `O_CLOFK`, `Child B` inheriting `fd #76`, `t = 0 us`
      to `t = 30 us` timeline) and reverse `ETXTBSY` (`MAP_DENYWRITE`, `i_writecount < 0`)
      plus torn-file hazards during live overwrites.
    - **The Plot Twist: Why `flock(2)` (and `write + mv`) Broke Under Stress (5:00 to
      7:00):** Walkthrough of our first `flock(2)` read-only lock barrier catching Linux
      `fs/file_table.c` `__fput()` calling `locks_remove_file()` before
      `put_write_access(inode)`, plus why `write(tmp) + mv/rename` fails the Canary #1
      test because same-mount `rename(2)` preserves the poisoned parent inode.
    - **The Real Fix: `/bin/cp` Same-Mount `TempDir` Staging + Atomic `fs::rename` (7:00
      to 9:00):** Walkthrough of `TempDir::try_new_in` + `TempDirChildPath`
      (reusing `TempDir::drop` RAII cleanup with no custom guard), pre-`chmod 0o755`
      staging,
      `/bin/cp -pf --` breaking inode identity (`Inode B`, `do_exit()` guaranteeing
      `i_writecount == 0` before `waitpid()`), and zero-fd `std::fs::rename` atomically
      publishing `<dst>` (beating both `/bin/mv` and direct `/bin/cp`).
    - **Graveyard & Live Verification (9:00 to 10:30):** Quick tour of why bounded
      `ETXTBSY` busy-retry loops fail (`copy`/`write` causal inversion, indirect `PATH`
      and `portable-pty` spawns, `MAP_DENYWRITE` process-lifetime lockouts, and silent
      torn `#!` scripts), the live-ELF `MAP_DENYWRITE` overwrite canary (Canary #2), the
      direct-`/bin/cp` contention canary (Canary #3), the 4-writer + 4-executor same-path
      contention stress test passing with 0 failures, cross-platform behavior on
      Linux/macOS/Windows, and links to the `developerlife.com` tutorial and
      `r3bl-open-core` repo.
- [ ] Record live terminal demos (true-`fork()` canary hitting `ETXTBSY` across
      `fs::copy`, `fs::write`, and `fs::write + fs::rename`; `flock(2)` failing under
      load; live-ELF `MAP_DENYWRITE` canary + atomic overwrite; and the real `r3bl_tui`
      `exec_file` canary and contention suite passing cleanly).
- [ ] Cross-link the published YouTube video at the top of the `developerlife.com` article
      and link the article in the video description.
- [ ] **Mandatory manual review:** Review the YouTube script and demo plan before
      recording.
    - [ ] `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`
