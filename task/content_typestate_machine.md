# Task: Typestate Machine Cookbook

<!-- BEGIN mktoc -->

- [Task: Typestate Machine Cookbook](#task-typestate-machine-cookbook)
- [Overview](#overview)
    - [Companion Tutorials & Tasks](#companion-tutorials--tasks)
    - [Narrative Arc](#narrative-arc)
    - [Tone & Style Rules](#tone--style-rules)
    - [Workspace Crate Showcase](#workspace-crate-showcase)
- [Tutorial Blueprint](#tutorial-blueprint)
    - [Section 1: Real-World Origin](#section-1-real-world-origin)
    - [Section 2: Problem Domain](#section-2-problem-domain)
    - [Section 3: Mental Model](#section-3-mental-model)
    - [Section 4: Developer Cookbook](#section-4-developer-cookbook)
    - [Section 5: Decision Reference](#section-5-decision-reference)
- [Implementation Plan](#implementation-plan)
    - [Phase 1: Blueprint & Alignment](#phase-1-blueprint--alignment)
    - [Phase 2: Draft & Verify Tutorial](#phase-2-draft--verify-tutorial)
    - [Phase 3: Community Publicity](#phase-3-community-publicity)

<!-- END mktoc -->

## Overview

This task file contains the blueprint and authoring instructions for generating a
[developerlife.com](https://developerlife.com) tutorial and developer cookbook on the
**Typestate Machine Pattern** in Rust: what it is, why and when to reach for it, how it
interacts with runtime branching and threads, and how to build, seal, error-model, and
test one in production.

**Real-World Origin:** Anchor the tutorial in our firsthand experience building and
evolving [`r3bl-open-core`](https://github.com/r3bl-org/r3bl-open-core). When we built the
shared self-upgrade engine in `r3bl-cmdr` (`cmdr/src/self_upgrade/`) for five binaries
across the workspace (`edi`, `giti`, `env-source`, `cargo-rustdoc-fmt`, and
`rust-analyzer-mcp-server`), our early design used two separate entry points, an
`AtomicU8` status flag paired with `ScopedMutex<Option<CrateMetadata>>`, a global mutex
singleton, and six ad-hoc wrapper types. Under real multi-binary pressures (short-lived
CLI processes, piped shell streams, stdio JSON-RPC servers, background threads, offline
networks, and cross-platform builds across Linux, macOS, and Windows), that design exposed
subtle lifecycle races and impossible-to-enforce invariants. Refactoring the engine into a
9-state `UpgradeJourney<State: StateMarker>` typestate machine turned those runtime traps
into compile-time guarantees.

**Target Audience:** Intermediate-to-advanced Rust developers designing multi-step
lifecycles, background workers, protocol/connection state machines, staged builders, or
reusable CLI and server subsystems.

### Companion Tutorials & Tasks

This article serves as the architectural capstone connecting five sibling tutorials and
distilling engineering lessons from five `r3bl-open-core` tasks:

- **Companion Tutorials:**
    1. [`task/content_two_static_meanings_article.md`](content_two_static_meanings_article.md):
       Establishes `&'static T` vs. `T: 'static` across thread boundaries, underpinning
       how owned typestate values move across `StdThreadTokioRunner`.
    2. [`task/content_const_expr_witness_token_article.md`](content_const_expr_witness_token_article.md):
       Covers call-site `upgrade_journey!` macro expansion, inline `const { ... }`
       validation, and witness tokens that initialize `UpgradeJourney<NotStarted>`.
    3. [`task/content_error_design_pattern_article.md`](content_error_design_pattern_article.md):
       Defines the 4-tier `*Error` / `*Result` / `*Outcome` / `*Report` model and explicit
       `#[source]` wiring used by typestate branching outcomes and failure states.
    4. [`task/content_rust_module_organization_article.md`](content_rust_module_organization_article.md):
       Establishes the 3-tier visibility rules (`mod`, `pub(in crate::...)`, `pub`) that
       keep typestate `into_*` transitions sealed against external forgery.
    5. [`task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`](content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md):
       Covers testing destructive `self_replace` binary swaps in subprocess isolation,
       eliminating Linux `ETXTBSY` `fork()`/`execve()` races via single-threaded
       subprocess file creation, and the empirical Linux `__fput()` post-mortem explaining
       why `flock(2)` was rejected.
- **Source Engineering Tasks:**
    1. [`task/task_binaries_self_upgrade_support.md`](task_binaries_self_upgrade_support.md):
       Core 9-state `UpgradeJourney<State>` design, Control Plane vs. Execution Plane
       separation, per-typestate module layout, and sealed `into_*` transitions.
    2. [`task/task_standardize_long_only_cli_args.md`](task_standardize_long_only_cli_args.md):
       Opaque `clap` boundary adapter (`UpgradeCLIArgs` with private fields and long-only
       flags) converting cleanly into `UpgradePolicy` before entering `NotStarted`.
    3. [`task/task_http_testing_in_roc.md`](task_http_testing_in_roc.md): Replacing a
       mutex singleton with a lock-free monotonic `PerProcessStartLatch` plus linear
       `DeferredCheckHandle` ownership (`handle_upgrade_on_exit(self)`), alongside
       deterministic `mockito` unit and integration testing.
    4. [`task/task_cleanup_miette_error_sloppiness.md`](task_cleanup_miette_error_sloppiness.md):
       Replacing erased `miette::Result` and string-flattened error fields inside
       typestates with structured `CheckFailedError` and `UpgradeFailedError` cause
       chains.
    5. [`task/task_fix_cross_platform_windows_tests.md`](task_fix_cross_platform_windows_tests.md):
       Cross-platform verification across Linux, macOS, and Windows using typed
       `CheckFailed` matching, accurate `IsTerminal` detection, and hermetic native mock
       toolchain subprocesses.

### Narrative Arc

Follow a five-stage progression where every typestate mechanism and cookbook recipe is
earned from real engineering pressures rather than presented as type-level gymnastics:

```text
┌──────────────────────┐    ┌──────────────────────┐    ┌──────────────────────┐
│ 1. Real-World Origin │───►│  2. Problem Domain   │───►│   3. Mental Model    │
│ (ROC self_upgrade &  │    │ (5 lifecycle bugs in │    │ (Typestate mechanics,│
│  5-crate ecosystem)  │    │  runtime-flag code)  │    │  Outcome + Plane sep)│
└──────────────────────┘    └──────────────────────┘    └──────────┬───────────┘
                                                                   │
                            ┌──────────────────────┐    ┌──────────▼───────────┐
                            │ 5. Decision Reference│◄───│ 4. Developer Cookbook │
                            │ (ASCII decision tree,│    │ (6 recipes from our  │
                            │  state table, rules) │    │  5 engineering tasks)│
                            └──────────────────────┘    └──────────────────────┘
```

### Tone & Style Rules

- **Constructive, grounded engineering voice:** Write from lived experience evolving
  `r3bl-open-core` ("In our first iteration of `self_upgrade`, we tracked status with an
  `AtomicU8` and an `Option<CrateMetadata>`..."). Explain _why_ simpler runtime designs
  hit real limits before introducing typestate patterns. Avoid judgmental or hyperbolic
  words.
- **Domain-agnostic framing:** Show that these recipes generalize to any multi-step Rust
  lifecycle (HTTP/RPC connection handshakes, database transactions, hardware/PTY session
  setup, background job pipelines, staged CLI/daemon lifecycles), not solely
  self-upgraders.
- **Formatting guardrails:**
    - Use ASCII / Unicode box-drawing diagrams with font-safe glyphs from `docs/boxes.md`
      (never Mermaid diagrams).
    - Use ASCII hyphens (`-`) only for list bullets, table borders, code, and compound
      words (`self-upgrade`, `compile-time`, `call-site`, `multi-crate`, `long-only`,
      `lock-free`, `by-value`, `cross-platform`, `zero-sized`, `per-process`, `in-flight`,
      `non-TTY`). Never use em-dashes, en-dashes, or hyphens to connect clauses or
      sentences.
    - Never use `$` or LaTeX math delimiters in prose.

### Workspace Crate Showcase

Ground every pattern in production code from `r3bl-open-core` and link directly to GitHub
source files, `crates.io`, and `docs.rs` so readers can inspect live implementations and
discover all five workspace crates:

- **`r3bl_tui`** (Library):
    - **Role:** Async TUI/CLI engine, Resilient Reactor Thread (`RRT`) architecture,
      `StdThreadTokioRunner`, process & `PTY` orchestration (`PtySessionBuilder`),
      HTTP/git scripting, and zero-copy gap buffer.
    - **Links:** [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/tui) ·
      [crates.io](https://crates.io/crates/r3bl_tui) · [docs.rs](https://docs.rs/r3bl_tui)
- **`r3bl-rust-analyzer-mcp-server`** (Library + Binary: `rust-analyzer-mcp-server`):
    - **Role:** Long-running JSON-RPC `MCP` server wrapping `rust-analyzer` LSP for AI
      coding agents (requires strict `stdout` purity during self-upgrade checks).
    - **Links:**
      [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/rust-analyzer-mcp-server)
      · [crates.io](https://crates.io/crates/r3bl-rust-analyzer-mcp-server) ·
      [docs.rs](https://docs.rs/r3bl-rust-analyzer-mcp-server)
- **`r3bl-build-infra`** (Library + Binary: `cargo-rustdoc-fmt`):
    - **Role:** Rust workspace developer tooling and lossless CST-based rustdoc formatter
      Cargo subcommand (fast, short-lived execution profile).
    - **Links:**
      [GitHub](https://github.com/r3bl-org/r3bl-open-core/tree/main/build-infra) ·
      [crates.io](https://crates.io/crates/r3bl-build-infra) ·
      [docs.rs](https://docs.rs/r3bl-build-infra)
- **`r3bl-cmdr`** (Library + Binaries: `giti`, `edi`, `env-source`):
    - **Role:** Interactive Git workflows, Markdown TUI editor, shell environment loader,
      and host of the shared `self_upgrade` typestate engine (`cmdr/src/self_upgrade/`).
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

- **Hook (Anchored in `r3bl-open-core`):** Tell the story of designing one shared
  `self_upgrade` engine in `r3bl-cmdr` to serve five very different binaries across the
  workspace:
    1. Full-screen interactive TUIs (`edi`, `giti`) running Tokio event loops and raw-mode
       terminal guards that must restore cooked mode before any exit prompt runs.
    2. Short-lived utilities (`env-source`, `cargo-rustdoc-fmt`) that finish in
       milliseconds, where `env-source` pipes `stdout` directly into `| source`.
    3. A long-running stdio JSON-RPC server (`rust-analyzer-mcp-server`) where a single
       stray byte on `stdout` corrupts the protocol stream.
    4. Two distinct execution modes per binary: an explicit `--upgrade` mode (immediate,
       synchronous, `5s` timeout, bypasses cooldown, exits `0` or `1`) and a default
       `--upgrade-behavior` mode (non-blocking dedicated check thread, `2s` timeout, `1h`
       `mtime` cooldown, deferred action at exit).
- **Introduce the `r3bl-open-core` Crate Map & Canonical Code Anchors:** Present the
  five-crate showcase alongside direct source anchors readers can keep open while reading:
    - `cmdr/src/self_upgrade/mod.rs` (Control Plane vs. Execution Plane overview)
    - `cmdr/src/self_upgrade/upgrade_journey/typestates/state_machine.rs`
      (`UpgradeJourney<State>`, `StateMarker`, and `# Why Not to Use impl From`)
    - `cmdr/src/self_upgrade/upgrade_journey/typestates/{not_started,disabled,skipped,checking,up_to_date,upgrade_available,check_failed,upgrading,completed}.rs`
    - `cmdr/src/self_upgrade/upgrade_journey/{start_outcome,exit_outcome,per_process_start_latch,thread_runner,upgrade_journey_macro}.rs`
    - `cmdr/src/self_upgrade/config/{cli_arg,upgrade_policy,upgrade_config}.rs`
    - `tui/src/core/common/std_thread_tokio_runner.rs` (`StdThreadTokioRunner`)
    - `tui/src/core/pty/pty_session/builder.rs` (`PtySessionBuilder` -> `PtySession` /
      `AsyncPtySession` staged builder cousin in `r3bl_tui`)

### Section 2: Problem Domain

Walk through the five concrete lifecycle failure modes we encountered before adopting a
typestate machine:

1. **Disjointed Entry Points Push Protocol Rules into Callers:**
    - Exposing separate `start_background_version_check()` and `run_upgrade()` functions
      forced every binary's `main()` to inspect CLI flags manually and coordinate which
      functions to call at startup vs. shutdown.
2. **Split Runtime Flags & `Option<Payload>` Fields Allow Out-of-Sync States:**
    - Tracking state with `AtomicU8` alongside a separate `Option<CrateMetadata>` (or a
      bag of optional fields) meant the compiler could not prove `CrateMetadata` was
      present in `UpgradeAvailable` or absent in `Disabled` and `Skipped`.
    - Similarly, carrying a broad `UpgradePolicy` enum unchanged to shutdown forced
      `unreachable!()` arms for `Disabled` and `Immediate`, which cannot reach exit
      handling.
3. **Global `Mutex` Singletons & Dropped Thread Handles Create Races and Handle
   Stealing:**
    - Dropping the background check's `JoinHandle` caused fast CLIs (`env-source`,
      `cargo-rustdoc-fmt`) to reach exit in a few milliseconds and silently abandon an
      in-flight manifest check.
    - Storing the `JoinHandle` inside a global `Mutex<SingletonState>` solved the drop bug
      at the cost of shared mutable state: duplicate `.start()` calls could contend on or
      overwrite the handle, and nothing in the type system prevented calling
      `handle_upgrade_on_exit()` twice or calling it after an `Immediate` or `Disabled`
      startup.
4. **Type-Erased `miette::Result` & `String` Errors Obscure Causes and Leak Output:**
    - Returning `miette::Result<()>` from `--upgrade` caused Rust's `Termination` handler
      to print a second `Error:` diagnostic on `stderr` and leak output even when
      `UserFeedbackChannel::Quiet` was configured.
    - Flattening failures into `CheckFailed { error: String }` and `UpgradeFailed(String)`
      stripped structured `#[source]` chains needed by callers and platform-specific
      tests.
5. **Coupled State, Globals, and Host Environment Resist Deterministic Testing:**
    - Mixing state transitions with global mutex state, live HTTP calls, `~/.cache`
      cooldown files, and inherited host `PATH` forced serialized tests and risked
      invoking the developer's real `rustup` / `cargo` toolchain on Windows.

### Section 3: Mental Model

Build a clear, practical mental model of what a typestate machine is, why it works in
Rust, and how it handles real-world runtime branching and threads:

1. **What Is the Typestate Pattern (and Why Rust Makes It Zero-Cost)?**
    - **Core idea:** Lift lifecycle states from runtime enum tags or boolean flags into
      type parameters (`pub struct UpgradeJourney<State: StateMarker>`) where each state
      is its own struct (`NotStarted`, `Checking`, `Upgrading`, `Completed`).
    - **State-specific methods:** Attach `impl UpgradeJourney<NotStarted>` vs.
      `impl UpgradeJourney<Checking>` blocks so invalid call orders (`journey.execute()`
      before `journey.start()`) do not exist in the method table and fail at compile time.
    - **State-specific data (zero `Option` unwrapping):** Zero-payload states
      (`NotStarted`, `Disabled`, `Skipped`) carry only a zero-sized private `_witness`
      field and stay `0` bytes at runtime (still sealed against bare unit-struct
      construction!). Payload states
      (`UpgradeAvailable { action_on_exit, metadata, binaries_release_base_url, .. }`,
      `Completed { metadata, resolution, .. }`) store exact verified fields with zero
      `Option::unwrap()`.
    - **Affine move transitions:** Transition methods take `self` by value
      (`fn into_upgrading(self) -> UpgradeJourney<Upgrading>`). Rust's borrow checker
      consumes the previous state token so re-using a stale state is a compile-time
      use-after-move error (`E0382`).
2. **Bridging Compile-Time Typestates with Runtime Reality (`Typestate` + `*Outcome`):**
    - Address the #1 question developers hit when applying typestates beyond toy examples:
      _"How can states be compile-time types when network responses, CLI flags, and disk
      caches are only known at runtime?"_
    - Show the two-part partnership:
        - **Deterministic step:** Returns `UpgradeJourney<NextState>` directly
          (`available.into_upgrading()`).
        - **Runtime-branching step:** Consumes `self` and returns a focused domain
          `**Outcome` enum** (`StartOutcome`, `ImmediateCheckOutcome`,
          `DeferredCheckOutcome`, `ExitOutcome`) whose variants each wrap a distinct
          `UpgradeJourney<NextState>` witness. Callers `match` exhaustively on runtime
          reality while every branch hands back a compiler-verified typestate token.

```text
┌──────────────────────────────┐
│ UpgradeJourney<Checking>     │  (Consumed by value: cannot be polled twice)
└──────────────┬───────────────┘
               │ .check_for_deferred_upgrade(action).await
               ▼
┌────────────────────────────────────────────────────────────────────┐
│ enum DeferredCheckOutcome  (Runtime branch over network & SemVer)  │
├────────────────────────────────────────────────────────────────────┤
│ ├─ UpToDate(UpgradeJourney<UpToDate>)                              │
│ ├─ UpgradeAvailable(UpgradeJourney<UpgradeAvailable>)              │
│ └─ CheckFailed(UpgradeJourney<CheckFailed>)                        │
│    (Note: UpgradeJourney<Upgrading> is unrepresentable pre-exit!)  │
└────────────────────────────────────────────────────────────────────┘
```

3. **Control Plane vs. Execution Plane Separation:**
    - **Control Plane (`cmdr/src/self_upgrade/upgrade_journey/`):** Owns _what happens
      when_ (the 9-state `UpgradeJourney<State>` graph, `PerProcessStartLatch`, and
      `ThreadRunner` thread orchestration).
    - **Execution Plane (`cmdr/src/self_upgrade/check/` & `upgrade/`):** Owns _how I/O
      work happens_ (`try_fetch_manifest`, `RemoteVersionCheckGate`,
      `try_perform_upgrade`, `prompt_user_to_upgrade`). Execution Plane functions never
      import `UpgradeJourney`; they take plain domain inputs (`&UpgradeConfig`,
      `&CrateMetadata`, `&EndpointUrl`) and return typed `Result`s or domain enums.
    - Explain why this split keeps typestate files concise, prevents generic type
      parameters from infecting I/O helpers, and lets both planes be unit-tested
      independently.

### Section 4: Developer Cookbook

Present six self-contained, copy-adaptable recipes drawn directly from our five
engineering tasks, with verified production snippets and GitHub links:

1. **Recipe 4.1: Model the State Graph, Payloads & Sealed `into_*` Transitions**
    - _Source task:_
      [`task_binaries_self_upgrade_support.md`](task_binaries_self_upgrade_support.md)
    - _Code anchors:_ `cmdr/src/self_upgrade/upgrade_journey/typestates/state_machine.rs`
      and sibling files in `typestates/`.
    - Show the generic shell, `StateMarker` trait, and module-private `Witness`:
        ```rust
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct UpgradeJourney<State: StateMarker> {
            pub(in crate::self_upgrade::upgrade_journey::typestates) config: UpgradeConfig,
            pub(in crate::self_upgrade::upgrade_journey::typestates) state: State,
        }

        pub trait StateMarker {}

        // In `typestates/state_machine.rs` — seals all 9 standalone typestate structs so
        // callers cannot forge `NotStarted`, `Completed { .. }`, etc. outside `typestates/`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(in crate::self_upgrade::upgrade_journey::typestates) struct Witness;
        ```
    - Walk through placing one state per file under `typestates/` (`not_started.rs`,
      `checking.rs`, `upgrading.rs`, `completed.rs`, etc.) so every state's fields,
      allowed outgoing `into_*` transitions, and domain methods live in one scannable
      file.
    - **Critical Guardrail (`# Why Not to Use impl From` + Sealed Payload Witnesses):**
      Explain the two-layer seal that enforces typestate integrity at compile time:
      1. **Transitions (`pub(in crate::self_upgrade) fn into_*`, never `impl From`):**
         In Rust, trait implementations on `pub` types are unconditionally `pub`, so
         implementing `From<UpgradeJourney<A>> for UpgradeJourney<B>` would allow any
         external caller to forge `let forged: UpgradeJourney<Disabled> = journey.into();`
         without calling `.start()`. Restricting `config` and `state` to
         `pub(in crate::self_upgrade::upgrade_journey::typestates)` and keeping transition
         helpers `pub(in crate::self_upgrade) fn into_*` seals state creation inside the
         module (cross-linking
         [`content_rust_module_organization_article.md`](content_rust_module_organization_article.md)).
      2. **Standalone typestate payloads (`_witness: Witness`):** Even with
         `UpgradeJourney` sealed, bare `pub struct NotStarted;` or all-`pub` payload
         structs (`Completed { metadata, resolution }`) would still let outside code
         instantiate standalone typestate values. Adding a module-scoped
         `pub(in crate::self_upgrade::upgrade_journey::typestates) struct Witness;` in
         `typestates/state_machine.rs` and
         `pub(in crate::self_upgrade::upgrade_journey::typestates) _witness: Witness` to
         all 9 states seals every typestate payload at zero runtime cost while keeping
         `journey.get_state().field` reads ergonomic (cross-linking
         [`content_const_expr_witness_token_article.md`](content_const_expr_witness_token_article.md)).

2. **Recipe 4.2: Sanitize Untrusted CLI & Compile-Time Inputs Before `NotStarted`**
    - _Source task:_
      [`task_standardize_long_only_cli_args.md`](task_standardize_long_only_cli_args.md)
    - _Code anchors:_ `cmdr/src/self_upgrade/config/cli_arg.rs`,
      `cmdr/src/self_upgrade/config/upgrade_policy.rs`, and
      `cmdr/src/self_upgrade/upgrade_journey/upgrade_journey_macro.rs`.
    - Show how to prevent invalid configuration combinations from ever entering the state
      machine:
        - `UpgradeCLIArgs` keeps its `clap` fields (`upgrade: bool`,
          `upgrade_behavior: Option<UpgradeBehaviorCLIValue>`) **private**, enforces
          long-only flags (`--upgrade`, `--upgrade-behavior`) with `conflicts_with`, sets
          `#[command(about = None, long_about = None)]` for clean `#[command(flatten)]`
          reuse, and locks the schema with `verify_cli_schema()` +
          `assert_no_custom_short_flags`.
        - `From<UpgradeCLIArgs> for UpgradePolicy` converts CLI syntax at the edge into a
          `clap`-free domain hierarchy (`UpgradePolicy::Enabled(UpgradeStrategy)` vs.
          `UpgradePolicy::Disabled`).
        - `upgrade_journey!(UserFeedbackChannel::Stderr, cli_arg.upgrade_args)` binds
          compile-time `CARGO_PKG_*` identity (`CrateVersion::from_cargo_parts`) and locks
          `UserFeedbackChannel` at compile time so `rust-analyzer-mcp-server` and
          `env-source` can never have `stdout` polluted by user CLI flags (cross-linking
          [`content_const_expr_witness_token_article.md`](content_const_expr_witness_token_article.md)).

3. **Recipe 4.3: Narrow Possible Worlds Across Branching `*Outcome` Transitions**
    - _Source tasks:_
      [`task_binaries_self_upgrade_support.md`](task_binaries_self_upgrade_support.md) and
      [`task_http_testing_in_roc.md`](task_http_testing_in_roc.md)
    - _Code anchors:_ `cmdr/src/self_upgrade/upgrade_journey/typestates/checking.rs`,
      `start_outcome.rs`, and `exit_outcome.rs`.
    - Show **progressive type narrowing** as the journey advances:
        - At `NotStarted::start(self) -> StartOutcome`, `Disabled`, `ImmediateUpgrade`,
          `DeferredUpgrade`, and `AlreadyStarted` split cleanly.
        - Inside `Checking`, `check_for_immediate_upgrade(self)` returns
          `ImmediateCheckOutcome` (`UpToDate | Upgrading | CheckFailed`), making
          `UpgradeAvailable` unrepresentable during `--upgrade`. Conversely,
          `check_for_deferred_upgrade(self, action_on_exit)` returns
          `DeferredCheckOutcome` (`UpToDate | UpgradeAvailable | CheckFailed`), making
          `Upgrading` unrepresentable before exit and unpacking `UpgradeActionOnExit`
          directly into `UpgradeAvailable`.
        - Show why `#[must_use] pub fn handle_upgrade_on_exit(self) -> ExitOutcome` lives
          on `DeferredUpgradeOutcome` rather than `StartOutcome`: callers who received
          `Disabled`, `ImmediateUpgrade`, or `AlreadyStarted` cannot even call exit
          handling, and `#[must_use]` warns at compile time if `main()` forgets to wire
          shutdown handling for `DeferredUpgrade`.

4. **Recipe 4.4: Cross Thread Boundaries with a Lock-Free Latch & Linear Handle**
    - _Source task:_ [`task_http_testing_in_roc.md`](task_http_testing_in_roc.md)
    - _Code anchors:_ `cmdr/src/self_upgrade/upgrade_journey/per_process_start_latch.rs`,
      `start_outcome.rs` (`DeferredCheckHandle`), `thread_runner.rs`, and
      `tui/src/core/common/std_thread_tokio_runner.rs`.
    - Contrast the anti-pattern (`Mutex<SingletonState>` holding `Option<JoinHandle>`)
      with splitting two orthogonal responsibilities:
        1. **Process-wide single-start guard (`PerProcessStartLatch`):** A zero-handle,
           lock-free monotonic `AtomicBool` (`false -> true` via
           `AtomicBoolExt::try_acquire`) returning `StartClaimStatus::Claimed` once and
           `AlreadyStarted` thereafter.
        2. **Linear thread ownership (`DeferredCheckHandle`):** Owned directly inside
           `DeferredUpgradeOutcome::DeferredCheckSpawned(DeferredCheckHandle)` and
           consumed by value in `handle_upgrade_on_exit(self)`. Duplicate `.start()`
           callers get `StartOutcome::AlreadyStarted` (zero handles) and can never steal
           the active check thread; short-lived binaries deterministically join the `2s`
           check at exit; double-joins fail to compile.
    - Highlight two subtle production details:
        - **Fallback typestate preservation:** `DeferredCheckHandle` stores both
          `checking: UpgradeJourney<Checking>` and
          `join_handle: StdThreadTokioJoinHandle<DeferredCheckOutcome>`. If the dedicated
          OS thread panics or its Tokio runtime fails to initialize,
          `handle_upgrade_on_exit` transitions the preserved `checking` fallback via
          `checking.into_check_failed(CheckFailedError::ThreadRunner(thread_err))` so
          every failure path still produces a valid
          `ExitOutcome::CheckFailed(UpgradeJourney<CheckFailed>)`.
        - **Caller-context independence (`StdThreadTokioRunner`):** Spawning an isolated
          OS thread with a single-threaded `current_thread` Tokio runtime (`run_blocking`
          via `std::thread::scope` and `run_non_blocking` via `Builder::spawn`) lets both
          `fn main()` (`rust-analyzer-mcp-server`, `env-source`, `cargo-rustdoc-fmt`) and
          `#[tokio::main]` (`edi`, `giti`) call the exact same synchronous `.start()` and
          `.handle_upgrade_on_exit()` methods without
          `"Cannot start a runtime from within a runtime"` panics (cross-linking
          [`content_two_static_meanings_article.md`](content_two_static_meanings_article.md)).

5. **Recipe 4.5: Compose High-Fidelity Typed `*Error` Chains Inside Terminal Typestates**
    - _Source task:_
      [`task_cleanup_miette_error_sloppiness.md`](task_cleanup_miette_error_sloppiness.md)
    - _Code anchors:_ `cmdr/src/self_upgrade/upgrade_journey/typestates/check_failed.rs`,
      `completed.rs`, `thread_runner.rs`, and `check/fetch_manifest.rs`.
    - Show how typestates and structured errors reinforce each other (cross-linking
      [`content_error_design_pattern_article.md`](content_error_design_pattern_article.md)):
        - Terminal failure states carry typed `thiserror::Error + miette::Diagnostic`
          enums instead of `String` or `miette::Report`:
            - `CheckFailed { pub error: CheckFailedError }` composing Execution Plane
              `FetchManifest(FetchManifestError)` and Control Plane
              `ThreadRunner(ThreadRunnerError)` via `#[error(transparent)]` +
              `#[diagnostic(transparent)]`.
            - `Completed { pub metadata: CrateMetadata, pub resolution: UpgradeResolution }`
              carrying `UpgradeResolution::UpgradeFailed(UpgradeFailedError)` alongside
              non-error resolutions (`Upgraded`, `DeclinedByUser`,
              `SkippedNonInteractive`, `NotifiedOnly`).
        - Explain why `ImmediateUpgradeOutcome` returns typed typestate variants rather
          than `miette::Result<()>`: `UserFeedbackChannel` stays the single output
          emitter, eliminating duplicate `Termination` diagnostics on `stderr` and
          respecting `UserFeedbackChannel::Quiet`.
        - Connect error policy to state transitions: `RemoteVersionCheckGate` touches the
          `1h` cooldown timestamp file **only** in `UpToDate` and `Completed(Upgraded)`,
          leaving the gate `Open` on `CheckFailed`, `UpgradeFailed`, `DeclinedByUser`,
          `SkippedNonInteractive`, and `NotifyOnly` so the next run retries cleanly.

6. **Recipe 4.6: Test Typestate Machines Deterministically Across Linux, macOS & Windows**
    - _Source tasks:_ [`task_http_testing_in_roc.md`](task_http_testing_in_roc.md) and
      [`task_fix_cross_platform_windows_tests.md`](task_fix_cross_platform_windows_tests.md)
    - _Code anchors:_ `cmdr/src/self_upgrade/upgrade_journey/typestates/checking.rs` (unit
      tests), `cmdr/src/self_upgrade/upgrade_journey/integration_tests/mod.rs`,
      `deferred_upgrade_unhappy_paths.rs`, `test_fixtures/http_server.rs`,
      `test_fixtures/mock_toolchain.rs`, and
      `tui/src/core/terminal_io/capabilities/capabilities_impl.rs`.
    - Present the 3-tier testing pyramid enabled by the Control/Execution Plane split and
      typed outcomes:
        1. **Direct Mid-Graph Unit Tests (Zero Global Latch, Parallel):** Construct
           `UpgradeJourney::new(cfg).into_checking(strategy)` directly inside module unit
           tests against a local `mockito::Server` and
           `RemoteVersionCheckGate::new_temp_dir(...)` with zero `#[serial]` contention
           and zero live network or `~/.cache` writes.
        2. **Sync + Async Lifecycle Parity (`scenario_*` Wrappers):** Wrap each in-process
           end-to-end `start() -> handle_upgrade_on_exit()` scenario in both `#[test]` and
           `#[tokio::test]` (resetting `PerProcessStartLatch::reset_for_testing()` under
           `#[serial]`) to prove zero nested-runtime panics across sync and async
           binaries.
        3. **Cross-Platform & Hermetic Subprocess Verification:**
            - Show how matching `ExitOutcome::CheckFailed(journey)` ->
              `CheckFailedError::FetchManifest(FetchManifestError::HttpRequestFailed { ref src_err, .. })`
              pinpointed Windows's `~2.0s` loopback TCP `SYN` retransmission race against
              the `2s` deferred timeout (`src_err.is_connect() || src_err.is_timeout()`)
              without weakening production timeouts.
            - Show how pure `std::io::IsTerminal` detection drives deterministic
              `UpgradeResolution::SkippedNonInteractive` transitions inside isolated
              `Stdio::null()` subprocesses on all three OSes.
            - Show how `MockToolchain` compiles a native zero-dependency Rust stub binary
              once (`OnceLock<Vec<u8>>`) into a hermetic `PATH` with quarantined
              `RUSTUP_HOME` and `CARGO_HOME` (`HermeticExecContext`) so `PTY` + `OSC 9;4`
              source-fallback transitions run end-to-end on Linux, macOS, and Windows
              without ever touching the host toolchain.

### Section 5: Decision Reference

Provide three bookmarkable engineering references:

1. **ASCII Decision Flowchart (Choosing the Right State Representation):**

```text
Does your type have multi-step ordering rules or state-specific fields?
├── No ──► Plain struct (see 3-tier encapsulation in Witness Tokens article)
└── Yes ─► Are valid next steps known statically by the caller, or chosen at
           runtime from external events / arbitrary loops?
           ├── Arbitrary cyclic transitions (e.g., VT-100 byte parser, UI focus)
           │   └─► Runtime `enum` state machine (`match (&mut state, event)`)
           ├── Strictly linear setup (e.g., `PtySessionBuilder` -> `PtySession`)
           │   └─► Pure Typestate Builder (`fn step(self) -> Next`)
           └── Directed lifecycle DAG with I/O, policy, or thread branches
               (e.g., `UpgradeJourney<State>`)
               └─► Hybrid Typestate + Branching `*Outcome` Enums
```

2. **The 9-State `UpgradeJourney<State>` Reference Table:**
    - Columns: `Typestate`, `Payload Fields`, `Entered From`, `Transitions To`,
      `Thread & Cooldown Behavior`.
    - Covers all 9 states (`NotStarted`, `Disabled`, `Skipped`, `Checking`, `UpToDate`,
      `UpgradeAvailable`, `CheckFailed`, `Upgrading`, `Completed`) in one compact table.
3. **Cookbook Checklist & Anti-Patterns to Avoid:**
    - **Seal both transitions (`pub(in crate::...) fn into_*`, never `impl From`) and
      standalone state structs (`_witness: Witness`):** Prevents external callers from
      forging either `UpgradeJourney<State>` transitions or standalone typestate payloads.
    - **Validate at the boundary, narrow across states:** Convert `clap` / wire types into
      domain enums before `NotStarted`, then narrow payloads at each transition so handled
      modes (`Disabled`, `Immediate`) become unrepresentable downstream.
    - **Separate single-start latches from linear handles:** Use an `AtomicBool` latch for
      at-most-once guards, and return thread/session handles linearly inside `#[must_use]`
      outcome enums consumed by value.
    - **Keep I/O in a stateless Execution Plane:** Typestate methods orchestrate decisions
      and transitions; stateless Execution Plane functions perform HTTP, filesystem, and
      subprocess work.
    - **Carry typed `#[source]` errors inside failure states:** Preserve structured
      diagnostics instead of flattening errors to `String` or leaking `miette::Result`
      across internal boundaries.

---

## Implementation Plan

### Phase 1: Blueprint & Alignment

- [x] Research `cmdr/src/self_upgrade/`, `r3bl_tui` concurrency/PTY primitives, the four
      companion `content_*.md` tutorials, and all five source engineering tasks.
- [x] Author `task/content_typestate_machine.md` and link it in
      `task/task_prepare_v0_8_0_meta_task.md`.
- [ ] **Mandatory manual review:** Verify the tutorial blueprint, cookbook structure, and
      meta-task entry before drafting the article.
    - [ ] `task/content_typestate_machine.md`
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`

### Phase 2: Draft & Verify Tutorial

- [ ] Confirm target output file path (or `developerlife.com` repo path) for the tutorial
      markdown draft.
- [ ] Verify all extracted code snippets, type signatures, and GitHub / `crates.io` /
      `docs.rs` URLs against `r3bl-open-core` `main`.
- [ ] Draft Sections 1 through 5 following the `Tutorial Blueprint` and
      `Tone & Style Rules`, including cross-links to the four companion tutorials.
- [ ] Format markdown with `prettier --write` and audit for link accuracy, font-safe ASCII
      diagrams, and prose rules.
- [ ] **Mandatory manual review:** Verify every file created or modified in this phase.
    - [ ] `task/content_typestate_machine.md`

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
      `Typestate Machines in Production Rust: A Practical Developer Cookbook`) and prepare
      a concise first comment summarizing the `r3bl-open-core` `self_upgrade` architecture
      and GitHub repo links.
- [ ] **Reddit:**
    - **`r/rust` (Primary):** Follow Rule 2 (descriptive title, no `[Blog]` tag) and Rule
      6 (at most 1 self-promotion post per week) with `Article` / `Tutorial` flair; pair
      the link with a high-signal technical summary covering `UpgradeJourney<State>`, why
      `impl From` breaks typestate sealing, branching `*Outcome` enums, linear thread
      handles, and direct `r3bl-open-core` source links.
    - **`r/programming` & `r/softwarearchitecture`:** Share the `developerlife.com`
      article focusing on encoding lifecycle invariants, linear resource handles, and
      Control Plane vs. Execution Plane separation in static type systems.
- [ ] **LinkedIn:**
    - Draft an engineering post anchored in `r3bl-open-core` (`r3bl-cmdr` self-upgrade
      across all five workspace crates), highlighting how typestate machines eliminate
      lifecycle races and linking to both the `developerlife.com` tutorial and the GitHub
      monorepo.
- [ ] **Mandatory manual review:** Review all drafted submission blurbs and social posts
      before publishing.
    - [ ] `task/content_typestate_machine.md`
