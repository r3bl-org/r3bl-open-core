# Task: Rust Module Organization Best Practices Tutorial

<!-- BEGIN mktoc -->

- [Task: Rust Module Organization Best Practices Tutorial](#task-rust-module-organization-best-practices-tutorial)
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
[developerlife.com](https://developerlife.com) tutorial on organizing modules, visibility,
barrel exports, rustdoc links, macros, and filenames cleanly in growing multi-crate Rust
workspaces.

**Real-World Origin:** Anchor the tutorial in our firsthand experience building and
evolving [`r3bl-open-core`](https://github.com/r3bl-org/r3bl-open-core). *The Rust
Programming Language* book teaches `mod` and `use` syntax on small examples, then stops.
Once `r3bl-open-core` grew into a five-crate workspace spanning hundreds of source files,
`#[macro_export]` macros, platform-specific backends, PTY integration tests, and rich
`docs.rs` architecture guides, ad-hoc `pub mod` declarations and `#[cfg(any(test, doc))]`
visibility workarounds began leaking internal filenames, duplicating public API paths,
breaking cross-folder intra-doc links, and triggering glob re-export collisions.
Standardizing the entire workspace onto a cohesive module architecture surfaced clear,
repeatable patterns that apply to any growing Rust crate.

**Target Audience:** Intermediate-to-advanced Rust developers whose crates have grown past
20 files and who want crisp public APIs, friction-free refactoring, reliable `cargo doc`
builds, and low cognitive load across large workspaces.

### Narrative Arc

Follow a five-stage progression where every rule is earned from real compiler, `rustdoc`,
and refactoring pressures rather than stated upfront as dogma:

```text
┌──────────────────────┐    ┌──────────────────────┐    ┌──────────────────────┐
│ 1. Real-World Origin │───►│  2. Problem Domain   │───►│   3. Mental Model    │
│ (ROC evolution &     │    │ (5 scaling pressures │    │ (Barrel vs namespace │
│  5-crate ecosystem)  │    │  past ~20 files)     │    │  + 3-tier visibility)│
└──────────────────────┘    └──────────────────────┘    └──────────┬───────────┘
                                                                   │
                            ┌──────────────────────┐    ┌──────────▼───────────┐
                            │ 5. Decision Reference│◄───│ 4. Solution Patterns │
                            │ (ASCII decision tree │    │ (Production ROC code,│
                            │  & lookup table)     │    │  docs, macros, names)│
                            └──────────────────────┘    └──────────────────────┘
```

### Tone & Style Rules

- **Constructive, grounded engineering voice:** Write from lived experience evolving
  `r3bl-open-core` ("Early in `r3bl-open-core`, we declared nearly every submodule
  `pub mod`..."). Avoid judgmental or hyperbolic phrasing.
- **Domain-agnostic framing:** Make clear that these patterns apply to any Rust codebase
  (libraries, web/RPC servers, CLI/build tools, protocol schemas, UI engines), not only
  terminal crates.
- **Formatting guardrails:**
    - Use ASCII / Unicode box-drawing diagrams with font-safe glyphs from `docs/boxes.md`
      (never Mermaid diagrams).
    - Use ASCII hyphens (`-`) only for list bullets, table borders, code, and compound
      words (`multi-crate`, `folder-local`, `crate-wide`, `intra-doc`). Never use
      em-dashes, en-dashes, or hyphens to connect clauses or sentences.
    - Never use `$` or LaTeX math delimiters.

### Workspace Crate Showcase

Ground every pattern in production code from `r3bl-open-core` and link directly to GitHub
source files, `crates.io`, and `docs.rs`:

- **`r3bl_tui`** (Library):
    - **Role:** Async TUI/CLI engine, `VT-100` ANSI parser, `PTY` orchestration, HTTP/git
      scripting, and zero-copy gap buffer.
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

- **Hook (Anchored in `r3bl-open-core`):** Tell the practical story of how module
  structure evolved in `r3bl-open-core`:
    1. Early on, writing `pub mod` for every file plus `pub use *;` made symbols easy to
       reach while iterating rapidly.
    2. Once the workspace scaled to five published crates and hundreds of files, that
       informal convention created subtle friction: moving or renaming an internal file
       broke external imports, `rustdoc` search indices listed duplicate paths, dead code
       hid behind accidental `pub mod` visibility, and `#[cfg(any(test, doc))]` shims
       proliferated across production `mod.rs` files.
- **Introduce the `r3bl-open-core` Crate Map & Canonical Reference:** Present the
  five-crate overview alongside the workspace conventions codified in
  `.agents/skills/organize-modules/SKILL.md` and
  `.agents/skills/organize-modules/examples.md` so readers can inspect live production
  coordinators on GitHub and `docs.rs` (`tui/src/lib.rs`, `cmdr/src/lib.rs`,
  `cmdr/src/analytics_client/mod.rs`, `cmdr/src/self_upgrade/mod.rs`,
  `tui/src/core/mod.rs`, `.cargo/config.toml`).

### Section 2: Problem Domain

Walk through the five organic scaling pressures that emerge once a Rust crate grows past a
handful of files:

1. **Accidental hybrids (`pub mod foo;` + `pub use foo::*;`) duplicate public API paths
   and hide dead code:**
    - Combining both on inner/leaf files exposes every symbol at multiple public paths
      (for example, both `r3bl_cmdr::upgrade_check::show_exit_message` and
      `r3bl_cmdr::show_exit_message`), clutters `docs.rs`, risks `ambiguous_glob_reexports`
      collisions, and silences `dead_code` warnings on internal helper modules (such as
      `ui_str.rs`).
2. **Leaking internal filenames breaks refactoring freedom:**
    - Exposing `pub mod types;`, `pub mod helpers;`, or `pub mod cli_arg;` forces callers
      to depend on file layout instead of domain concepts. Splitting or renaming a file
      becomes a SemVer-breaking change.
3. **Documenting internals collides with visibility and `[dev-dependencies]`:**
    - Without `--document-private-items`, developers reach for dual-arm
      `#[cfg(any(test, doc))] pub mod` shims on production code just to make intra-doc
      links work.
    - Even with `--document-private-items`, `rustdoc` still enforces `rustc` privacy rules
      on cross-folder `mod@crate::...` paths.
    - Putting `#[cfg(any(test, doc))]` on test fixture modules breaks `cargo doc` whenever
      a helper imports a `[dev-dependency]` (such as `mockito` or `serial_test`), because
      Cargo never links `[dev-dependencies]` under `cfg(doc)`.
4. **Macros and glob re-exports interact in surprising ways:**
    - Calling a crate-local `#[macro_export]` macro via `crate::my_macro!()` or
      `$crate::helper_macro!()` triggers the
      `macro_expanded_macro_exports_accessed_by_absolute_paths` future-incompatibility
      lint ([rust-lang/rust#52234](https://github.com/rust-lang/rust/issues/52234)).
    - Generic `macros.rs` filenames collide across modules when exposed in tests or docs.
5. **Filename collisions ("inception paths") and comment banners add cognitive load:**
    - Patterns like `chunk_framer/chunk_framer.rs` duplicate parent directory names in
      paths, editor tabs, and stack traces.
    - Long files divided by `// ======= Section =======` banners miss out on Rust's
      built-in module scoping.

### Section 3: Mental Model

Distill the entire design into three clean concepts:

1. **Concept 1: Barrel Export vs. Public Namespace vs. Crate-Root Dual-Access Hub:**
    - **Barrel Export (`mod child;` + `pub use child::*;`)**: Hide the filename; hoist
      items to a flat API. You do **not** need `pub mod` for barrel exports to work.
    - **Public Namespace (`pub mod ns;`, no `pub use ns::*;`)**: Keep the module name as
      part of the API when it adds meaning or prevents collisions (such as
      `report_analytics::disable()`, `upgrade_check::show_exit_message()`, `edi::CLIArg`,
      `giti::CLIArg`).
    - **Crate-Root Dual-Access Hub (`lib.rs` only)**: The one intentional place to pair
      `pub mod domain;` with `pub use domain::*;`, giving external users both a flat
      crate-root prelude (`use r3bl_tui::try_choose;`) and browsable subsystem pages /
      disambiguated imports (`use r3bl_tui::readline_async::StyleSheet;`,
      `r3bl_cmdr::self_upgrade`).
2. **Concept 2: The 3-Tier Visibility Ladder (Minimum Scope as an Architecture Signal):**
    - **Folder-local (`mod foo;`)**: Default minimum scope. Visible to parent and folder
      siblings/descendants, and documented automatically via `--document-private-items`.
    - **Crate-wide (`pub(crate) mod foo; // <1-line reason>.`)**: Widened **only** when
      cousin folders, ancestor-to-grandchild `mod@crate::...` rustdoc links, or
      out-of-folder tests require path access. The inline comment makes every cross-folder
      coupling self-documenting.
    - **Public (`pub mod foo;`)**: External API commitment (non-globbed namespaces or
      top-level crate-root domain hubs).
3. **Concept 3: Decouple Documentation Visibility from Public API Visibility:**
    - Configure `--document-private-items` (`.cargo/config.toml` + `docs.rs` metadata) and
      `[workspace.lints.rustdoc] private_intra_doc_links = "allow"` so `cargo doc` renders
      internal architecture pages without leaking private modules into the public API.

### Section 4: Solution Patterns

Walk through five concrete implementation patterns backed by real `r3bl-open-core` code:

1. **Subsection 4.1: Barrel Exports, Public Namespaces, and the Crate-Root Exception**
    - Contrast `cmdr/src/self_upgrade/mod.rs` (pure barrel export),
      `cmdr/src/analytics_client/mod.rs` (mixed public namespaces `report_analytics` /
      `upgrade_check` + barrel-exported `analytics_action` / `analytics_cli_arg` +
      private `proxy_machine_id` / `ui_str`), and `tui/src/lib.rs` / `cmdr/src/lib.rs`
      (top-level crate-root dual-access hubs).
    - Show the real-world dead-code payoff: tightening `pub mod ui_str;` + `pub use ui_str::*;`
      to folder-local `mod ui_str;` immediately let `rustc` detect and delete 8 unused
      functions that had been silently kept alive by public visibility.
    - Include the 4-row cheat sheet comparing `mod + pub use *`, `pub(crate) mod + pub use *`,
      `pub mod` alone, and the accidental hybrid.
2. **Subsection 4.2: Progressive-Disclosure `mod.rs` Coordinators**
    - Show the canonical top-to-bottom layout:
        1. Optional `#![rustfmt::skip]` when manual alignment conveys grouping.
        2. Top `#[macro_use]` block (only when needed, never split by visibility).
        3. Single `// Attach.` header for single-tier coordinators, or wide-to-narrow
           `// Attach. Public (Inter-crate).`, `// Attach. Crate-wide (Intra-crate).`,
           `// Attach. Folder-local (Intra-module).` headers when tiers mix.
        4. `// Re-export.` block for barrel re-exports.
        5. Separated test/doc-only modules.
    - Show how the mandatory 1-line inline reason comment on `pub(crate) mod` turns
      `mod.rs` into a readable dependency map.
3. **Subsection 4.3: Rustdoc Internals, Cross-Folder `mod@` Links, and Test Modules**
    - Explain why `--document-private-items` handles parent/sibling links automatically,
      while cross-folder links still require transitive `pub(crate) mod` along the path
      (with `mod@crate::...` syntax).
    - Reserve single-arm `#[cfg(any(test, doc))] pub(crate) mod ...;` strictly for
      test-only modules (zero dual-arm negated-`cfg` shims on production code).
    - Present the **Two-Layer Split for `[dev-dependencies]`**: keep module shells and
      pure-`[dependencies]` fixtures under `#[cfg(any(test, doc))]`, and narrow test
      runners or `[dev-dependencies]` helpers (like `mockito`) with `#[cfg(test)]`.
    - Present the **Cross-Platform Doc Gate Trap**: why
      `#[cfg(all(target_os = "linux", any(test, doc)))]` breaks macOS/Windows docs, and
      how `#[cfg(any(doc, all(target_os = "linux", test)))]` (plus Unix-API variants)
      fixes it.
4. **Subsection 4.4: `#[macro_use]` Propagation Without Future-Incompat Warnings**
    - Show lowest-common-ancestor `#[macro_use]` lifting in `tui/src/core/mod.rs` and
      `tui/src/core/ansi/constants/mod.rs`.
    - Explain why `#[macro_export]` stays on shared macros (for external callers and
      rustdoc pages) while internal callers invoke macros unqualified via textual
      `#[macro_use]` scope instead of `use crate::my_macro;` or `$crate::helper_macro!()`.
5. **Subsection 4.5: File & Module Naming Conventions**
    - **Inception collision avoidance:** `chunk_framer/chunk_framer_struct.rs` and
      `parser/parser_enum.rs` instead of `chunk_framer/chunk_framer.rs` (only when a file
      would collide with its parent directory name).
    - **Semantic suffixes:** `<xyz>_entry_point.rs`, `<xyz>_public_api.rs` /
      `<xyz>_internal_api.rs`, and `<domain>_macros.rs` (never generic `macros.rs`).
    - **Inner `mod` blocks vs. separate files:** Replacing `// ==== Section ====` comment
      banners with inner `mod` blocks in small files (~under 300 lines) and splitting into
      separate files once groups exceed ~100 lines or diverge in imports.

### Section 5: Decision Reference

- Provide a bookmarkable ASCII decision flowchart (choosing between `mod`,
  `pub(crate) mod`, `pub mod`, `pub use *`, and `#[cfg(any(test, doc))]`) and a compact
  lookup table covering visibility, rustdoc, tests, macros, and file naming.

---

## Implementation Plan

### Phase 1: Blueprint & Narrative Alignment

- [x] Document the crate-root dual-access hub exception and quick cheat sheet in
      `.agents/skills/organize-modules/SKILL.md`,
      `.agents/skills/organize-modules/examples.md`, and `.agents/AGENTS.md`.
- [x] Draft the complete tutorial blueprint and authoring guidelines in
      `task/content_rust_module_organization_article.md`.
- [ ] **Mandatory manual review:** Verify the tutorial blueprint and authoring
      instructions before drafting the article.
    - [ ] `task/content_rust_module_organization_article.md`
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
    - [ ] `.agents/skills/organize-modules/SKILL.md`
    - [ ] `.agents/skills/organize-modules/examples.md`
    - [ ] `.agents/AGENTS.md`

### Phase 2: Draft & Verify Tutorial

- [ ] Confirm target output file path (or `developerlife.com` repo path) for the tutorial
      markdown draft.
- [ ] Verify all extracted code snippets, module paths, and GitHub / `crates.io` /
      `docs.rs` URLs against `r3bl-open-core` `main`.
- [ ] Draft Sections 1 through 5 following the `Tutorial Blueprint` and
      `Tone & Style Rules`.
- [ ] Format markdown with `prettier --write` and audit for link accuracy, font-safe ASCII
      diagrams, and prose rules.
- [ ] **Mandatory manual review:** Verify every file created or modified in this phase.
    - [ ] `task/content_rust_module_organization_article.md`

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
      `Organizing Modules, Visibility, and Barrel Exports in Large Rust Workspaces`) and
      prepare a concise first comment summarizing the `r3bl-open-core` context and GitHub
      repo links.
- [ ] **Reddit:**
    - **`r/rust` (Primary):** Follow Rule 2 (descriptive title, no `[Blog]` tag) and Rule
      6 (at most 1 self-promotion post per week) with `Article` / `Tutorial` flair; pair
      the link with a high-signal technical summary covering barrel exports vs. public
      namespaces, the 3-tier visibility ladder, `--document-private-items`, and direct
      `r3bl-open-core` source links.
    - **`r/programming` & `r/softwarearchitecture`:** Share the `developerlife.com`
      article focusing on API boundaries, encapsulation, and scalable module architecture
      in Rust workspaces.
- [ ] **LinkedIn:**
    - Draft an engineering post anchored in the `r3bl-open-core` evolution across all five
      crates (`r3bl_tui`, `r3bl-rust-analyzer-mcp-server`, `r3bl-build-infra`,
      `r3bl-cmdr`, `r3bl_analytics_schema`), highlighting the barrel-export vs. namespace
      mental model and linking to both the `developerlife.com` tutorial and the GitHub
      monorepo.
- [ ] **Mandatory manual review:** Review all drafted submission blurbs and social posts
      before publishing.
    - [ ] `task/content_rust_module_organization_article.md`
