Task: Feature Incredible Docs & Real-Code Testing in ROC v0.8.0

# Overview

Elevate two defining, battle-tested pillars of `r3bl-open-core` (ROC) that are currently
buried or undersold across our landing pages, release notes, and v0.8.0 launch messaging:

1. **First-Class Documentation**: Research-backed, executable, and machine-enforced
   documentation treated as a primary engineering deliverable rather than an afterthought.
2. **Real-Code Testing (Not Mocks)**: Testing real production code against real OS
   primitives, real processes, and real kernels across Linux, macOS, and Windows instead
   of brittle mock traits.

ROC developed this engineering ethos independently from day one. SQLite is another
project that shares this exact ethos, as Richard Hipp articulates in his Software Should
Work talk, [Reliability Lessons From SQLite](https://youtu.be/V_qzqY1bb7I): aerospace-grade
reliability comes not from cleverness, but from designing software for real-artifact
testability at its boundaries (shipping test hooks in production builds like
`sqlite3_test_control()`, exercising real code paths under fault conditions, enforcing
branch rigor without dead defensive bloat, and pairing thorough design docs with
executable invariants). Watching that talk was the nudge to spotlight what ROC already
does across the workspace rather than leaving it buried.

Here is what ROC already practices across the workspace that our public entry points do
not yet feature prominently:

- **Documentation (currently buried at line 611 of `README.md`, absent from `tui/src/lib.rs`
  and `v0.8.0.md` highlights)**:
    - Grounded in empirical evidence (Rust RFC 1824 #1 evaluation criterion, 91%
      practitioner adoption reliance, 93% poor-docs industry problem, Stack Overflow
      learning survey, and inclusivity research).
    - Executable and verified: rustdoc examples compile and run as real doctests against
      the live crate; `--document-private-items` documents and validates internal
      architecture too; `lychee` validates external URLs; critical terminal specs
      (`vt100.net`, `xterm-ctlseqs`, `ditig.com`) are mirrored in `docs/specs/` on GitHub
      Pages to defeat link rot.
    - Custom-tooled and machine-enforced: our lossless two-level Concrete Syntax Tree
      (CST) formatter (`cargo-rustdoc-fmt` in `r3bl-build-infra`, zero regex dependencies)
      formats GFM tables, normalizes code fences, aggregates sorted reference-style
      intra-doc links, and auto-links 49+ canonical technical terms, paired with codified
      style rules (Rust `std` baseline, inverted pyramid, font-safe Unicode box diagrams
      in `docs/boxes.md`, and Pedagogical Links for Inclusivity).
    - Architecture as prose: module docs capture the *why*, memory layouts, kernel
      invariants, and rejected alternatives (for example `exec_file.rs`,
      `coordinates/canvas/mod.rs`, and `resilient_reactor_thread`), serving both human
      engineers and AI coding agents.
- **Real-Code Testing (currently 5 brief bullets without the "real code, not mocks"
  thesis or v0.8.0 breakthroughs)**:
    - Real OS execution across all 4 pillars: real kernel PTYs (`generate_pty_test!` on
      Unix PTY and Windows ConPTY), real subprocess isolation
      (`generate_isolated_process_test!` and hermetic `PATH`/`RUSTUP_HOME`/`CARGO_HOME`
      via `HermeticExecContext` that never mutates the host), real TCP loopback HTTP
      (`mockito` over live sockets with zero live-internet flake and zero mocked HTTP
      client traits), and physical fleet verification across Linux, macOS, and Windows
      (4,000+ tests).
    - Self-verifying adversarial canaries: the 3-canary Linux `ETXTBSY` stress suite
      (`tui/src/core/script/exec_file.rs`) empirically reproduces forward `fork()` fd
      inheritance `ETXTBSY`, reverse `MAP_DENYWRITE` live-ELF `ETXTBSY`, and direct-`cp`
      same-path overwrite races on the host kernel before proving our helpers survive
      them, guaranteeing stress tests never pass vacuously.
    - Three-tier ground-truth protocol conformance (`validation_tests/` hardcoded terminal
      bytes from `showkey -a` and `sed -n l`, followed by `unit_tests/` constants and
      generators, then PTY integration), preventing circular tautology between generators
      and parsers, alongside golden-file conformance (`VT-100`, Markdown, `env-source`,
      `cargo-rustdoc-fmt`) and `OfsBuf` visual UI snapshot assertions.
    - Zero Test Bloat plus surgical `cargo-llvm-cov` AST filtering (`fish run.fish cov`):
      tests exclusively target *our* custom logic branches, state transitions, and
      boundary conditions (never `std` or `#[derive(...)]` boilerplate, rejecting
      Goodhart's Law line-coverage quotas, a discipline SQLite independently shares
      against dead defensive code).
    - Ship-ready testability at the crate boundary (`tui/src/core/test_fixtures/mod.rs`
      compiled unconditionally): the same boundary-testability pattern SQLite uses with
      `sqlite3_test_control()`, exposing `PtyTestContext`, `generate_pty_test!`,
      `generate_isolated_process_test!`, and static-dispatch `InputDevice`/`OutputDevice`
      so doctests and downstream consumers test real code against the real library
      artifact.

# Direction & Guardrails

- **Framing guardrail (shared ethos, not derivative)**: Never describe ROC's testing or
  documentation philosophy as "inspired by SQLite" or "SQLite-inspired". ROC built this
  ethos independently from day one. Cite Richard Hipp's talk
  ([Reliability Lessons From SQLite](https://youtu.be/V_qzqY1bb7I)) as **independent
  convergence**: another battle-tested systems project that shares the same engineering
  ethos and validates why this discipline matters.
- **Single consolidated manifesto**: Rename `docs/why-good-docs-matter.md` via `git mv` to
  `docs/why-good-docs-and-tests-matter.md` (no redundant redirect stub). Link Richard
  Hipp's talk (`https://youtu.be/V_qzqY1bb7I`) prominently as a kindred reference sharing
  the same ethos so every surface (`README.md`, `tui/src/lib.rs`, `v0.8.0.md`, and launch
  announcements) points to one canonical manifesto.
- **Single-source propagation for `tui/README.md`**: Edit `tui/src/lib.rs` first, format
  rustdocs with `cargo rustdoc-fmt`, and regenerate `tui/README.md` via
  `cd tui && cargo readme > README.md` (never hand-edit `tui/README.md` out of sync).
- **Zero broken links**: Search the entire repository for `why-good-docs-matter` before
  and after `git mv` so every internal reference is updated cleanly.
- **Documentation style compliance**: Follow `.agents/skills/write-documentation/SKILL.md`
  (no connecting dashes, en dashes, or em dashes; reference-style links grouped at block
  bottoms; semantic emoji only). Fix the pre-existing `environment.H` typo in
  `tui/src/lib.rs` while updating `# Framework highlights`.
- **Ownership boundary**: This task owns the consolidated philosophy manifesto, landing
  pages (`tui/src/lib.rs`, `tui/README.md`, `README.md`), v0.8.0 release notes
  (`docs/release-notes/r3bl_tui/v0.8.0.md`), and `CHANGELOG.md` highlights. Crate
  versioning, publishing DAG, tags, GitHub Releases, and posting launch announcements stay
  in `task/task_make_0_8_0_release.md`.

# Candidate Files

- `docs/why-good-docs-matter.md` (renamed via `git mv` to
  `docs/why-good-docs-and-tests-matter.md`)
- `docs/README.md`
- `tui/src/lib.rs`
- `tui/README.md` (regenerated from `tui/src/lib.rs` via `cargo readme`)
- `README.md`
- `docs/release-notes/r3bl_tui/v0.8.0.md`
- `CHANGELOG.md`
- `task/task_make_0_8_0_release.md` (wired as prerequisite + Pillar #6 + Phase 9 talking
  points)
- `task/task_prepare_v0_8_0_meta_task.md` (tracked alongside pre-v0.8.0 tasks)

# Implementation Plan

## Phase 1: Consolidated Philosophy Manifesto

- [ ] Search the full repository (`rg "why-good-docs-matter"`) to inventory every existing
      reference before renaming.
- [ ] Rename `docs/why-good-docs-matter.md` to `docs/why-good-docs-and-tests-matter.md`
      via `git mv`.
- [ ] Restructure and expand `docs/why-good-docs-and-tests-matter.md` into a unified
      manifesto (~220-250 lines):
    - Opening thesis framing incredible documentation and real-code testing as two halves
      of ROC's core engineering ethos, citing Richard Hipp's
      [Reliability Lessons From SQLite](https://youtu.be/V_qzqY1bb7I) as another systems
      project that independently shares this exact ethos.
    - **Part 1: Why Good Docs Matter**: Preserve all existing research evidence (RFC 1824,
      2024 adoption study, GitHub survey, Stack Overflow survey, library trust, and
      inclusivity) and add v0.8.0 documentation engineering practices (`cargo-rustdoc-fmt`
      lossless CST, `--document-private-items`, mirrored `docs/specs/` on GitHub Pages,
      `lychee` link verification, and architecture-as-prose module docs).
    - **Part 2: Why Real-Code Tests Matter (Not Mocks)**: Articulate ROC's real-code
      testing architecture (real kernel PTYs, `HermeticExecContext`, `mockito` loopback
      HTTP, 3-canary Linux `ETXTBSY` proofs, 3-tier ground-truth protocol conformance,
      `OfsBuf` visual snapshot testing, Zero Test Bloat plus surgical `cargo-llvm-cov` AST
      filtering, unconditional `test_fixtures` boundary testability akin to SQLite's
      `sqlite3_test_control()`, and 4,000+ cross-platform Linux/macOS/Windows fleet
      tests).
    - **Summary Table**: Map ROC's documentation and real-code testing principles (and
      shared reliability traits with SQLite) directly to concrete mechanisms and commands.
- [ ] Link `docs/why-good-docs-and-tests-matter.md` in `docs/README.md`.
- [ ] Audit diffs via `git diff` across `docs/`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase.
    - [ ] `docs/why-good-docs-and-tests-matter.md`
    - [ ] `docs/README.md`

## Phase 2: Crate & Repo Landing Pages

- [ ] Update `tui/src/lib.rs` under `# Framework highlights`:
    - Upgrade `## Automated Headless Testing & Benchmarking` to lead with testing real
      production code (not mocks), linking to `docs/why-good-docs-and-tests-matter.md` and
      [Reliability Lessons From SQLite](https://youtu.be/V_qzqY1bb7I), covering real PTYs,
      hermetic subprocess isolation, adversarial kernel canaries, 3-tier ground-truth
      conformance, Zero Test Bloat plus `cargo-llvm-cov`, unconditional `test_fixtures`,
      and cross-platform fleet testing.
    - Fix the pre-existing `environment.H` typo in the `Visual UI Snapshot Testing` bullet.
    - Add a peer highlight section for **First-Class Documentation** linking to
      `docs/why-good-docs-and-tests-matter.md` and spotlighting RFC 1824 evidence,
      executable doctests, `cargo-rustdoc-fmt` lossless CST tooling,
      `--document-private-items`, Pedagogical Links for Inclusivity, and mirrored terminal
      specs.
- [ ] Run `cargo rustdoc-fmt tui/src/lib.rs` and regenerate `tui/README.md` via
      `cd tui && cargo readme > README.md && cd ..`.
- [ ] Update root `README.md`:
    - Upgrade `### Automated Headless Testing & Benchmarking` and add a peer highlight
      section for **First-Class Documentation** right beside it (linking to
      `docs/why-good-docs-and-tests-matter.md` and `https://youtu.be/V_qzqY1bb7I`).
    - Update `## Documentation and Planning` and bottom reference link definitions
      (`[research shows]`, `[why-good-docs-and-tests-matter.md]`) to point to
      `docs/why-good-docs-and-tests-matter.md` without duplicating hero prose.
    - Run `mktoc README.md` if root `README.md` uses a TOC block, and format cleanly.
- [ ] Run `./check.fish --quick` and audit `git diff tui/src/lib.rs tui/README.md README.md`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase.
    - [ ] `tui/src/lib.rs`
    - [ ] `tui/README.md`
    - [ ] `README.md`

## Phase 3: Release Notes & Changelog Sync

- [ ] Update `docs/release-notes/r3bl_tui/v0.8.0.md`:
    - Upgrade `### Automated Headless Testing & Benchmarking` and add the peer
      **First-Class Documentation** highlight section matching `tui/src/lib.rs` and
      `README.md`, linking to `docs/why-good-docs-and-tests-matter.md` and
      [Reliability Lessons From SQLite](https://youtu.be/V_qzqY1bb7I).
    - Add `docs/why-good-docs-and-tests-matter.md` to `### Learning Resources & Deep Dives`.
- [ ] Update `CHANGELOG.md` under `r3bl_tui` `### v0.8.0`:
    - Reflect v0.8.0 testing and documentation infrastructure highlights (consolidated
      `docs/why-good-docs-and-tests-matter.md`, surgical `cargo-llvm-cov` AST-filtered
      coverage, `HermeticExecContext`, `exec_file.rs` 3-canary Linux `ETXTBSY` suite, and
      deterministic `mockito` loopback HTTP tests).
- [ ] Confirm `task/task_make_0_8_0_release.md` Phase 4 and Phase 9 messaging remain
      aligned with the finalized release notes.
- [ ] Audit `git diff docs/release-notes/r3bl_tui/v0.8.0.md CHANGELOG.md`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase.
    - [ ] `docs/release-notes/r3bl_tui/v0.8.0.md`
    - [ ] `CHANGELOG.md`

## Phase 4: Verification & Link Audit

- [ ] Confirm zero remaining stale references to `why-good-docs-matter.md` across the
      repository (`rg "why-good-docs-matter"`).
- [ ] Format all modified Markdown files with `prettier --write`.
- [ ] Run final documentation and link checks when requested (`./check.fish --quick-doc`
      and `lychee` check verifying `https://youtu.be/V_qzqY1bb7I` and internal links).
- [ ] Audit `git diff` line-by-line across all modified files to verify zero collateral
      edits.
- [ ] **Mandatory manual review:** Verify final audit and cross-file consistency before
      archiving this task to `task/done/`.
    - [ ] `docs/why-good-docs-and-tests-matter.md`
    - [ ] `docs/README.md`
    - [ ] `tui/src/lib.rs`
    - [ ] `tui/README.md`
    - [ ] `README.md`
    - [ ] `docs/release-notes/r3bl_tui/v0.8.0.md`
    - [ ] `CHANGELOG.md`
