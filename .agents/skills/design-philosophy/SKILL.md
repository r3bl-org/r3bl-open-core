---
name: design-philosophy
description:
    Core design principles for the codebase - cognitive load, progressive disclosure, type
    safety, abstraction worth. Use when designing APIs, modules, or data structures.
---

# Design Philosophy Skill

Apply these principles when writing or reviewing code.

## When to Use

- Proactively when designing new APIs, modules, or data structures
- When refactoring existing code
- When reviewing code for maintainability

## Core Principles

### 1. Minimize Cognitive Load

Code should be easy to understand without loading too much into working memory.

**Guidelines:**

- Good Separation of Concerns (SoC) means fewer "things" to keep in mind
- Each module/function should have a single, clear responsibility
- Limit the number of concepts a reader must hold simultaneously
- **Clean Imports**: Use `use` statements at the top of files rather than inline absolute
  paths (e.g. `crate::Type`) to reduce visual noise and cognitive clutter in function
  bodies.
- **Explicit `Option` / `Result` Naming (`maybe_` / `res_`)**: Prefix `Option<T>` local
  variables, struct fields, and function parameters with `maybe_` (e.g.,
  `maybe_style: Option<TuiStyle>`, `let maybe_viewport`), and prefix `Result<T, E>` local
  variables and function parameters with `res_` (e.g., `let res_bytes`). Drop the prefix
  once unwrapped (e.g., `if let Some(style) = maybe_style`, `let bytes = res_bytes?;`).
  Readers immediately see optionality and fallibility at call sites without hunting for
  type signatures. See
  [Naming `Option` and `Result` Values in `patterns.md`](patterns.md#naming-option-and-result-values).
- **Explicit `impl Into<T>` Parameter Naming (`arg_`)**: Prefix function and method
  parameters that accept `impl Into<T>` (and `impl AsRef<T>` when converted into an owned
  or domain binding inside the body) with `arg_` (e.g.,
  `arg_config: impl Into<HermeticExecContextConfig>`, `arg_key: impl Into<String>`). Drop
  the `arg_` prefix once converted inside the body (e.g., `let config = arg_config.into();`,
  `let key = arg_key.into();`). This keeps the clean domain name available for the
  converted value without variable shadowing and signals at the signature that conversion
  happens inside. See
  [Naming `impl Into<T>` Parameters (`arg_` Prefix) in `patterns.md`](patterns.md#naming-impl-intot-parameters-arg_-prefix).
- **No Magic Numbers/Strings**: Extract domain-specific numbers and strings (like ANSI
  mode integers or escape sequences) into named constants (e.g., in
  `tui/src/core/ansi/constants/`). Do not use magic numbers directly in business logic or
  pattern matches, as this requires readers to memorize their meaning.
- **Constant Derivation Hierarchy (No Duplicate Literals)**: Never duplicate raw literals
  across byte, string, and length constants. Derive related constants from a single base
  definition:
    - **Atomic Primitives (Single byte/char)**: Define the `u8` constant first (`u8` to
      `char` via `ascii_byte_to_char` to `&str` via `ascii_byte_to_str`).
    - **Composed Sequences (Multi-byte strings)**: Define the `&str` constant first
      (`&str` via compile-time concatenation/macro to `&[u8]` via `.as_bytes()` to `usize`
      via `.len()`). See
      [Constant Design Patterns in `patterns.md`](patterns.md#constant-design-patterns).
- **Technical Precision**: Use standard, precise terminology (e.g., Parameter vs.
  Argument) to ensure the reader's mental model matches the implementation exactly. See
  the [Terminology Precision] guide.

[Terminology Precision]: ../write-documentation/terminology-precision.md

### 2. Progressive Disclosure

Reveal complexity only when needed.

**Guidelines:**

- Public APIs should be minimal and intuitive
- Advanced features should be discoverable but not in-your-face
- Documentation follows inverted pyramid: high-level first, details later
- Module structure should guide users from simple to advanced
- **Elegant Constructor DSL (`impl Into<Config>` + `From<()>` + `+` / `+=`)**: When a
  constructor accepts a small set of distinct policy or option types (2-4 fields), take
  `arg_config: impl Into<MyConfig>`, define the default via `impl From<()> for MyConfig`,
  provide single-field `From` and `+` / `+=` composition, and isolate all trait impls in a
  private `mod impl_elegant_constructor_dsl_pattern` tagged with
  `// XMARK: Elegant Constructor DSL.`. See
  [Elegant Constructor DSL in `patterns.md`](patterns.md#elegant-constructor-dsl).
- **Type-Centric Co-location (Associated Functions over Floating Functions)**: Prefer
  associated functions and methods on domain types over free-floating helper functions.
    - **Co-locate with Return Type**: When a function's primary job is constructing,
      parsing, or classifying a domain type `T` (e.g.
      `classify_csi_buffer -> CsiBufferKind`), make it an associated function on `T`
      (`CsiBufferKind::classify`).
    - **Co-locate with Subject Type**: When a function interprets, translates, or queries
      `T` (e.g. `parse_ss3_command(byte) -> Option<VT100KeyCodeIR>`), make it an
      associated method or function on `T` (`Ss3BufferKind::decode(self)` /
      `Ss3BufferKind::parse_command(byte)`).
    - **Keep Floating When Appropriate**: Reserve floating functions for high-level
      pipeline entry points / coordinators (e.g. `parse_keyboard_sequence` returning
      generic IR), multi-type algorithms, or functions returning external/standard library
      types (`u32`, `String`).

### 3. Make Illegal States Unrepresentable

Use the type system to prevent bugs at compile time.

**Guidelines:**

- Prefer newtypes over primitives (e.g., `Index` instead of `usize`)
- **Eliminate Boolean Soup / Boolean Blindness**: Never use raw `bool` flags, struct
  fields, function parameters, or return values in domain code (e.g.
  `fn process(flag: bool)` or `fn is_default() -> bool`). Replace boolean soup with
  self-documenting domain enums (e.g. `SyntaxHighlightPipeline::R3BLMarkdown` instead of
  `is_file_extension_default() -> bool`, `TrailingNewline::Present` / `Absent`, or
  `HasSelection::Yes` / `No`). Domain enums make call sites self-documenting and leverage
  Rust's `match` or `==` for explicit checking.
    - **No `.is_*() -> bool` Helpers on Domain Enums**: Do **NOT** add
      `pub fn is_modified(self) -> bool` or similar boolean conversion helpers onto domain
      enums. Callers must match on the enum or compare directly against the variant (e.g.
      `status == FormatStatus::Modified`).
    - **When `bool` Is Acceptable (`std` & Third-Party Compatibility Only)**: Raw `bool`
      is permitted **solely** when required for compatibility with `std`, `clippy`, or
      third-party crate contracts:
        1. `std` collection conventions: `pub fn is_empty(&self) -> bool` when paired with
           `pub fn len(&self)` (enforced by `clippy::len_without_is_empty`).
        2. `std` trait signatures and higher-order closures: implementing `PartialEq::eq`
           or passing predicate closures to `std` iterator/collection methods
           (`.filter(...)`, `.any(...)`, `.all(...)`, `.retain(...)`).
        3. Third-party derive macro contracts: struct fields required by derive macros
           such as `#[derive(clap::Parser)]` CLI switch flags
           (`#[arg(long)] pub verbose: bool`).
- **Avoid Boolean Blindness in Mutator Returns (`Option<T>` / `Option<()>` vs Domain
  Enums)**: Mutator methods taking `&mut self` that delete or replace text cannot return
  borrowed slices (`Option<&str>`) or metadata offsets (`DocSeg`) because the borrow
  checker forbids returning a `&str` borrowing from `self` across a `&mut self` mutation,
  and deleted bytes no longer exist in memory. Returning a text payload from a `&mut self`
  mutator unavoidably requires an owned heap allocation (`Option<String>`). Return a
  payload `Option<T>` (e.g. `Option<LineMetadata>` for zero-allocation metrics or
  `Option<String>` for text) ONLY when callers genuinely consume it. If no text payload is
  consumed by callers:
    - **Use `Option<()>` ONLY when callers chain with `?`**: When a mutator can fail (e.g.
      out-of-bounds index) and callers short-circuit on `None` using `?`, return
      `Option<()>` (`Some(())` for success, `None` for failure).
    - **Use a Domain Enum when callers do NOT chain with `?`**: Using `Option<()>` when
      callers do not short-circuit with `?` is an **anti-pattern** because it forces
      `.is_some()` checks (boolean blindness in disguise) and misrepresents a valid no-op
      state as failure (`None`). For sequential passes or status-reporting mutators,
      return an explicit domain enum (e.g. `FormatStatus::Modified` /
      `FormatStatus::Unchanged`).
- **Constructor Conventions (`Default` over No-Arg `new()`)**: If a type requires no
  arguments for construction, derive or implement `Default` (`#[derive(Default)]`) and do
  **NOT** create a redundant `pub fn new() -> Self` method. Use parameterized constructors
  (`with_capacity(...)` or `new(arg: Type)`) only when arguments are required.
- **Choose the Right Encapsulation Tier (3-Way Field & Constructor Matrix)**: Before
  making fields `pub` or writing boilerplate getters, classify the type's invariants:
    1. **Pure Data / Config (`pub` fields, no witness)**: Every combination of field
       values is valid (`HermeticExecContextEnvConfig`, `CrateVersion`, `FormatOptions`,
       `VPPos`). Keep all fields `pub` with zero witness ceremony.
    2. **Construction-Time Invariant + Ergonomic `pub` Fields (`pub` fields +
       `_witness`)**: Construction establishes side effects, singleton claims, channel
       pairing, RAII acquisition, or cached state, while fields must stay `pub` afterward
       for **split-borrowing** (e.g. `tokio::select!` borrowing multiple `&mut` fields at
       once), **declarative macro expansion** (`$rla.shared_writer`), or zero-getter
       ergonomics (`PtySession`, `ReadlineAsyncContext`, `DirectToAnsiInputDevice`,
       `EditorEngine`). Never rely on prose _"Please do not construct this struct
       directly"_ doc comments, `#[non_exhaustive]` on structs (which does nothing
       intra-crate), or `#[derive(Default)]` on custom-initialized types (implement
       `Default` manually by delegating to `Self::new(...)`).
    3. **Ongoing Post-Construction Mutation Invariant (Private fields + read-only
       accessors / methods)**: When mutating `instance.field = bad` _after_ construction
       would violate a value or safety invariant (`EndpointUrl`, `TermRowDelta`,
       `TempDir`, `TempDirChildPath`, or `HermeticExecContext` whose `env` `PATH` is bound
       to `bin_dir`), keep the fields **private** — `_witness` alone does not prevent
       post-construction mutation of `pub` fields (and private fields already block direct
       construction without needing `_witness`).
- **Seal Construction with Zero-Sized Witness Tokens (`struct`, Unit RAII Guard,
  `enum`)**: Attach a zero-sized `_witness` whenever construction must be funneled through
  `new` / `try_new` / a builder so direct construction of the struct, enum, or type
  outside the constructor fails at compile time across both intra-crate and cross-crate
  callers. **Terminology rule:** Always write **"direct construction"** (or **"direct
  creation of struct/enum bypassing the constructor"**) in rustdoc and comments — never
  use `"struct-literal construction"` (plain English, works uniformly for structs, tuple
  structs, and enums):
    - **Prefer `pub(in crate::<ancestor_module>)` — never use `pub(super)`**: Whenever a
      witness field, witness type, or restricted constructor must be visible to sibling
      submodules, always spell out the exact ancestor path with
      `pub(in crate::<path>)` (e.g., `pub(in crate::core::log)`,
      `pub(in crate::core::resilient_reactor_thread)`,
      `pub(in crate::self_upgrade::upgrade_journey::typestates)`). Never write
      `pub(super)` — explicit `crate::...` paths let readers immediately see the allowed
      module boundary without mentally resolving `super`.
    - **`pub struct` (with `pub` fields)**: Use a **private** field `_witness: Witness`
      with a **private** `struct Witness;` (`AsyncPtySession`, `EditorEngine`),
      or `pub(in crate::<path>)` when constructed by a sibling submodule factory
      (`GlobalLogFileGuard`, `UpgradeJourney` typestates).
    - **Zero-field RAII unit guard (`pub struct Guard`)**: **Never** write an RAII guard
      with `Drop` side effects as a bare unit struct (`pub struct RawModeGuard;`,
      `pub struct GlobalLogFileGuard;`). A `pub` unit struct is _also_ a public value
      literal, allowing `drop(RawModeGuard)` anywhere to run `Drop` teardown without ever
      calling `try_new()`. Always seal zero-field RAII guards with `_witness: Witness` (or
      a private `()` tuple field).
    - **Document *why* in plain English for every `_witness` (both constructor-sealed and
      constructorless structs)**:
        1. **Protecting a sealed constructor (`pub(in crate::<path>) fn new` /
           `pub fn try_new`)**: On the constructor's rustdoc, explain in plain English:
           (a) what `Drop` or initialization does, (b) why restricting creation prevents
           outside modules from accidentally triggering teardown or creating an
           unbacked/inert guard, and (c) which public entry point callers should use or
           hold instead (e.g., `GlobalLogFileGuard::new()`, `SubscriberGuard::new()`,
           `TerminationGuard::new()`, `PtyTestWatchdog::new()`, `RawModeGuard::try_new()`).
        2. **Protecting a struct with no constructor from direct instantiation**: When a
           `pub struct` with `pub` fields has no constructor of its own and is only built
           by an enclosing type (e.g., `InterruptOnDrop`, constructed only inside
           `SubscriberGuard::new`), document on the struct itself in plain English why
           external code must not construct and drop a standalone literal and which
           enclosing constructor owns its creation.
    - **`pub enum`**: Every variant field is unconditionally `pub`, so a private witness
      type fails with `E0446`. Instead, use a **`pub` opaque witness struct** with a
      private inner field (`pub struct FooWitness { _private_inner: () }`) and a
      `pub(in crate::<path>) const fn new() -> Self` constructor (`ExecEnv`). This seals
      construction everywhere outside the module (intra-crate and cross-crate) while
      keeping exhaustive `match` without `_ =>`. See
      [Zero-Sized Witness Tokens & Encapsulation Tiers in `patterns.md`](patterns.md#zero-sized-witness-tokens--encapsulation-tiers).
    - **Tag every witness with `// XMARK: Witness ...`**: Place the standardized marker
      directly above the witness definition's rustdoc block (separated by a blank line) so
      all witness patterns stay greppable across the workspace via `rg "XMARK: Witness"`:
        - Struct construction: `// XMARK: Witness token to prevent direct creation of struct bypassing the constructor.`
        - Enum construction: `// XMARK: Witness token to prevent direct creation of enum bypassing the constructor.`
        - Method-access proof (e.g., `ModalGuardToken`): `// XMARK: Witness token (compile-time proof) to restrict access to a pub method.`
        - Const-eval validation (e.g., `upgrade_journey!`): `// XMARK: Witness via const expression for compile-time validation.`
- Design enums and structs so invalid combinations cannot be constructed
- Move validation from runtime to compile time where possible
- See `check-bounds-safety` skill for exemplary patterns

### 4. Abstractions Must Earn Their Keep

An abstraction should reduce cognitive load, not add to it.

**Guidelines:**

- If understanding the abstraction requires more effort than the concrete code, don't
  abstract
- Good abstractions match mental models developers already have
- Three similar lines of code is often better than a premature abstraction
- Abstractions should hide complexity, not just move it

### 5. High-Fidelity Error Handling

Treat errors as a user interface (UI) for developers. Public-facing errors must provide
actionable information.

**Guidelines:**

- **Standardize on `thiserror` and `miette` (No Manual Boilerplate)**: All custom error
  types (enums/structs) **must** derive both `thiserror::Error` and `miette::Diagnostic`
  (`#[derive(Debug, thiserror::Error, miette::Diagnostic)]`). **Never** manually implement
  `std::fmt::Display` or `std::error::Error` for custom error types; always use
  `#[error("...")]` attributes instead.
- **Prefer Explicit `#[source]` / `#[error(transparent)]` Over Implicit `#[from]` (and
  Never Synthesize `io::Error` Nesting Dolls)**: Keep the two axes separate —
  **formatting/flattening** vs. **implicit `?` conversion**:
    - **`#[error("...")]` + `#[source]`**: Use when adding new domain context around a
      raw upstream error (`std::io::Error`, `reqwest::Error`).
    - **`#[error(transparent)]` + `#[diagnostic(transparent)]`**: Because Rust has no
      anonymous union types (`Result<T, A | B>`), a wrapper enum is often just a named
      sum type combining already self-explanatory domain errors (`TempDirSubdirError` =
      `TempDirChildPathError | TempDirError`). Marking those variants transparent tells
      `thiserror` and `miette` to render them like a flat union without inventing a
      redundant outer message or extra `╰─▶` hop.
    - **Zero `#[from]`**: Regardless of whether a variant uses `#[source]` or
      `#[error(transparent)]`, construct variants explicitly at call sites via
      `.map_err(...)` instead of `#[from]` so bare `?` never hides implicit conversions
      or collides on shared upstream types.
    - **Never synthesize `std::io::Error::new(ErrorKind::InvalidInput, domain_err)`** to
      shoehorn a typed domain error into an I/O variant. See
      [Explicit `#[source]` & Transparent Delegation in `patterns.md`](patterns.md#explicit-source-over-implicit-from).
- **Choose Error Type Shape by Failure-Mode Cardinality (Struct vs. Enum)**: Both error
  structs and error enums derive `#[derive(Debug, thiserror::Error, miette::Diagnostic)]`.
  Pick the shape based on how many distinct failure modes exist (never write a 1-variant
  enum):
    - **Unit struct** (`pub struct MdParseError;`): 1 failure mode, no payload or upstream
      source.
    - **Newtype / field struct**
      (`pub struct HttpClientError(#[source] pub reqwest::Error);`,
      `pub struct InvalidHexColorError { pub input: String }`): 1 failure mode carrying an
      upstream error or context fields; avoids redundant single-variant naming, enables
      `miette::Diagnostic` across the orphan rule, and decouples public APIs from foreign
      error types.
    - **Enum** (`pub enum DownloadFileError { ... }`): 2+ distinct failure modes that
      callers may match on or diagnose separately. See
      [Error Struct vs. Error Enum in `patterns.md`](patterns.md#error-struct-vs-error-enum-when-to-use-each).
- **Library vs. Application Error Boundaries (Never Return `miette::Result` Outside `main`
  & `dyn` Plugin Traits)**: Library crates (`r3bl_tui`) and application library modules
  (`cmdr/src/*`, `build-infra/src/*`, `rust-analyzer-mcp-server/src/*`) **must** return
  concrete typed errors (`Result<T, MyError>`) that derive
  `#[derive(Debug, thiserror::Error, miette::Diagnostic)]`, wrapping upstream errors via
  `#[source]`. Reserve `miette::Result<T>` (`miette::Report`) strictly for binary process
  entry points (`src/bin/*.rs` / `main.rs`, `examples/`, and `#[test]` functions) where
  errors are rendered on exit, and for `dyn`-compatible heterogeneous plugin traits
  (`App`, `Component`, `SurfaceRender`) whose per-frame errors are caught and logged by
  the event loop. Because `miette::Report` implements `From<E: miette::Diagnostic>`, typed
  errors convert automatically via bare `?` inside `main()`.
- **4-Tier Semantic Naming Convention (`Error` / `Result` / `Outcome` / `Report`)**: Never
  conflate error types, `Result` aliases, programmatic execution outcomes, and
  human-facing presentation reports under overlapping `*Result` names. See
  [4-Tier Outcome & Error Naming in `patterns.md`](patterns.md#4-tier-outcome--error-naming-error--result--outcome--report):
    - **`*Error`**: Typed, matchable failure enum/struct
      (`#[derive(Debug, thiserror::Error, miette::Diagnostic)]`) returned in `Err(...)`
      for programmatic handling (e.g., `CommandRunError`, `HttpClientError`,
      `RawModeError`).
    - **`*Result`**: Strictly `std::result::Result<T, E>` or a thin type alias for it
      (`miette::Result<T>`, `FsOpResult<T>`). Never name a non-`Result` struct or
      multi-state enum `*Result`.
    - **`*Outcome`**: Structured, unformatted domain data produced by an operation that
      ran, intended for programmatic inspection or `match` branching (e.g.,
      `ProcessExecutionOutcome`, `CommandRunOutcome<T>`, `StartOutcome`).
    - **`*Report`**: Human- or operator-facing presentation payload meant to be rendered
      or logged at the CLI/UI boundary, not branched on by business logic (e.g.,
      `CommandRunReport<T>`, `miette::Report`).
- **Prefix Fallible Functions & Methods with `try_`**: Name fallible free functions and
  inherent methods that return `Result<T, E>` (or a `Future` / wrapper whose output is
  `Result<T, E>`) with a `try_` prefix (e.g., `try_from_seed_file`,
  `try_parse_seed_content`, `try_run_cargo_fmt`, `try_get_workspace_root`, `try_choose`,
  `DirectToAnsiInputDevice::try_new`). This makes fallibility immediately visible at every
  call site and distinguishes fallible operations from infallible ones without inspecting
  signatures. See
  [Fallible Function Naming (`try_` Prefix) in `patterns.md`](patterns.md#fallible-function-naming-try_-prefix).
    - **Exceptions (do NOT add `try_`)**: `fn main`, `#[test]` / `#[tokio::test]`
      functions, trait methods (std/third-party or established workspace traits like
      `App`, `Component`, `Run`), and unconditional `Err(...)` constructors
      (`LayoutError::new_error_result*`).
- **Derive Enum Deserialization via `#[serde(rename_all = "...")]` Instead of Custom Error
  Boilerplate**: When deserializing fixed-variant enums (e.g., `"open-source"` /
  `"closed-source"`), use `#[derive(Deserialize)]` with
  `#[serde(rename_all = "kebab-case")]` (or `"snake_case"`, `"lowercase"`, etc.) so
  `serde` automatically generates both the parser and the error message
  (`unknown variant ..., expected ...`). **Never** use `#[serde(try_from = "String")]` on
  unit enums or write manual `FromStr` / `TryFrom<&str>` / `TryFrom<String>` + custom
  error boilerplate just to deserialize an enum. Reserve `#[serde(try_from = "String")]`
  strictly for composite structs (such as `CrateVersion { major, minor, patch }`) that
  decompose a string into multiple fields.
- **Actionable Metadata**: Use `#[diagnostic(help(...))]` to provide hints on how to
  resolve the error.
- **Searchable Codes**: Use `#[diagnostic(code(...))]` to provide unique identifiers for
  errors, facilitating documentation and search.
- **Preserve Context**: Avoid "lossy" error conversions (like turning a rich
  `miette::Report` into a plain string). Use transparent delegation or dedicated variants
  to preserve the full error chain.

### 6. Modern Rust Patterns: ADT Const Params

Use Enums with Const Generics (Algebraic Data Type Const Params) to control behavior
without runtime overhead or boilerplate. This pattern is enabled by the
[`adt_const_params`](tui/src/lib.rs) feature flag.

**When to Apply:**

- Proactively apply this pattern when writing **new code** or **refactoring existing
  code** that requires choosing between a closed set of behaviors or strategies at
  compile-time.

**Guidelines:**

- **Zero-Cost Behavior**: Prefer `const POLICY: MyEnum` over runtime fields. This allows
  the compiler to prune dead code and branches at compile-time (monomorphization).
  Example: [`ScopedMutex`](tui/src/core/common/scoped_mutex/scoped_mutex_public_api.rs).
- **Reduce Boilerplate**: Prefer `const` Enums over the Trait-based Strategy pattern. This
  centralizes logic and eliminates the need for multiple marker structs and trait
  implementations.
- **Type-Level Identity**: Use this pattern when you want different behaviors to result in
  different types, enabling compile-time enforcement of safety rules.

### 7. Strict Encapsulation & Testing Hygiene

Maintain strict encapsulation boundaries in production code and do not leak internal state
merely for the convenience of tests.

**Guidelines:**

- **No `pub` for tests**: Never make a field or method `pub` or `pub(crate)` if its only
  external caller is a test.
- **Test-Only Accessors**: Keep production fields strictly scoped (private or
  `pub(in crate::...)`). If tests need to inspect or manipulate internal state, provide
  explicit accessor methods annotated with `#[cfg(test)]` (e.g.,
  `pub(crate) fn internal_state_for_testing(&self)`). This cleanly compiles the escape
  hatch out of the production binary.

## Supporting Files

- `patterns.md` - Detailed patterns with good/bad examples

## Related Skills

- `check-bounds-safety` - Type-safe Index/Length patterns (exemplar of principle #3)
- `organize-modules` - Module organization for encapsulation (supports principle #1)
- `write_documentation` - Inverted pyramid documentation (supports principle #2)
- `concurrency-safety` - Thread safety, Chain of Custody, and Loud Lock Releases
- `design-cli-args` - Domain-vs-`clap` boundary separation, long-only flags, and `CLI*`
  naming
