Task: Community Launch Posts for v0.8.0 Release Wave

# Overview

Announce the v0.8.0 release wave (`r3bl_analytics_schema 0.0.4`, `r3bl_tui 0.8.0`,
`r3bl-cmdr 0.0.27`, `r3bl-build-infra 0.0.6`, and `r3bl-rust-analyzer-mcp-server 1.2.0`)
across developer communities once all crates are live on crates.io and GitHub Releases.

Follow `docs/release-guide.md` for channel tone and formatting. Keep posts curated and
high-signal (do not paste the full 50KB release notes verbatim), linking readers to the
GitHub Release pages, `docs/why-good-docs-and-tests-matter.md`, crates.io, docs.rs, and
`developerlife.com` deep-dive articles.

## Core Talking Points

- **Modernizing the terminal in pure Rust:** Async, reactive TUI framework spanning all 4
  interaction pillars (`readline_async`, inline `choose`, full-screen TUI, and VT100 PTY
  multiplexing) with 16 interactive demos (`cargo run -p r3bl_tui --example <name>`).
- **Systems performance & type safety:** `Flat2DArray` contiguous SIMD layout (2.3x
  rendering speedup, ±98% frame-time jitter elimination, L1 D-Cache alignment), zero-cost
  Canvas vs. Viewport coordinate type safety, 0ms zero-latency ESC handling, dynamic OSC
  color querying, Kitty Keyboard Protocol (`CSI u`), and typed `thiserror` library errors.
- **First-class documentation & real-code testing (not mocks):** Consolidated in
  `docs/why-good-docs-and-tests-matter.md` (real kernel PTYs, `HermeticExecContext`,
  3-canary Linux `ETXTBSY` proofs, 4,100+ tests across Linux/macOS/Windows,
  `cargo-rustdoc-fmt` lossless CST formatter, `--document-private-items`) — an engineering
  ethos independently shared with projects like SQLite.
- **Companion crates in the wave:**
    - `r3bl-cmdr 0.0.27`: new `env-source` (100x faster Fish `bass` replacement on Unix +
      `.bat` loader for PowerShell on Windows), updated `edi` and `giti`.
    - `r3bl-build-infra 0.0.6`: ground-up lossless CST rewrite of `cargo-rustdoc-fmt`
      (zero regex deps, `--lines`, `--fences-only`, 54-term auto-linker, ~50x faster
      tests).
    - `r3bl-rust-analyzer-mcp-server 1.2.0`: pure std-thread MCP server with uniform
      long-only CLI flags, typed error handling, `r3bl_tui 0.8.0` + `r3bl-cmdr 0.0.27`
      updates, and docs.rs coverage (pluggable Rust LSP support via PR #497 follows in
      `1.3.0`).
    - `r3bl_analytics_schema 0.0.4`: leaf schema crate updated with docs.rs metadata,
      stable-Rust compatibility, and refreshed docs/README.

# Implementation plan

## Phase 1: Prepare Media & Drafts

- [ ] Verify all five GitHub Releases and crates.io pages are live
      (`v0.0.4-analytics_schema`, `v0.8.0-tui`, `v0.0.27-cmdr`, `v0.0.6-build-infra`,
      `v1.2.0-rust-analyzer-mcp-server`).
- [ ] Capture or select demo GIFs / screenshots (e.g., `edi`, `pty_mux_example`,
      `choose_interactive`, `readline_async`) for embedding in Reddit and LinkedIn posts.
- [ ] Verify external links in release notes and `docs/why-good-docs-and-tests-matter.md`
      resolve cleanly before sharing, and confirm the headline test count (4,100+ passing
      tests: 3,740+ unit/integration + 360+ doctests) matches the empirical runtime total
      from `cargo test --all-targets -q` + `cargo test --doc -q`.

## Phase 2: Publish Across Developer Communities

- [ ] **Reddit (`r/rust`)** (Primary announcement):
    - **Subreddit rules:**
        - **Rule 2 (Descriptive title):** No generic `[Release]` prefix. Use:
          `Announcing r3bl_tui 0.8.0: Async, reactive terminal UI framework with flexbox layouts, PTY orchestration, and modern web ergonomics`
        - **Rule 6 (Self-promotion limit):** At most 1 self-promotion post per week.
        - **Flair:** Tag with `Project` flair.
    - **Format:** Curated high-signal text post (< 40,000 chars) with hook, 4 pillars, key
      v0.8.0 highlights, embedded demo GIF/screenshot, and links to GitHub repo,
      crates.io, docs.rs, `docs/why-good-docs-and-tests-matter.md`, and the GitHub release
      notes & migration guide.
- [ ] **Official Rust Users Forum (`users.rust-lang.org`)**:
    - Post to the **Announcements** category with the curated summary, benchmark
      highlights, `docs/why-good-docs-and-tests-matter.md`, and GitHub release notes link.
- [ ] **Hacker News (`Show HN`)**:
    - Title:
      `Show HN: R3BL TUI v0.8.0 - Async Rust TUI with Flat2DArray SIMD layout and zero-cost typestate safety`
    - URL: `https://github.com/r3bl-org/r3bl-open-core/releases/tag/v0.8.0-tui` (or the
      `developerlife.com` deep-dive article).
    - First comment: Highlight ROC's real-code testing ethos (real PTYs, kernel canaries,
      4,100+ cross-platform tests, zero mock bloat) and machine-enforced docs
      (`docs/why-good-docs-and-tests-matter.md`), independently shared with projects like
      SQLite.
- [ ] **Reddit (`r/madeinrust`)** (Showcase sub):
    - Showcase post with demo GIFs/screenshots and instructions to run the 16 interactive
      examples (`cargo run -p r3bl_tui --example <name>`).
- [ ] **Reddit (`r/commandline`)** (Optional CLI showcase):
    - Showcase CLI/TUI tools (`env-source`, `edi`, `giti`, `pty_mux_example`,
      `rust-analyzer-mcp-server`).
- [ ] **LinkedIn & Social Media**:
    - Post highlights of the full v0.8.0 wave (`r3bl_tui`, `r3bl-cmdr`,
      `r3bl-build-infra`, `r3bl-rust-analyzer-mcp-server`), empirical benchmarks,
      `docs/why-good-docs-and-tests-matter.md`, `developerlife.com` articles, and YouTube
      walkthroughs.
- [ ] **Mandatory manual review:** Confirm all published posts, links, and embedded media
      render cleanly, then check off this task in `task/task_prepare_v0_8_0_meta_task.md`.
    - [ ] `task/task_v0_8_0_community_launch_posts.md`
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
