# Why Good Docs and Real Code Tests Matter

Good documentation and testing real code (not mocks) are the two foundations of how we
build software at [R3BL]. Neither is an afterthought: both are built into our tooling and
checked on every release alongside production Rust code.

We are not alone in this discipline. Other reliable systems take the same approach, as
Richard Hipp discusses in [Reliability Lessons From SQLite]. We reached the same
conclusions while building software at [R3BL].

## Part 1: Why Good Docs Matter

### Writing Docs Produces Better Code

We write thorough documentation primarily because it makes the code itself better.
Explaining how code works in plain language (to someone who doesn't know the code) uses a
different part of the mind/body than writing it. These are two fundamentally different
processes. Leveraging a different part of the mind/body to engage in this different
process exposes accidental complexity, design gaps, and missing edge cases that coding
alone misses, and that tests alone do not catch.

### Useful Side Benefits

We do not write documentation to chase adoption metrics, though it happens to carry a
clear side benefit: research consistently shows developers evaluate open source software
much more favorably when it has good docs.

1. Built for ALL humans (not just some humans):
    - Not everyone had the same educational opportunities or speaks English as a first
      language.
    - Clear docs matter especially to newcomers and underrepresented groups, and roughly
      25% of the open source community has limited English proficiency ([GitHub Open
      Source Survey]).
    - Rather than putting the burden on the reader, we explain technical terms and OS
      constructs directly and link to references so people with diverse educational,
      cultural, and socioeconomic backgrounds can follow along.
2. Docs are how developers learn and build trust in a crate:
    - Documentation is the #1 evaluation criterion in Rust ([RFC 1824]).
    - 91% of practitioners rely on documentation for adoption ([2024 academic study]).
    - 84% learn from technical docs, and 90% of them use API docs like `docs.rs` ([Stack
      Overflow 2024 Developer Survey]).
    - Clear docs build trust in a library's correctness ([library adoption in public
      software repositories]).
3. Good docs are rare:
    - 93% of developers run into missing or outdated docs ([GitHub Open Source Survey]).
    - 60% of contributors rarely or never write docs, so maintaining them stands out
      ([GitHub Open Source Survey]).

### How We Build Docs

We pair clear writing practices with automated tools so our docs never go stale:

- ASCII diagrams (`docs/boxes.md`):
    - Friction and constraints are good for creativity and design.
    - We use ASCII diagrams exclusively because they are hard to draw. We have to keep the
      system described by the diagrams simple, due to the constraints imposed on us by
      ASCII diagrams.
    - This friction and constraint forces us to redesign our systems to prune accidental
      complexity and simplify the design & code itself so that they can be expressed in
      simple ASCII diagrams.
    - Every diagram uses glyphs from [`docs/boxes.md`] that render cleanly across Linux,
      macOS, and Windows fonts.
- Inverted pyramid layout:
    - Module and trait docs explain the big picture and diagrams up front.
    - Method docs stay short for IDE tooltips.
- Pedagogical links:
    - Codified in our [write-documentation skill] (in [`r3bl-code-style-guide-skills`]).
    - Links technical terms like `[RAII]`, `[PTY]`, and OS syscalls to Wikipedia or Debian
      man pages so newcomers are not left behind.
- Compiler checked intra-doc links (`--document-private-items`):
    - We link directly to types, fields, methods, and symbols in the code itself, so docs
      never go stale: renaming or removing a symbol breaks the doc build.
    - `--document-private-items` is enabled in `.cargo/config.toml`,
      `./check.fish --quick-doc`, and `[package.metadata.docs.rs]`, so internal modules
      and tests get the same compiler checked links as the public API.
- Compiled doctests:
    - Hundreds of compiled doctests run via `cargo test --doc -q` so code examples stay in
      sync with the codebase.
    - Linux examples use hidden `linux_only` wrappers so real types appear in docs without
      breaking macOS or Windows builds.
- `cargo-rustdoc-fmt`:
    - Our CST rustdoc formatter in `r3bl-build-infra` has zero regex dependencies.
    - Aligns Markdown tables, moves inline links to bottom reference links, and links
      dozens of common domain terms.
    - Supports `--lines` and `--fences-only` without touching code blocks.
- Link checking (`lychee`):
    - Checks external URLs across rustdocs, READMEs, `CHANGELOG.md`, and release notes
      using `lychee.toml`.

## Part 2: Why We Test Real Code (Not Mocks)

Mocks only test what we _think_ the system does; real code tests verify what it _actually_
does.

At OS boundaries (kernels, terminals, `PTY`s, child processes, filesystems, and sockets),
mocks allow tests to pass where real code deadlocks, leaks descriptors, or breaks on
different OSes.

Testing real code verifies actual OS and runtime behavior, while sophisticated fixtures
that inject failures let us exercise error paths that are hard or impossible to trigger
reliably in a normal OS environment.

### How We Test Real Code

Across the workspace, we run **thousands of unit and integration tests** alongside
**hundreds of compiled doctests** (`cargo test --all-targets -q` and
`cargo test --doc -q`).

Here are some highlights of how we test real OS boundaries and inject failures:

- Real `PTY` tests:
    - `generate_pty_test!` in `r3bl_tui` spawns isolated child processes attached to real
      Unix `PTY`s (Linux/macOS) and Windows `ConPTY`.
    - Tests send real keystrokes, switch raw mode, resize windows, verify child exits, and
      check rendered output without a human at the keyboard.
- Protocol, reactor, and visual tests:
    - `VT-100` / `ANSI` input parsers use 3 layers: real terminal validation, round trip
      tests (including split `ESC`/`OSC` byte chunks), and `PTY` integration tests,
      alongside Markdown parser conformance snapshots.
    - Reactor thread tests (`RRT`) inject worker panics and OS resource allocation errors
      to verify self healing and restarts.
    - UI tests assert exact rendered cells in `OfsBuf` and our in memory `VT-100` emulator
      (`OfsBufVT100`).
- Isolated subprocesses:
    - `HermeticExecContext` and `generate_isolated_process_test!` run real binaries with
      clean environment variables, working directories, and temp folders so parallel tests
      never contaminate each other's process state or `termios` settings.
    - Fixtures can compile real fake toolchain binaries (such as `rustup` and `cargo`)
      onto a hermetic `PATH` to trigger install and rollback failure paths without
      touching the host machine.
- Local HTTP servers (`mockito`):
    - HTTP clients talk to real local loopback TCP servers started by `mockito` instead of
      fake HTTP traits.
    - Fixtures inject connection refused errors, HTTP 500s, corrupt gzip archives, and
      malformed JSONC to exercise unhappy paths over real sockets.
- Linux `ETXTBSY` kernel proofs:
    - `tui/src/core/script/exec_file.rs` pairs negative control canaries with
      multithreaded stress tests under real Linux kernel semantics (`ForkStorm`, a live
      ELF `MAP_DENYWRITE` child, and concurrent overwrites).
    - Proves naive `fs::copy`/`fs::write` and direct `/bin/cp` fail with [`ETXTBSY`],
      while our staged atomic replacement completes with zero errors.
- No test bloat and native OS runs:
    - Tests target _our_ branches, state transitions, and error paths, never `std` or
      derive macros (`check-test-coverage` and `organize-tests` skills), verified with
      `fish run.fish cov` (`cargo-llvm-cov`).
    - `/test-cross-platform` runs the full suite concurrently on real Linux, macOS, and
      Windows hosts before releases.
- Public `test_fixtures`:
    - `tui/src/core/test_fixtures` is exported as part of `r3bl_tui`'s public API rather
      than being hidden behind `#[cfg(test)]`.
    - This lets compiled doctests and downstream apps reuse our `PTY` and subprocess test
      harnesses directly, and lets `InputDevice::Mock` use static dispatch.

<!-- Ref Def Links -->

[2024 academic study]: https://arxiv.org/html/2403.03819v1
[`docs/boxes.md`]: boxes.md
[`ETXTBSY`]: https://manpages.debian.org/execve.2
[GitHub Open Source Survey]: https://opensourcesurvey.org/2017/
[library adoption in public software repositories]:
    https://journalofbigdata.springeropen.com/articles/10.1186/s40537-019-0201-8
[R3BL]: https://r3bl.com
[`r3bl-code-style-guide-skills`]: https://github.com/r3bl-org/r3bl-code-style-guide-skills
[Reliability Lessons From SQLite]: https://youtu.be/V_qzqY1bb7I
[RFC 1824]: https://rust-lang.github.io/rfcs/1824-crates.io-default-ranking.html
[Stack Overflow 2024 Developer Survey]: https://survey.stackoverflow.co/2024/
[write-documentation skill]:
    https://github.com/r3bl-org/r3bl-code-style-guide-skills/blob/main/skills/write-documentation/SKILL.md
