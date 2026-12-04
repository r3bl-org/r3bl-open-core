# Task: Const Expressions & Witness Tokens Tutorial

<!-- BEGIN mktoc -->

- [Task: Const Expressions & Witness Tokens Tutorial](#task-const-expressions--witness-tokens-tutorial)
- [Overview](#overview)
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

<!-- END mktoc -->

## Overview

This task file contains the blueprint and authoring instructions for generating a
[developerlife.com](https://developerlife.com) tutorial on combining **declarative macros
(`macro_rules!`)**, **inline `const { ... }` expressions**, and the **Witness Token
Pattern** to safely capture and validate a binary's `Cargo.toml` metadata across a
library/binary crate boundary.

**Foundational Companion (Part 1):**
[`task/content_two_static_meanings_article.md`](content_two_static_meanings_article.md)
establishes the `'static` lifetime annotation vs. trait bound mental model that underpins
the compile-time to thread-boundary handoff shown here.

**Real-World Origin:** Anchor the tutorial in our firsthand experience building and
evolving [`r3bl-open-core`](https://github.com/r3bl-org/r3bl-open-core). When building a
shared self-upgrade engine in `r3bl-cmdr` (`cmdr/src/self_upgrade/`) consumed by multiple
binaries across the workspace (`edi`, `giti`, `env-source`, `cargo-rustdoc-fmt`,
`rust-analyzer-mcp-server`), calling `env!("CARGO_PKG_NAME")` inside the library captured
`"r3bl-cmdr"` instead of the downstream binary's package identity, while parsing SemVer
strings at startup incurred runtime fallibility. Combining call-site `macro_rules!`
expansion (`upgrade_journey!`) with an inline `const { ... }` block calling
`CrateVersion::from_cargo_parts` shifted all version validation into `cargo build` with
zero runtime overhead.

**Target Audience:** Intermediate-to-advanced Rust developers building reusable libraries
embedded in downstream CLI tools, servers, telemetry harnesses, or diagnostic frameworks
that need compile-time verified metadata capture.

### Narrative Arc

Follow a strict five-stage progression where each technique is earned from a real
multi-crate boundary constraint rather than introduced as clever macro trivia:

```text
┌──────────────────────┐    ┌──────────────────────┐    ┌──────────────────────┐
│ 1. Real-World Origin │───►│  2. Problem Domain   │───►│   3. Mental Model    │
│ (ROC self-upgrade &  │    │ (Library env! trap,  │    │ (4-way const, witness│
│  5-crate ecosystem)  │    │  runtime SemVer risk)│    │  token, 'static link)│
└──────────────────────┘    └──────────────────────┘    └──────────┬───────────┘
                                                                   │
                            ┌──────────────────────┐    ┌──────────▼───────────┐
                            │ 5. Decision Reference│◄───│ 4. Solution Patterns │
                            │ (const/static matrix │    │ (upgrade_journey!,   │
                            │  & design principles)│    │  from_cargo_parts)   │
                            └──────────────────────┘    └──────────────────────┘
```

### Tone & Style Rules

- **Constructive, grounded engineering voice:** Write from lived experience evolving
  `r3bl-open-core` ("When we built the shared self-upgrade engine in `r3bl-cmdr`...").
  Explain _why_ naive solutions fail before presenting the final pattern.
- **Domain-agnostic framing:** Make clear that this architecture applies to any reusable
  Rust library embedded into downstream binaries (self-updaters, telemetry clients,
  logging/diagnostic banners, license/version checkers), not solely terminal tools.
- **Formatting guardrails:**
    - Use ASCII / Unicode box-drawing diagrams with font-safe glyphs from `docs/boxes.md`
      (never Mermaid diagrams).
    - Use ASCII hyphens (`-`) only for list bullets, table borders, code, and compound
      words (`multi-crate`, `compile-time`, `call-site`, `zero-cost`, `pre-release`,
      `self-upgrade`, `const-compatible`). Never use em-dashes, en-dashes, or hyphens to
      connect clauses or sentences.
    - Never use `$` or LaTeX math delimiters.

### Workspace Crate Showcase

Ground every pattern in production code from `r3bl-open-core` and link directly to GitHub
source files, `crates.io`, and `docs.rs` so readers can inspect real implementations and
discover all five workspace crates:

- **`r3bl_tui`** (Library):
    - **Role:** Async TUI/CLI engine, Resilient Reactor Thread (`RRT`) architecture,
      process & `PTY` orchestration, HTTP/git scripting, and zero-copy gap buffer.
    - **Links:** [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/tui) ·
      [crates.io](https://crates.io/crates/r3bl_tui) · [docs.rs](https://docs.rs/r3bl_tui)
- **`r3bl-rust-analyzer-mcp-server`** (Library + Binary: `rust-analyzer-mcp-server`):
    - **Role:** Long-running JSON-RPC `MCP` server wrapping `rust-analyzer` LSP for AI
      coding agents.
    - **Links:**
      [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/rust-analyzer-mcp-server)
      · [crates.io](https://crates.io/crates/r3bl-rust-analyzer-mcp-server) ·
      [docs.rs](https://docs.rs/r3bl-rust-analyzer-mcp-server)
- **`r3bl-build-infra`** (Library + Binary: `cargo-rustdoc-fmt`):
    - **Role:** Rust workspace developer tooling and lossless CST-based rustdoc formatter
      subcommand.
    - **Links:**
      [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/build-infra) ·
      [crates.io](https://crates.io/crates/r3bl-build-infra) ·
      [docs.rs](https://docs.rs/r3bl-build-infra)
- **`r3bl-cmdr`** (Library + Binaries: `giti`, `edi`, `env-source`):
    - **Role:** Async developer tools for interactive Git workflows, Markdown editing,
      shell env loading, and self-upgrade.
    - **Links:** [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/cmdr) ·
      [crates.io](https://crates.io/crates/r3bl-cmdr) ·
      [docs.rs](https://docs.rs/r3bl-cmdr)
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

- **Hook (Anchored in `r3bl-open-core`):** Tell the story of sharing the `self_upgrade`
  engine across multiple binaries in `r3bl-open-core`:
    1. `r3bl-cmdr` hosts a reusable self-upgrade library consumed by downstream binaries
       (`edi`, `giti`, `env-source`, `cargo-rustdoc-fmt`, `rust-analyzer-mcp-server`).
    2. Each binary must report its own `Cargo.toml` package name and SemVer version at
       startup and hand that identity to a dedicated background OS thread.
- **Introduce the `r3bl-open-core` Crate Map & Codebase Anchors:** Link to the five-crate
  workspace and the canonical source anchors:
    - `tui/src/core/resilient_reactor_thread/rrt.rs#L368-L399`
      (`#const-expression-vs-const-declaration-vs-static-declaration`)
    - `cmdr/src/self_upgrade/upgrade_journey/upgrade_journey_macro.rs#L83-L116`
    - `cmdr/src/self_upgrade/jsonc_manifest/crate_version.rs#L86-L100`
    - `tui/src/core/script/hermetic_exec_context/context.rs` (`HermeticExecContext` with
      private `struct Witness;`)
    - `tui/src/core/script/hermetic_exec_context/config.rs` (`ExecEnv` with
      `pub struct ExecEnvWitness { _private_inner: () }`)
    - `tui/src/core/pty/pty_session/session.rs` (`AsyncPtySession` requiring `pub` fields
      for `tokio::select!` split-borrowing)
    - `tui/src/core/ansi/terminal_raw_mode/raw_mode_core.rs` (`RawModeGuard` sealing a
      zero-field RAII guard against forged `Drop` teardown)
    - `tui/src/readline_async/modal_terminal_guard.rs` (`ModalGuardToken` capability
      witness proving lock/pause invariants)
    - `tui/src/core/script/temp_dir.rs` (`TempDir` counter-example where a destructive
      `Drop` requires a private field)

### Section 2: Problem Domain

Walk through the three architectural pitfalls of capturing `Cargo.toml` metadata across a
library/binary boundary:

1. **The Library Boundary Trap (`env!` captures the wrong crate):**
    - Calling `env!("CARGO_PKG_NAME")` inside `UpgradeConfig::new()` in `r3bl-cmdr`
      expands while compiling the _library_, permanently baking `"r3bl-cmdr"` into every
      dependent binary (`r3bl-rust-analyzer-mcp-server`, `r3bl-build-infra`).
2. **Missing at Runtime (`std::env::var` cannot help):**
    - `CARGO_PKG_*` variables exist strictly during `cargo build`. Deployed binaries
      running on user machines cannot read them at runtime.
3. **Runtime Fallibility & Startup Panics:**
    - Parsing SemVer strings at application startup introduces runtime parsing overhead,
      `Result` unwrapping, and the risk of crashing on a user's machine if a disallowed
      pre-release suffix or malformed version string slips into `Cargo.toml`.

### Section 3: Mental Model

Unify three Rust language mechanisms and show how `const expr` and `'static` intersect:

1. **The 4-Way `const` vs. `static` Distinction** (from
   `tui/src/core/resilient_reactor_thread/rrt.rs#L368-L399`):
    - **`const` expression**: Value computed by the compiler at compile time (`1 + 2`,
      `const { ... }`).
    - **`const fn`**: Function callable within a const evaluation context.
    - **`const` declaration**: Inlined at every use site (like macro expansion; no single
      fixed address; mutating a `const` mutex loses mutations).
    - **`static` declaration**: Single instance with a fixed memory address in
      `.data`/`.bss`.
    - Why **inline `const { ... }` blocks (Rust 1.79+)** fit expression position inside a
      macro without introducing named items or global addresses.
2. **The Witness Token Pattern (Three Roles & the 3-Tier Encapsulation Boundary):**
    - **Validated value witness (`CrateVersion`):** A type whose very existence proves all
      invariants have been verified at compile time, making illegal states unrepresentable
      at runtime.
    - **Capability / lifecycle proof witness (`ModalGuardToken`,
      `UpgradeJourney<State>`):** A zero-sized or typestate token proving a lock hierarchy
      or state precondition has already been satisfied before calling a gated API
      (`exclusive_output_device`).
    - **Zero-sized construction-sealing witness (`_witness`):** A zero-sized marker field
      that lets a `pub struct` expose `pub` fields (preserving `tokio::select!`
      split-borrowing across multiple `&mut` fields, declarative macro field access, and
      zero-getter ergonomics) or a `pub enum` expose pattern-matchable variants while
      still forcing all construction through a validating constructor (`try_new`). Walk
      through all four Rust shapes and the encapsulation boundary:
        - **`pub struct` (`HermeticExecContext`, `AsyncPtySession`, `UpgradeJourney`
          typestates):** Uses `_witness: Witness` backed by a private `struct Witness;`
          (or `pub(in crate::<parent>) _witness: Witness` +
          `pub(in crate::<parent>) struct Witness;` in a shared sibling file — e.g.,
          `typestates/state_machine.rs` sealing all 9 `UpgradeJourney` typestate
          payloads — when sibling submodules construct it, keeping `mod.rs` a pure
          coordinator and spelling out the exact allowed boundary instead of
          `pub(super)`). Because private struct fields
          are invisible outside the module, no extra `pub` type leaks into the API, and
          unlike `#[non_exhaustive]` it seals construction intra-crate as well as
          cross-crate.
        - **Zero-field RAII unit guard (`RawModeGuard`, `GlobalLogFileGuard`):** Explain
          why `pub struct RawModeGuard;` is a subtle Rust trap: a `pub` unit struct also
          exports a public value constructor, letting any caller write
          `drop(RawModeGuard)` and trigger `Drop` teardown without ever calling
          `try_new()`. Adding `_witness: Witness` closes that hole completely.
        - **`pub enum` (`ExecEnv`, `RemoteVersionCheckGate`):** Every field of a
          `pub enum` variant is unconditionally `pub`, so a private witness type fails
          with `E0446` (private type in public interface). Instead, use a `pub` opaque
          witness struct with a private inner field
          (`pub struct ExecEnvWitness { _private_inner: () }`) and a
          `pub(in crate::<parent>) const fn new()` (or private `const fn new()`)
          constructor. Callers can name the type (satisfying `E0446`) and retain
          exhaustive variant matching without a `_ =>` wildcard, yet cannot construct a
          value outside the owning module.
        - **The 3-tier boundary (when NOT to use `pub` fields + `_witness`):** Contrast
          Tier 1 (pure data bags like `CrateVersion` or `HermeticExecContextConfig` where
          every field combination is valid and needs no witness), Tier 2
          (construction-time invariants + safe post-construction field access using
          `_witness`, taking care to implement `Default` manually via `Self::new(...)`
          only when real callers need it — like `EditorEngine` — and never deriving
          `Default` or implementing a panicking `Default` on fallible singletons), and
          Tier 3 (ongoing mutation invariants like `TempDir`, where `Drop` runs
          `remove_dir_all` on `inner` so `inner` must stay private behind `Deref` to
          prevent `temp_dir.inner = other_path` overwrites).
3. **Where `const expr` and `'static` Intersect (Bridge from Part 1):**

```text
┌────────────────────────────────────────────────────────────────────────┐
│                        COMPILE-TIME CONTEXT                            │
├────────────────────────────────────────────────────────────────────────┤
│ 1. env!("CARGO_PKG_*")                                                 │
│    └─► Produces compile-time string literals with type: &'static str   │
│                                                                        │
│ 2. const { CrateVersion::from_cargo_parts(...) }                       │
│    └─► Evaluates const fn at compile time; assert!() fails cargo build │
│        if pre-release or out of range                                  │
└───────────────────────────────────┬────────────────────────────────────┘
                                    │
                                    ▼ Emits at zero runtime cost
┌────────────────────────────────────────────────────────────────────────┐
│                          RUNTIME CONTEXT                               │
├────────────────────────────────────────────────────────────────────────┤
│ 3. CrateVersion (Witness Token)                                        │
│    └─► An owned struct (holding u16 fields, zero borrows)              │
│    └─► Satisfies T: 'static trait bound ("won't dangle")               │
│                                                                        │
│ 4. std::thread::spawn(move || ...)                                     │
│    └─► Requires F: Send + 'static. Because CrateVersion is owned, it   │
│        safely crosses the thread boundary into the upgrade journey     │
│        background thread with guaranteed thread safety!                │
└────────────────────────────────────────────────────────────────────────┘
```

### Section 4: Solution Patterns

Walk through four concrete implementation steps with verified production code from
`r3bl-cmdr` and `r3bl_tui`:

1. **Subsection 4.1: Call-Site Macro Expansion (`upgrade_journey!`)**
    - Explain how `macro_rules!` expands inside the consuming binary's crate context so
      `::core::env!("CARGO_PKG_*")` binds to the binary's `Cargo.toml` with zero caller
      boilerplate (`upgrade_journey!(channel, args)`).
    - Walk through
      `cmdr/src/self_upgrade/upgrade_journey/upgrade_journey_macro.rs#L83-L116`:
        ```rust
        #[macro_export]
        macro_rules! upgrade_journey {
            ($user_feedback_channel:expr, $upgrade_cli_args:expr) => {{
                let crate_name = ::core::env!("CARGO_PKG_NAME");

                // XMARK: Use const expression for compile time (witness) validation.
                let current_version = const {
                    $crate::CrateVersion::from_cargo_parts(
                        ::core::env!("CARGO_PKG_VERSION_MAJOR"),
                        ::core::env!("CARGO_PKG_VERSION_MINOR"),
                        ::core::env!("CARGO_PKG_VERSION_PATCH"),
                        ::core::env!("CARGO_PKG_VERSION_PRE"),
                    )
                };
                ...
            }};
        }
        ```
2. **Subsection 4.2: Compile-Time Validation with `const fn` & `assert!`**
    - Walk through `cmdr/src/self_upgrade/jsonc_manifest/crate_version.rs#L86-L100`:
        ```rust
        pub const fn from_cargo_parts(major: &str, minor: &str, patch: &str, pre: &str) -> Self {
            assert!(
                pre.is_empty(),
                "CARGO_PKG_VERSION_PRE must be empty (pre-release versions are disallowed)"
            );
            // Const-compatible parsing using u16::from_str_radix.
            ...
        }
        ```
    - Explain const-compatible parsing: why `str::parse()` and `Result::unwrap()` are
      unavailable in `const fn`, and how `u16::from_str_radix` solves it cleanly.
3. **Subsection 4.3: Turning Runtime Panics into `cargo build` Errors**
    - Contrast developer experience:
        - _Runtime failure:_ Binary boots in production and panics on a user's machine.
        - _Compile-time failure:_ `cargo build` aborts immediately with
          `"evaluation of constant value failed: CARGO_PKG_VERSION_PRE must be empty"`.
    - Show how the emitted `CrateVersion` witness token crosses `std::thread::spawn`
      cleanly because it is owned (`Send + 'static`).
4. **Subsection 4.4: Sealing Structs, RAII Unit Guards, and Enums with Zero-Sized Witness
   Tokens**
    - Walk through the `r3bl_tui` implementations side by side:
        - **`pub struct` & split-borrowing (`HermeticExecContext` in `context.rs` and
          `AsyncPtySession` in `session_struct.rs`):**
            ```rust
            #[derive(Debug)]
            pub struct HermeticExecContext {
                pub temp_dir: TempDir,
                pub current_working_dir: PathBuf,
                pub bin_dir: PathBuf,
                pub env: ExecEnv,
                _witness: Witness,
            }

            #[derive(Debug)]
            struct Witness;
            ```
            Show why getter methods fail inside `tokio::select!` when polling
            `&mut session.rx_output_event` and awaiting
            `&mut session.orchestrator_task_handle` concurrently, and how `pub` fields +
            `_witness` preserve Rust split-borrowing while replacing prose
            `"Please do not construct this struct directly"` comments with a compile error
            (plus why `Default` on custom-initialized structs like `EditorEngine` must
            delegate manually to `Self::new(...)` rather than `#[derive(Default)]` — and
            why structs with zero `Default` callers like `DialogEngine` or fallible
            singletons like `DirectToAnsiInputDevice` omit `Default` altogether).
        - **Zero-field RAII unit guard (`RawModeGuard` in `raw_mode_core.rs`):**
            ```rust
            // Trap: `pub struct RawModeGuard;` lets callers run `drop(RawModeGuard)`!
            #[derive(Debug)]
            pub struct RawModeGuard {
                _witness: Witness,
            }
            ```
        - **`pub enum` (`tui/src/core/script/hermetic_exec_context/config.rs`):**
            ```rust
            #[derive(Debug)]
            pub enum ExecEnv {
                Hermetic {
                    home_dir: PathBuf,
                    env_vars: EnvVarTable,
                    _witness: ExecEnvWitness,
                },
                Inherit {
                    env_vars_overrides: EnvVarTable,
                    _witness: ExecEnvWitness,
                },
            }

            #[derive(Debug)]
            pub struct ExecEnvWitness {
                _private_inner: (),
            }

            impl ExecEnvWitness {
                pub(in crate::core::script::hermetic_exec_context) const fn new() -> Self {
                    Self { _private_inner: () }
                }
            }
            ```
    - Explain why `pub struct` can hide `Witness` completely while `pub enum` requires a
      `pub` opaque witness (`E0446`), how `_private_inner: ()` +
      `pub(in crate::<parent>) const fn new()` seals construction both intra-crate and
      cross-crate at zero runtime cost, when `#[non_exhaustive]` on individual variants is
      a lighter cross-crate-only alternative, and why `TempDir` (`Drop` calling
      `remove_dir_all`) must instead keep `inner` private behind `Deref` so
      post-construction `temp_dir.inner = ...` mutation is impossible.

### Section 5: Decision Reference

Provide three bookmarkable reference tables (the 4 `const` / `static` constructs, the
3-tier struct encapsulation matrix, and the 4-shape witness-token table covering
`pub struct`, sibling builders, zero-field RAII guards, and `pub enum`), plus a short
checklist of when to apply each pattern:

- **Shift verification left:** Move static metadata validation from runtime startup into
  `cargo build`.
- **Macros for call-site context:** Use `macro_rules!` whenever `env!`, `file!`, or
  `module_path!` must bind to the consuming crate rather than the defining library.
- **Inline `const { ... }` as zero-cost gates:** Force evaluation at compile time in
  expression position without declaring global items.
- **Zero-sized witness tokens for construction-only invariants:** Use `_witness: Witness`
  on `pub struct`s that need `pub` fields for split-borrowing or ergonomics, on zero-field
  RAII guards (`RawModeGuard`) to prevent forged `Drop` calls, and via an opaque
  `_private_inner: ()` witness on `pub enum`s (`ExecEnv`) to preserve exhaustive `match`.
- **Private fields for ongoing mutation invariants:** Keep fields private (paired with
  `Deref` or domain methods) whenever post-construction `instance.field = ...` mutation
  could corrupt a value invariant (`EndpointUrl`) or destructive `Drop` (`TempDir`).

---

## Implementation Plan

### Phase 1: Blueprint & Narrative Alignment

- [x] Align structure, narrative arc, tone & style rules, and five-crate showcase with
      `task/content_error_design_pattern_article.md`.
- [ ] **Mandatory manual review:** Verify the tutorial blueprint and authoring
      instructions before drafting the article.
    - [ ] `task/content_const_expr_witness_token_article.md`

### Phase 2: Draft & Verify Tutorial

- [ ] Confirm target output file path (or `developerlife.com` repo path) for the tutorial
      markdown draft.
- [ ] Verify all extracted code snippets, type signatures, and GitHub / `crates.io` /
      `docs.rs` URLs against `r3bl-open-core` `main`.
- [ ] Draft Sections 1 through 5 following the `Tutorial Blueprint` and
      `Tone & Style Rules`.
- [ ] Format markdown with `prettier --write` and audit for link accuracy, font-safe ASCII
      diagrams, and prose rules.
- [ ] **Mandatory manual review:** Verify every file created or modified in this phase.
    - [ ] `task/content_const_expr_witness_token_article.md`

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
      `Const Expressions and Witness Tokens: Capturing Cargo.toml at the Library/Binary Boundary`)
      and prepare a concise first comment summarizing the `r3bl-open-core` context and
      GitHub repo links.
- [ ] **Reddit:**
    - **`r/rust` (Primary):** Follow Rule 2 (descriptive title, no `[Blog]` tag) and Rule
      6 (at most 1 self-promotion post per week) with `Article` / `Tutorial` flair; pair
      the link with a high-signal technical summary covering call-site macro expansion,
      inline `const { ... }` blocks, the witness token pattern, and direct
      `r3bl-open-core` source links.
    - **`r/programming` & `r/softwarearchitecture`:** Share the `developerlife.com`
      article focusing on shifting configuration validation from runtime to compile time.
- [ ] **LinkedIn:**
    - Draft an engineering post anchored in `r3bl-open-core` (`r3bl-cmdr` self-upgrade
      across workspace binaries), highlighting compile-time witness tokens and linking to
      both the `developerlife.com` tutorial and the GitHub monorepo.
- [ ] **Mandatory manual review:** Review all drafted submission blurbs and social posts
      before publishing.
    - [ ] `task/content_const_expr_witness_token_article.md`
