# Design Philosophy Patterns

## Cognitive Load Patterns

### Bad: Too Many Concepts at Once

```rust
fn process(data: &[u8], offset: usize, len: usize, flags: u32, mode: u8) -> Result<Vec<u8>, Error>
```

### Good: Group Related Concepts

```rust
fn process(input: InputBuffer, options: ProcessOptions) -> Result<OutputBuffer, ProcessError>
```

### Naming `Option` and `Result` Values

Prefix `Option<T>` locals, struct fields, and parameters with `maybe_`, and `Result<T, E>`
locals and parameters with `res_`. Drop the prefix once unwrapped so the inner value gets
the clean domain name.

#### Bad: Ambiguous Wrapper Names

```rust
pub struct Panel {
    pub style: Option<TuiStyle>,
}

fn render(max_height: Option<ChUnit>, panel: &Panel) -> miette::Result<()> {
    let bytes = serialize(panel);
    let inner = bytes?;

    if let Some(s) = panel.style {
        apply_style(s, max_height, &inner);
    }
    Ok(())
}
```

#### Good: Self-Documenting `maybe_` / `res_` Prefixes

```rust
pub struct Panel {
    pub maybe_style: Option<TuiStyle>,
}

fn render(maybe_max_height: Option<ChUnit>, panel: &Panel) -> miette::Result<()> {
    let res_bytes = serialize(panel);
    let bytes = res_bytes?;

    if let Some(style) = panel.maybe_style {
        apply_style(style, maybe_max_height, &bytes);
    }
    Ok(())
}
```

### Naming `impl Into<T>` Parameters (`arg_` Prefix)

Prefix function and method parameters that accept `impl Into<T>` (and `impl AsRef<T>` when
converted or bound inside the function body) with `arg_`. Drop the `arg_` prefix once
converted via `.into()` (or `.as_ref()`) so the concrete domain value gets the clean name
without shadowing.

#### Bad: Shadowing or Unclear Conversion Parameters

```rust
pub fn try_new(config: impl Into<HermeticExecContextConfig>) -> Result<Self, Error> {
    let config = config.into(); // Shadows parameter name
    // ...
}

pub fn set(&mut self, key: impl Into<String>, val: impl Into<String>) {
    // Forces `.into()` calls inline across every branch or shadows `key`/`val`.
    self.map.insert(key.into(), val.into());
}
```

#### Good: Self-Documenting `arg_` Prefix Dropped on Conversion

```rust
pub fn try_new(
    arg_config: impl Into<HermeticExecContextConfig>,
) -> Result<Self, HermeticExecContextError> {
    let HermeticExecContextConfig {
        env_policy,
        path_policy,
    } = arg_config.into();
    // ...
}

pub fn set(&mut self, arg_key: impl Into<String>, arg_val: impl Into<String>) {
    let key = arg_key.into();
    let val = arg_val.into();
    // Use `key` and `val` cleanly below.
}
```

> **Note:** Simple passthrough parameters like `rel_path: impl AsRef<Path>` or
> `program: impl AsRef<OsStr>` that are forwarded straight to `std` APIs (`Path::join`,
> `Command::new`) without binding a converted local do not need `arg_`.

---

## Progressive Disclosure Patterns

### Bad: Everything Exposed

```rust
pub struct Parser {
    pub buffer: Vec<u8>,
    pub position: usize,
    pub state: ParserState,
    pub error_recovery_mode: bool,
    // ... 10 more fields
}
```

### Good: Minimal Public Surface

```rust
pub struct Parser { /* private fields */ }

impl Parser {
    pub fn new() -> Self { ... }
    pub fn parse(&mut self, input: &str) -> Result<Ast, ParseError> { ... }
    // Advanced users can access more:
    pub fn with_options(options: ParserOptions) -> Self { ... }
}
```

### Elegant Constructor DSL

When a constructor accepts a small set of distinct option or policy types (typically 2-4
fields of different types), use the **Elegant Constructor DSL** so callers can pass `()`
for defaults, a single option type to override one field, or combine options with `+` /
`+=` without builder-chain boilerplate.

- **Use when:** Each config field has a distinct type (e.g., `EnvPolicy` + `PathPolicy`,
  `FileExtensionToken` + `FilePathToken`) and callers commonly pass defaults or tweak 1-2
  fields.
- **Avoid when:** Multiple fields share the same type (making `From` / `+` ambiguous) or
  there are many optional parameters (prefer a plain config struct or builder).

#### Canonical Structure

```rust
pub struct MyConfig {
    pub env_policy: EnvPolicy,
    pub path_policy: PathPolicy,
}

impl MyType {
    pub fn try_new(arg_config: impl Into<MyConfig>) -> Result<Self, MyError> {
        let MyConfig { env_policy, path_policy } = arg_config.into();
        // ...
    }
}

// XMARK: Elegant Constructor DSL.

/// Implements the `+`-only Elegant Constructor DSL for [`MyConfig`].
mod impl_elegant_constructor_dsl_pattern {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    impl From<()> for MyConfig {
        fn from((): ()) -> Self {
            Self {
                env_policy: EnvPolicy::Hermetic,
                path_policy: PathPolicy::BinDirOnly,
            }
        }
    }

    impl From<EnvPolicy> for MyConfig {
        fn from(env_policy: EnvPolicy) -> Self {
            Self { env_policy, ..Self::from(()) }
        }
    }

    impl From<PathPolicy> for MyConfig {
        fn from(path_policy: PathPolicy) -> Self {
            Self { path_policy, ..Self::from(()) }
        }
    }

    impl Add<PathPolicy> for EnvPolicy { /* ... */ }
    impl Add<EnvPolicy> for PathPolicy { /* ... */ }
    impl Add<EnvPolicy> for MyConfig { /* ... */ }
    impl Add<PathPolicy> for MyConfig { /* ... */ }
    impl AddAssign<EnvPolicy> for MyConfig { /* ... */ }
    impl AddAssign<PathPolicy> for MyConfig { /* ... */ }
}
```

**Reference implementations in this repo:**
- `tui/src/core/script/hermetic_exec_context/config.rs`
- `tui/src/core/pty/pty_session/config.rs`
- `tui/src/tui/editor/editor_buffer/buffer_config_struct.rs`
- `tui/src/core/log/log_public_api.rs`
- `tui/src/core/common/telemetry.rs`
- `tui/src/core/tui_style/tui_style_attribs.rs`

### Type-Centric Co-location (Associated Functions over Floating Functions)

#### Bad: Free-Floating Helper Functions for Domain Types

Floating functions clutter the module namespace, complicate barrel re-exports, and hide
lifecycle operations from IDE autocomplete.

```rust
pub enum CsiBufferKind<'a> {
    SingleChar(u8),
    Parameterized(&'a [u8]),
    Invalid,
}

// Floating classifier in the module namespace:
pub fn classify_csi_buffer(buffer: &[u8]) -> CsiBufferKind<'_> { ... }

// Floating decoder for an internal shape:
fn decode_csi_event(params: &[u16], final_byte: u8) -> Option<VT100InputEventIR> { ... }
```

#### Good: Associated Functions & Methods on Domain Types

Co-locating classification, construction, and decoding directly with the types
encapsulates behavior, cleans up module exports, and enables IDE discoverability via
`Type::` or `instance.`.

```rust
pub enum CsiBufferKind<'a> {
    SingleChar(u8),
    Parameterized(&'a [u8]),
    Invalid,
}

impl<'a> CsiBufferKind<'a> {
    // Associated constructor / classifier:
    #[must_use]
    pub fn classify(buffer: &'a [u8]) -> Self { ... }
}

impl CsiParamShape {
    // Associated classifier:
    #[must_use]
    fn classify(params: &[u16], final_byte: u8) -> Self { ... }

    // Associated decoder:
    #[must_use]
    fn decode(self, final_byte: u8) -> Option<VT100InputEventIR> { ... }
}
```

#### When to Keep Floating

Reserve floating functions for top-level pipeline coordinators (orchestrators) that return
generic envelopes or cross-cutting intermediate representations, or functions returning
standard library / primitive types:

```rust
// GOOD as floating: Top-level entry point coordinating multiple parsers into generic IR:
pub fn parse_keyboard_sequence(buffer: &[u8]) -> Option<ParsedInputEventIR> {
    if let Some(event) = csi_u::parse_csi_u_sequence(buffer) {
        return Some(event);
    }
    match CsiBufferKind::classify(buffer) { ... }
}

// GOOD as floating: Primitive or standard library return type (orphan rule):
pub fn strip_csi_numeric_prefix(chunk: &[u8]) -> Option<&[u8]> { ... }
```

---

## Make Illegal States Unrepresentable

### Bad: Runtime Validation

```rust
struct Range {
    start: usize,
    end: usize,  // Must be >= start, but not enforced!
}

fn validate_range(r: &Range) -> bool {
    r.end >= r.start
}
```

### Good: Compile-Time Guarantee

```rust
struct Range {
    start: usize,
    length: usize,  // Cannot be negative, end is always start + length
}

impl Range {
    fn end(&self) -> usize { self.start + self.length }
}
```

### Bad: Stringly Typed

```rust
fn set_color(color: &str) { ... }  // "red"? "RED"? "#ff0000"? "rgb(255,0,0)"?
```

### Good: Type-Safe

```rust
enum Color { Red, Green, Blue, Rgb(u8, u8, u8) }
fn set_color(color: Color) { ... }
```

### Bad: Boolean Soup / Boolean Blindness

```rust
// Unclear what true/false means at call sites and obscures actual domain behavior
pub fn is_file_extension_default(&self) -> bool { ... }

if buffer.is_file_extension_default() {
    render_r3bl();
} else {
    render_syntect();
}
```

### Good: Self-Documenting Domain Enums

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxHighlightPipeline<'a> {
    /// R3BL custom Markdown parser & AST renderer
    R3BLMarkdown,
    /// Syntect syntax highlighter with language extension
    Syntect(&'a str),
    /// Plain text rendering without syntax highlighting
    PlainText,
}

match buffer.get_syntax_highlight_pipeline() {
    SyntaxHighlightPipeline::R3BLMarkdown => render_r3bl(),
    SyntaxHighlightPipeline::Syntect(ext) => render_syntect(ext),
    SyntaxHighlightPipeline::PlainText => render_plain_text(),
}
```

### Mutator Returns: `Option<T>` vs `Option<()>` vs Domain Enums

```rust
// ❌ Bad: Boolean blindness on mutator returns
pub fn delete_at_col(&mut self, row: CRow, col: CCol) -> bool;
pub fn format_table_node(node: &mut DocNode) -> bool;

// ℹ️ Note: &mut self mutators that delete text CANNOT return borrowed slices (&str)
// or metadata offsets (DocSeg) because the borrow checker forbids returning a &str
// borrowing from self across a &mut self mutation, and deleted bytes no longer exist.
// Returning deleted text payload unavoidably requires an owned Option<String> allocation.

// ✅ Good: Option<T> when payload is removed and genuinely consumed by callers
pub fn remove_line(&mut self, row: CRow) -> Option<LineMetadata>;

// ✅ Good: Zero-allocation Option<()> ONLY when callers short-circuit/chain with `?`
pub fn delete_at_col(&mut self, row: CRow, col: CCol) -> Option<()>;

// Caller usage (chaining with `?` or early return):
buffer.delete_at_col(row, col)?;

// ❌ Bad (Anti-Pattern): Returning Option<()> when callers do NOT chain with `?`
// An unchanged CST node is not a failure (`None`), and sequential formatting passes
// must not short-circuit!
pub fn format_table_node(node: &mut DocNode) -> Option<()>;

// ✅ Good: Domain Enum when callers do NOT chain with `?`
// Do NOT add `.is_modified() -> bool` helpers on domain enums; compare directly!
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatStatus {
    Modified,
    Unchanged,
}

pub fn format_table_node(node: &mut DocNode) -> FormatStatus;

if format_table_node(node) == FormatStatus::Modified {
    // Handle modification explicitly
}
```

### When `bool` Is Acceptable (`std` & Third-Party Compatibility Only)

Raw `bool` is prohibited in domain logic and is only permitted at `std`, `clippy`, or
third-party macro boundaries:

```rust
// ✅ Acceptable: std collection convention (paired with `len()`, required by clippy::len_without_is_empty)
pub fn is_empty(&self) -> bool { self.len() == 0 }

// ✅ Acceptable: std iterator adaptor closures (`filter`, `any`, `all`, `retain`)
items.retain(|item| item.status == FormatStatus::Modified);

// ✅ Acceptable: Third-party derive macro contracts (e.g. clap CLI flags)
#[derive(clap::Parser)]
pub struct CLIArg {
    #[arg(long)]
    pub verbose: bool,
}
```

### Zero-Sized Witness Tokens & Encapsulation Tiers

#### 1. 3-Way Field & Constructor Encapsulation Matrix

Choose between plain `pub` fields, `pub` fields + `_witness`, and private fields based on
**whether invariants exist only at construction time or throughout the value's lifetime**:

| Tier                                              | Invariant Scope                                                                                                                                                        | Field Visibility                                                    | Why                                                                                                                                                                 | Codebase Examples                                                                                                 |
| :------------------------------------------------ | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :------------------------------------------------------------------ | :------------------------------------------------------------------------------------------------------------------------------------------------------------------ | :---------------------------------------------------------------------------------------------------------------- |
| **1. Pure Data / Config**                         | Every combination of field values is valid                                                                                                                             | All fields `pub`, **no** `_witness`                                 | Zero boilerplate; direct construction is completely safe                                                                                                            | `HermeticExecContextEnvConfig`, `CrateVersion`, `FormatOptions`, `VPPos`                                          |
| **2. Construction-Time Invariant / Side Effects** | `new` / `try_new` / builder establishes side effects, singleton claims, channel pairing, RAII setup, or caches; post-construction field access/split-borrowing is safe | Data fields `pub` + `_witness`                                      | Preserves `tokio::select!` split-borrowing, macro field access (`$rla.shared_writer`), and zero-getter ergonomics while making unvalidated literals a compile error | `HermeticExecContext`, `ExecEnv`, `PtySession`, `ReadlineAsyncContext`, `DirectToAnsiInputDevice`, `RawModeGuard` |
| **3. Ongoing Mutation Invariant**                 | Mutating `x.field = bad` _after_ construction would corrupt a value invariant or destructive `Drop`                                                                    | **Private** fields + `Deref` / methods (**not** `pub` + `_witness`) | `_witness` only blocks construction; `pub` fields can still be overwritten on a `mut` binding                                                                       | `EndpointUrl`, `TermRowDelta`, `TempDir` (`Drop` runs `remove_dir_all`), `TempDirChildPath`                       |

#### 2. Witness Shapes (`pub struct`, Sibling Builder, Unit RAII Guard, `pub enum`)

When Tier 2 applies, a zero-sized witness token seals construction at compile time with
zero runtime overhead (and unlike `#[non_exhaustive]`, enforces the seal **intra-crate**
as well as cross-crate):

| Target Shape                                      | Witness Definition                                                                                                     | Why                                                                                                                                                                                                                                                                                                                             | Codebase Example                                                                                               |
| :------------------------------------------------ | :--------------------------------------------------------------------------------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | :------------------------------------------------------------------------------------------------------------- |
| **`pub struct` (same-file constructor)**          | Private field `_witness: Witness` + private `struct Witness;`                                                          | Private struct fields are invisible outside the defining file; no extra `pub` type leaks into the API                                                                                                                                                                                                                           | `HermeticExecContext` (`tui/src/core/script/hermetic_exec_context/context.rs`)                                 |
| **`pub struct` (sibling-module builder/factory)** | `pub(in crate::<parent>) _witness: Witness` + `pub(in crate::<parent>) struct Witness;` (never `pub(super)`) | Lets a sibling factory construct the struct while spelling out the exact allowed module boundary and sealing construction everywhere outside it | `GlobalLogFileGuard`, `UpgradeJourney` typestates |
| **Zero-field RAII guard (`Drop` side effects)**   | Private field `_witness: Witness` + private `struct Witness;` (never `pub struct Guard;`)                              | Bare `pub struct Guard;` is also a public value constructor, letting any caller write `drop(Guard)` to trigger teardown without calling `try_new()`                                                                                                                                                                             | `RawModeGuard`, `GlobalLogFileGuard`                                                                           |
| **`pub enum`**                                    | Variant field `_witness: FooWitness` + `pub struct FooWitness { _private_inner: () }` with `pub(in crate::<parent>) const fn new()` | Every field of a `pub enum` variant is implicitly `pub`, so a private witness type triggers `E0446`; a `pub` opaque struct with a private inner field satisfies `E0446`, blocks construction everywhere outside the module (both intra-crate and cross-crate), and preserves exhaustive variant matching (no `_ =>` arm needed) | `ExecEnv` / `ExecEnvWitness` (`tui/src/core/script/hermetic_exec_context/config.rs`), `RemoteVersionCheckGate` |

> **Standardized `XMARK: Witness` prefix:** Tag every witness definition directly above
> its rustdoc block (separated by a blank line) so `rg "XMARK: Witness"` finds every
> witness pattern across the workspace:
> - Struct construction: `// XMARK: Witness token to prevent direct creation of struct bypassing the constructor.`
> - Enum construction: `// XMARK: Witness token to prevent direct creation of enum bypassing the constructor.`
> - Method-access proof (e.g., `ModalGuardToken`): `// XMARK: Witness token (compile-time proof) to restrict access to a pub method.`
> - Const-eval validation (e.g., `upgrade_journey!`): `// XMARK: Witness via const expression for compile-time validation.`

#### Bad: Prose Warnings, Bare Unit RAII Guards, Derived `Default` Bypass, & Exposed `Drop` Paths

```rust
// ❌ Bad: Prose "do not construct" comment with all `pub` fields and `#[derive(Default)]`.
// Callers can still write `DialogEngine { .. }` AND `DialogEngine::default()` bypasses `new()`!
/// Please do not construct this struct directly, and use [new] instead.
#[derive(Default, Debug)]
pub struct DialogEngine {
    pub color_wheel: ColorWheel,
    pub editor_engine: EditorEngine,
}

// ❌ Bad: Bare public unit struct for an RAII guard!
// `drop(RawModeGuard);` compiles anywhere and disables raw mode without `try_new()`!
pub struct RawModeGuard;
impl Drop for RawModeGuard {
    fn drop(&mut self) { drop(try_disable_raw_mode()); }
}

// ❌ Bad: `pub inner` on a destructive `Drop` type (even with `_witness`, `td.inner = bad`
// would redirect `remove_dir_all`!). Keep `inner` private + `impl Deref<Target = PathBuf>`.
pub struct TempDir {
    pub inner: PathBuf,
}
```

#### Good: Compile-Time Witness Seals & Proper Tier Selection

```rust
// ✅ Good (`pub struct` + split-borrowing/ergonomics): Private witness field prevents
// direct construction outside `try_start_async` while keeping data fields `pub` for
// direct access, macros, and `tokio::select!` split-borrowing.
#[derive(Debug)]
pub struct AsyncPtySession {
    pub tx_input_event: mpsc::Sender<PtyInputEvent>,
    pub rx_output_event: mpsc::Receiver<PtyOutputEvent>,
    _witness: Witness,
}

// XMARK: Witness token to prevent direct creation of struct bypassing the constructor.

#[derive(Debug)]
struct Witness;

// ✅ Good (custom `Default` on a sealed struct): Delegate `Default` to `Self::new(...)`
// instead of `#[derive(Default)]` so initialization invariants always run.
// - Keep `impl Default` whenever the type has an infallible zero-arg `pub fn new() -> Self`
//   (satisfies `clippy::new_without_default` without `#[allow]` suppressions) or has real
//   `Default` callers (e.g., `EditorEngine`).
// - Omit `Default` on fallible singletons (e.g., `DirectToAnsiInputDevice::try_new()`) and
//   on parameterized or builder-only types (`DialogEngine`, `Lolcat`, `Prompt`) with zero
//   `Default` callers.
// - Never use `..Default::default()` solely to populate a `PhantomData` field (initialize
//   `_phantom: std::marker::PhantomData` directly to avoid hidden throwaway allocations).
impl Default for EditorEngine {
    fn default() -> Self { Self::new(EditorEngineConfig::default()) }
}

// ✅ Good (Zero-field RAII guard + "why" rustdoc on sealed constructor): `_witness`
// prevents `drop(GlobalLogFileGuard)` forgery, and the constructor doc explains the
// Drop side effect, why external creation is restricted, and what callers should hold.
#[derive(Debug)]
pub struct GlobalLogFileGuard {
    _witness: Witness,
}

impl GlobalLogFileGuard {
    /// Creates a [`GlobalLogFileGuard`], restricted to [`crate::core::log`].
    ///
    /// Dropping a [`GlobalLogFileGuard`] flushes buffered logs and permanently shuts
    /// down the process-wide background log writer thread. Restricting creation to the
    /// `log` module prevents external code from accidentally triggering that teardown;
    /// typically `main()` (via the guard returned by [`try_initialize_logging_global`])
    /// controls when the log file is flushed and closed.
    pub(in crate::core::log) const fn new() -> Self { Self { _witness: Witness } }
}

// ✅ Good (Zero-field RAII guard with public fallible constructor): `_witness` prevents
// `drop(RawModeGuard)` forgery; callers can ONLY obtain a guard via `RawModeGuard::try_new()`.
#[derive(Debug)]
pub struct RawModeGuard {
    _witness: Witness,
}

// ✅ Good (Constructorless RAII helper struct): Even though `shared_state` is `pub`,
// `_witness` blocks direct construction outside `SubscriberGuard::new`, and the struct
// rustdoc explains WHY in plain English.
/// Even though `shared_state` is `pub`, callers cannot construct this struct directly:
/// - A private `_witness` field ensures only [`SubscriberGuard::new`] can create it.
/// - Without it, external code could build and drop a standalone `InterruptOnDrop`,
///   interrupting a live worker thread even though no [`SubscriberGuard`] was dropped.
pub struct InterruptOnDrop<W: RRTWorker> {
    pub shared_state: Arc<ThreadLifecycleMonitor<W>>,
    _witness: Witness,
}

// ✅ Good (`pub enum`): Public opaque witness with a private inner field seals variant
// construction both intra-crate and cross-crate while keeping exhaustive `match`.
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

// XMARK: Witness token to prevent direct creation of enum bypassing the constructor.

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

> **Note:** If you only need to block _external_ crates from constructing enum variants
> (and intra-crate construction is acceptable), `#[non_exhaustive]` on individual variants
> is a lighter alternative with no extra `pub` witness type.

---

## Encapsulation & Testing Hygiene

### Bad: Breaking Encapsulation for Tests

Making fields or methods overly public (`pub` or `pub(crate)`) simply so they can be
accessed in test code leaks internal state and breaks the encapsulation boundary for
production code.

```rust
pub struct Connection {
    // ❌ Bad: Made pub(crate) just so tests can inspect or manipulate it
    pub(crate) internal_state: State,
}
```

### Good: Test-Only Accessors (`#[cfg(test)]`)

Keep fields strictly scoped (e.g. private or `pub(in crate::my_module)`) for production
code, and provide dedicated accessor methods annotated with `#[cfg(test)]`. This ensures
the escape hatch is compiled completely out of the production binary while allowing tests
to observe or manipulate internal state. Name these methods with a `_for_testing` suffix
to make their intent explicit.

```rust
pub struct Connection {
    // ✅ Good: Strictly encapsulated in production
    internal_state: State,
}

impl Connection {
    // ✅ Good: Explicit test-only escape hatch
    #[cfg(test)]
    pub(crate) fn state_for_testing(&self) -> &State {
        &self.internal_state
    }
}
```

---

## Abstraction Patterns

### Bad: Abstraction Adds Complexity

```rust
trait Strategy { fn execute(); }
struct Fast;
impl Strategy for Fast { fn execute() { /* ... */ } }
struct Safe;
impl Strategy for Safe { fn execute() { /* ... */ } }

struct Processor<S: Strategy> { _marker: PhantomData<S> }
```

### Good: Concrete Until Proven Otherwise

```rust
fn process_input(input: &str) -> Result<Output, ProcessError> { ... }
// Abstract only when you have 2+ concrete use cases
```

## Type-Safe Error Handling

### Bad: Stringly-Typed Errors (No type information)

```rust
fn process() -> Result<(), String> {
    Err("Something went wrong".to_string())
}
```

### Bad: Manual `Display` and `std::error::Error` Boilerplate

Never manually implement `std::fmt::Display` or `std::error::Error` for custom error enums
or structs. Doing so generates unnecessary boilerplate and invites low-value unit tests
just to exercise the formatting match arms.

```rust
// ❌ Bad: Manual Display and Error trait implementations
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionParseErrorKind {
    WrongSegmentCount,
    InvalidMajor,
}

impl std::fmt::Display for VersionParseErrorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongSegmentCount => f.write_str("Invalid semantic version"),
            Self::InvalidMajor => f.write_str("Invalid u16 major version segment"),
        }
    }
}

impl std::error::Error for VersionParseErrorKind {}
```

### Good: Custom Error Enums & Structs (with `thiserror::Error` and `miette::Diagnostic`)

Always derive both `thiserror::Error` and `miette::Diagnostic` on custom error enums and
structs:

```rust
// ✅ Good: Zero-boilerplate derive with thiserror::Error and miette::Diagnostic
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
pub enum VersionParseErrorKind {
    #[error("Invalid semantic version: expected 'MAJOR.MINOR.PATCH'")]
    WrongSegmentCount,
    #[error("Invalid u16 major version segment")]
    InvalidMajor,
}

// ✅ Good: Rich public-facing error with diagnostic code and help hint
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum MyError {
    #[error("Something went wrong: {0}")]
    #[diagnostic(
        code(r3bl_tui::feature::description),
        help("Provide a helpful hint to the user")
    )]
    InternalError(String),
}

fn process() -> Result<(), MyError> { ... }
```

### Bad: Returning `miette::Result` from Library Helpers

```rust
// ❌ Bad: Erases the concrete error type into `miette::Report`.
// Typed downstream callers cannot match on it or attach it via `#[source]`,
// tempting them into lossy `format!("{err:#}")` / `Other(String)` squashing.
pub fn create_http_client() -> miette::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(R3BL_USER_AGENT)
        .build()
        .into_diagnostic()
}
```

### Good: Typed Wrapper Error in Libraries, `miette::Result` Only at App Boundaries

```rust
// ✅ Good: Concrete library error deriving both `thiserror::Error` and `miette::Diagnostic`.
// `#[source]` marks the field as `Error::source()` without generating an implicit `From`.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
#[error("Failed to create HTTP client")]
pub struct HttpClientError(#[source] pub reqwest::Error);

pub fn create_http_client() -> Result<reqwest::Client, HttpClientError> {
    reqwest::Client::builder()
        .user_agent(R3BL_USER_AGENT)
        .build()
        .map_err(HttpClientError)
}

// Binary entry point (`src/bin/*.rs` / `main()`): bare `?` works automatically
// because `HttpClientError` implements `miette::Diagnostic`.
fn main() -> miette::Result<()> {
    let _client = create_http_client()?;
    Ok(())
}
```

### 4-Tier Outcome & Error Naming (`Error` / `Result` / `Outcome` / `Report`)

Keep the four layers of execution and error reporting semantically distinct so callers
immediately know whether a type is meant for `?` propagation, programmatic branching, or
terminal rendering:

| Suffix         | Role                                                                                   | Intended Consumer                                             | Examples                                                          |
| :------------- | :------------------------------------------------------------------------------------- | :------------------------------------------------------------ | :---------------------------------------------------------------- |
| **`*Error`**   | Typed, matchable failure (`thiserror::Error + miette::Diagnostic`)                     | Callers matching or wrapping `Err(e)`                         | `CommandRunError`, `HttpClientError`, `RawModeError`              |
| **`*Result`**  | `std::result::Result<T, E>` (or thin alias)                                            | `?` propagation                                               | `Result<T, E>`, `miette::Result<T>`, `FsOpResult<T>`              |
| **`*Outcome`** | Structured domain data from an operation that ran (unformatted)                        | Domain logic inspecting fields or `match`ing variants         | `ProcessExecutionOutcome`, `CommandRunOutcome<T>`, `StartOutcome` |
| **`*Report`**  | Human/operator-facing presentation payload (`Display`, colors, `tracing`, diagnostics) | CLI/UI exit boundary (`println!`, logging); never branched on | `CommandRunReport<T>`, `miette::Report`                           |

#### Bad: Overloading `*Result` Across All Layers

```rust
// ❌ Bad: A Result wrapping a "Result" enum, while another "Result" is a tuple alias.
pub enum CommandOutputResult { Success(Output), NonZeroExit(Output), SpawnFailed(io::Error) }
pub type ResultAndCommand<T> = (Result<T, CommandRunError>, Command);
pub enum CommandRunResult<T> { Noop(..), Run(..), Fail(..) }

pub async fn handle_branch_new() -> CommonResult<CommandRunResult<Details>> { ... }
```

#### Good: Distinct Semantic Tiers

```rust
// ✅ Good: Each name matches its abstraction layer.
pub enum ProcessExecutionOutcome { Success(Output), NonZeroExit(Output), SpawnFailed(io::Error) }
pub struct CommandRunOutcome<T> { pub result: Result<T, CommandRunError>, pub command: TokioCommand }
pub enum CommandRunReport<T: Debug + Display> { Noop(..), Run(..), Fail(..) }

pub async fn try_handle_branch_new() -> Result<CommandRunReport<Details>, GitiBranchError> { ... }
```

### Error Struct vs. Error Enum (When to Use Each)

Both error structs and error enums derive the exact same
`#[derive(Debug, thiserror::Error, miette::Diagnostic)]` macros. Choose the shape strictly
by **how many distinct failure modes** the function or module can produce:

| Shape                                                                | Cardinality                           | When to Use                                                                                         | Codebase Examples                                                                                                                            |
| :------------------------------------------------------------------- | :------------------------------------ | :-------------------------------------------------------------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------- |
| **Unit struct** (`pub struct FooError;`)                             | 1 failure mode, no data               | Single self-explanatory failure with no extra fields or upstream error                              | `MdParseError`, `StylesheetError`, `RRTWorkerStoppedError`, `InvalidPercentageError`                                                         |
| **Newtype / field struct** (`pub struct FooError(#[source] pub E);`) | 1 failure mode, with cause or context | Single failure wrapping 1 upstream error or context field(s); avoids redundant single-variant enums | `HttpClientError(#[source] pub reqwest::Error)`, `InvalidHexColorError { pub input: String }`, `DisplaySizeTooSmallError { pub row: VPRow }` |
| **Enum** (`pub enum FooError { A(..), B(..) }`)                      | 2+ distinct failure modes             | Multiple failure categories callers may match on or diagnose differently                            | `DownloadFileError`, `CommandRunError`, `GapBufferError`, `RawModeError`, `SubscribeError<E>`                                                |

#### Bad: 1-Variant Enum (Redundant Nesting)

```rust
// ❌ Bad: Only one failure mode, yet forces callers to write `HttpClientError::BuildFailed(e)`
// and `match` on an enum with a single arm.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum HttpClientError {
    #[error("Failed to create HTTP client")]
    BuildFailed(#[source] reqwest::Error),
}
```

#### Good: Newtype Error Struct for 1 Failure Mode, Enum for 2+ Failure Modes

```rust
// ✅ Good (1 failure mode): Newtype struct wraps the single foreign error.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
#[error("Failed to create HTTP client")]
pub struct HttpClientError(#[source] pub reqwest::Error);

// ✅ Good (3 failure modes): Higher-level enum wires every wrapped error with `#[source]`
// and constructs variants explicitly at call sites via `.map_err(...)`.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum DownloadFileError {
    #[error("Failed to create HTTP client")]
    HttpClientCreateFailed(#[source] HttpClientError),

    #[error("HTTP download from '{url}' failed")]
    HttpRequestFailed {
        url: String,
        #[source]
        src_err: reqwest::Error,
    },

    #[error("Failed to write downloaded file '{}'", path.display())]
    FileIo {
        path: PathBuf,
        #[source]
        src_err: std::io::Error,
    },
}

pub async fn try_download(url: &str) -> Result<(), DownloadFileError> {
    let client = try_create_http_client()
        .map_err(DownloadFileError::HttpClientCreateFailed)?;
    let resp = client.get(url).send().await.map_err(|src_err| {
        DownloadFileError::HttpRequestFailed { url: url.to_owned(), src_err }
    })?;
    // ...
    Ok(())
}
```

#### Why Wrap a Single Third-Party Error in a Newtype Struct?

1. **Enables `miette::Diagnostic` across the orphan rule**: Foreign errors like
   `reqwest::Error` do not implement `miette::Diagnostic`, and Rust forbids implementing
   foreign traits on foreign types. A local newtype derives `miette::Diagnostic` so
   `miette::Result` callers use bare `?` with zero `.into_diagnostic()` noise.
2. **Adds domain context while preserving `Error::source()`**:
   `#[error("Failed to create HTTP client")]` says _what_ our code was doing, while
   `#[source]` keeps the inner `reqwest::Error` in the `Caused by:` chain.
3. **Separates failure domains cleanly**: Client creation (`HttpClientError`) and network
   I/O (`reqwest::Error`) are distinct types with distinct meanings, even though both
   originate from `reqwest`.
4. **Decouples your public API from dependency churn**: Callers depend on
   `HttpClientError` instead of `reqwest::Error`, allowing you to evolve it into an enum
   or swap HTTP crates later without breaking downstream signatures.

### Explicit `#[source]` Over Implicit `#[from]`

In `thiserror`, **`#[from]` is strictly `#[source]` plus an auto-generated
`impl From<Inner> for Outer`**. We **prefer `#[source]` + explicit `.map_err(...)`** and
avoid `#[from]`:

| Attribute                     | Wires `Error::source()` (`miette` cause chain)? |       Generates implicit `From<Inner>`?        | Works with extra context fields or duplicate inner types? |
| :---------------------------- | :---------------------------------------------: | :--------------------------------------------: | :-------------------------------------------------------: |
| **`#[source]` (Recommended)** |                       Yes                       | **No** (explicit `.map_err(...)` at call site) |                          **Yes**                          |
| **`#[from]` (Avoid)**         |                       Yes                       |   **Yes** (implicit conversion on bare `?`)    |                          **No**                           |

**Why we reject `#[from]` despite extra typing:**

1. **Zero hidden control flow**: At every `?` site, `.map_err(MyError::Variant)` makes the
   exact error variant visible inline without jumping to the enum definition to check
   which `From` impl fired.
2. **No ambiguity or `From` collisions**: Multiple failure modes frequently wrap the same
   upstream type (`std::io::Error`, `reqwest::Error`). `#[source]` handles 100% of cases
   uniformly instead of mixing `#[from]` on some variants and `#[source]` on others.
3. **Zero runtime or diagnostic loss**: `#[source]` produces the exact same
   `std::error::Error::source()` chain and `miette` `╰─▶` rendered stack as `#[from]`.

```rust
// ❌ Avoid: Implicit `#[from]` hides which variant `?` produces and breaks if a second
// variant also wraps `std::io::Error`.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum ConfigError {
    #[error("Failed to read config")]
    ReadFailed(#[from] std::io::Error),
}

// ✅ Good: Explicit `#[source]` + `.map_err(...)` is unambiguous at every call site and
// scales cleanly when adding more `std::io::Error` failure modes.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum ConfigError {
    #[error("Failed to read config")]
    ReadFailed(#[source] std::io::Error),
    #[error("Failed to write config")]
    WriteFailed(#[source] std::io::Error),
}

fn try_load_config(path: &Path) -> Result<String, ConfigError> {
    std::fs::read_to_string(path).map_err(ConfigError::ReadFailed)
}
```

#### Transparent Delegation (`#[error(transparent)]` + `#[diagnostic(transparent)]`) vs. `#[source]` and `#[from]`

`#[error(transparent)]` and `#[from]` control **two completely separate axes**:

- **`#[error(transparent)]` + `#[diagnostic(transparent)]` = formatting / flattening.**
  Rust has no anonymous union types (`Result<T, A | B>`). When a function can fail with
  either `TempDirChildPathError` or `TempDirError`, you introduce a small named sum-type
  enum (`TempDirSubdirError`) solely to unite them. Marking its variants transparent
  tells `thiserror` and `miette` to forward `Display`, `Error::source()`, and
  `Diagnostic` directly to the inner error — rendering like a flat union `A | B` without
  inventing a redundant outer wrapper message or extra `╰─▶` hop, while keeping the
  variants programmatically matchable.
- **`#[from]` = implicit `?` conversion.** It auto-generates `impl From<Inner> for Outer`
  so bare `?` converts silently. Because these axes are independent, we combine
  `#[error(transparent)]` + `#[diagnostic(transparent)]` **without** `#[from]`, pairing
  it with explicit 1-line `.map_err(OuterError::Variant)?` at every call site.

When to use which:

- **`#[error("...")]` + `#[source]`**: Use when adding genuinely new domain context
  around a generic upstream error (`"Failed to read config"` wrapping `std::io::Error`).
- **`#[error(transparent)]` + `#[diagnostic(transparent)]`**: Use when uniting or
  forwarding self-explanatory typed domain errors (`TempDirError`,
  `TempDirChildPathError`, `HttpClientError`) without duplicating prose.
- **Never synthesize `std::io::Error::new(...)` nesting dolls**: Do not box a typed
  domain error inside `std::io::Error::new(ErrorKind::InvalidInput, err)` just to reuse an
  existing I/O variant. Add a transparent variant (or a small 2-variant sum-type enum like
  `TempDirSubdirError`) instead.

```rust
// ❌ Avoid: Russian-nesting-doll synthetic `io::Error` wrapping a typed domain error.
let target = dir.try_join(name).map_err(|err| UpgradeError::FileIo {
    path: err.path.clone(),
    src_err: std::io::Error::new(std::io::ErrorKind::InvalidInput, err),
})?;

// ✅ Good: Transparent delegation with explicit `.map_err(...)` (zero `#[from]`).
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum UpgradeError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    TempDirCreateFailed(TempDirError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    InvalidTempDirPath(TempDirChildPathError),
}

let target = dir.try_join(name).map_err(UpgradeError::InvalidTempDirPath)?;
```

### Fallible Function Naming (`try_` Prefix)

Every fallible free function or inherent method returning `Result<T, E>` (or a `Future` /
availability wrapper resolving to `Result<T, E>`) carries a `try_` prefix so fallibility
is self-evident at every call site:

| Category                                       | Convention          | Examples                                                                                                                                                                            |
| :--------------------------------------------- | :------------------ | :---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Fallible free functions & inherent methods** | Prefix with `try_`  | `try_from_seed_file`, `try_parse_seed_content`, `try_run_cargo_fmt`, `try_get_workspace_root`, `try_enable_raw_mode`, `DirectToAnsiInputDevice::try_new`, `try_choose`              |
| **Infallible functions & constructors**        | No `try_` prefix    | `from_bytes`, `is_empty`, `to_format_options`, `Default::default`                                                                                                                   |
| **Exceptions (never add `try_`)**              | Keep canonical name | `fn main`, `#[test]` functions, trait methods (`FromStr::from_str`, `Display::fmt`, `App`, `Component`, `Run`), unconditional `Err` constructors (`LayoutError::new_error_result*`) |

```rust
// ❌ Avoid: Call sites cannot tell from the name that this constructor or helper can fail.
pub fn from_seed(terms_file: Option<&Path>) -> Result<Self, TechnicalTermDictionaryError> { ... }
pub fn get_workspace_root() -> Result<PathBuf, GetWorkspaceRootError> { ... }

// ✅ Good: `try_` signals fallibility up front and pairs cleanly with concrete typed errors.
pub fn try_from_seed_file(terms_file: Option<&Path>) -> Result<Self, TechnicalTermDictionaryError> { ... }
pub fn try_get_workspace_root() -> Result<PathBuf, GetWorkspaceRootError> { ... }
```

### Bad: Using `#[serde(try_from = "String")]` and Manual `FromStr` / `TryFrom` Error Boilerplate on Unit Enums

Never use `#[serde(try_from = "String")]` + manual `FromStr` / `TryFrom<&str>` /
`TryFrom<String>` and custom error types on simple unit enums just to deserialize string
variants like `"open-source"` or `"closed-source"`:

```rust
// ❌ Bad: 40+ lines of manual FromStr, TryFrom<&str>, TryFrom<String>, and error boilerplate
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum CrateDistribution {
    OpenSource,
    ClosedSource,
}

impl FromStr for CrateDistribution {
    type Err = String; // or a custom 1-variant error type
    fn from_str(s: &str) -> Result<Self, Self::Err> { ... }
}
impl TryFrom<&str> for CrateDistribution { ... }
impl TryFrom<String> for CrateDistribution { ... }
```

### Good: Derive Enum Deserialization & Errors Directly via `#[serde(rename_all = "...")]`

Let `serde` derive both the string deserialization and the invalid-variant error
automatically (reserving `#[serde(try_from = "String")]` strictly for composite structs
like `CrateVersion { major, minor, patch }`):

```rust
// ✅ Good: serde derives the parser and error reporting ("unknown variant ..., expected ...")
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CrateDistribution {
    OpenSource,
    ClosedSource,
}
```

### Domain Control Flow vs Standard Errors

When your architecture requires custom control flow enums (like `ControlFlowLimited`), do
not pollute your "happy path" with nested manual error mappings. Instead, isolate the
standard Rust error handling (`Result` and `?`) in a closure, and convert it at the
boundary using `From` and `.into()`.

**Bad: The Staircase of Doom**

```rust
// Forces manual unpacking and multiple return paths.
LineStateControlSignal::Line(buf) => {
    output_device.write(|term| {
        if let Err(err) = line_state.print_data(buf, term) {
            return ControlFlowLimited::ReturnError(err);
        }
        if let Err(err) = term.flush() {
            return ControlFlowLimited::ReturnError(err.into());
        }
        ControlFlowLimited::Continue
    })
}
```

**Good: The Closure Sandbox**

```rust
// 1. Implement the bridge
impl<E> From<Result<(), E>> for ControlFlowLimited<E> {
    fn from(res: Result<(), E>) -> Self {
        match res {
            Ok(_) => Self::Continue,
            Err(e) => Self::ReturnError(e),
        }
    }
}

// 2. Use `?` safely inside the closure sandbox
LineStateControlSignal::Line(buf) => {
    output_device.write(|term| {
        line_state.print_data(buf, term)?;
        term.flush()?;
        Ok(()) // Return a standard Result
    }).into()  // Bridge it to the custom ControlFlow
}
```

---

## Modern Rust: ADT Const Params

Control behavior with enums in const generics instead of traits or runtime fields. Use
this when writing **new code** or **refactoring existing code** that choose between
strategies at compile-time. This is unlocked by the
[`adt_const_params`](tui/src/lib.rs:17) feature.

### Bad: Trait-based Strategy (High Boilerplate)

```rust
trait Strategy { fn execute(); }
struct Fast;
impl Strategy for Fast { fn execute() { /* ... */ } }
struct Safe;
impl Strategy for Safe { fn execute() { /* ... */ } }

struct Processor<S: Strategy> { _marker: PhantomData<S> }
```

### Bad: Runtime Field (Runtime Overhead)

```rust
enum Mode { Fast, Safe }
struct Processor { mode: Mode }

impl Processor {
    fn run(&self) {
        match self.mode { // Branching happens at runtime
            Mode::Fast => { /* ... */ }
            Mode::Safe => { /* ... */ }
        }
    }
}
```

### Good: ADT Const Generic (Zero-Cost & Low Boilerplate)

Real-world example:
[`ScopedMutex`](tui/src/core/common/scoped_mutex/scoped_mutex_public_api.rs:279).

```rust
#[derive(PartialEq, Eq, std::marker::ConstParamTy)]
enum Mode { Fast, Safe }

struct Processor<const M: Mode>;

impl<const M: Mode> Processor<M> {
    fn run(&self) {
        // Compiler prunes the branches that don't match M
        match M {
            Mode::Fast => { /* ... */ }
            Mode::Safe => { /* ... */ }
        }
    }
}
```

---

## Constant Design Patterns

### Bad: Redundant Duplicate Literals Across Types

Duplicating literal values across byte slices, string slices, and length constants creates
multiple sources of truth, invites desynchronization bugs, and increases cognitive load.

```rust
// ❌ Bad: Three separate hardcoded literals for the same sequence.
pub const MOUSE_SGR_PREFIX: &[u8] = b"\x1b[<";
pub const MOUSE_SGR_PREFIX_STR: &str = "\x1b[<";
pub const MOUSE_SGR_PREFIX_LEN: usize = 3;

// ❌ Bad: Separate hardcoded byte literal ignoring existing string macro.
define_ansi_const!(@sgr_str : SGR_RESET_STR = ["0m"] => ...);
pub const SGR_RESET_BYTES: &[u8] = b"\x1b[0m";
```

### Good: Constant Derivation Hierarchy

Rust const evaluation has two distinct constraints:

1. `&str::chars()` is not a `const fn`. Extracting a `char` from `&str` at compile time is
   clumsy.
2. Concatenating `&[u8]` byte slices is not supported in `const` contexts without heap
   allocations. By contrast, `&str` can be concatenated at compile time (`formatcp!`,
   `define_ansi_const!`), and converting `&str` to `&[u8]` via `.as_bytes()` is a
   zero-cost `const fn`.

Therefore, constants follow a strict derivation hierarchy based on whether they are atomic
primitives or composed sequences.

#### 1. Atomic Primitives (Single byte/char): Derive from `u8`

For foundational 1-byte protocol building blocks (`NUL`, `b';'`, `b':'`, `b'<'`, `b'M'`),
define the `u8` byte value first and derive `char` and `&str` outward using helper
functions:

```rust
// ✅ Good: Define u8 first for atomic primitives.
pub const NUL: u8 = 0;
pub const NUL_CHAR: char = ascii_byte_to_char(NUL);
pub const NUL_STR: &str = ascii_byte_to_str(&[NUL]);

pub const ANSI_PARAM_SEPARATOR: u8 = b';';
pub const ANSI_PARAM_SEPARATOR_CHAR: char = ascii_byte_to_char(ANSI_PARAM_SEPARATOR);
pub const ANSI_PARAM_SEPARATOR_STR: &str = ascii_byte_to_str(&[ANSI_PARAM_SEPARATOR]);
```

Do not invert this by defining `NUL_STR: &str = "\0"` and indexing `as_bytes()[0]`.

##### Helper Functions for Atomic Primitives

Defined in `tui/src/core/ansi/constants/mod.rs`:

- `ascii_byte_to_char(byte: u8) -> char`:
    - **Purpose**: Converts a foundational `u8` byte (`0..=255`) to a `char` at compile
      time.
    - **Why**: The ISO-8859-1 / ASCII range (`U+0000`..`U+00FF`) maps 1:1 to Unicode
      without surrogates. Encapsulating this in a helper satisfies Clippy's
      `as_conversions` lint in one audited place.
    - **When to use**: Whenever deriving a single-character constant (`_CHAR`) from an
      atomic `u8` constant.
- `ascii_byte_to_str(bytes: &'static [u8]) -> &'static str`:
    - **Purpose**: Converts a static byte slice to a `&'static str` at compile time.
    - **Why**: Performs compile-time UTF-8 validation via `core::str::from_utf8`.
    - **When to use**: Whenever deriving a 1-character string slice (`_STR`) from an
      atomic `u8` constant (e.g. `ascii_byte_to_str(&[NUL])`). Do not use this for
      multi-byte composed sequences; composed sequences start as `&str` instead.

#### 2. Composed Sequences (Multi-byte strings): Derive from `&str`

For multi-byte sequences composed of prefixes, markers, or parameters, define the `&str`
constant first and derive byte slice and length outward:

```rust
// ✅ Good: Define &str first for composed sequences.
pub const MOUSE_SGR_PREFIX_STR: &str =
    const_format::formatcp!("{CSI_START}{MOUSE_SGR_MARKER_CHAR}");
pub const MOUSE_SGR_PREFIX: &[u8] = MOUSE_SGR_PREFIX_STR.as_bytes();
pub const MOUSE_SGR_PREFIX_LEN: usize = MOUSE_SGR_PREFIX.len();

define_ansi_const!(@sgr_str : SGR_RESET_STR = ["0m"] => ...);
pub const SGR_RESET_BYTES: &[u8] = SGR_RESET_STR.as_bytes();
```

#### Decision Matrix

| Scenario                                                                         | Base Type | Conversion Mechanism                                            | Resulting Constants                                 |
| :------------------------------------------------------------------------------- | :-------- | :-------------------------------------------------------------- | :-------------------------------------------------- |
| **Atomic Primitive** (Single byte/char, e.g. `NUL`, `;`, `:`, `<`, `M`)          | `u8`      | `ascii_byte_to_char(BYTE)`<br>`ascii_byte_to_str(&[BYTE])`      | `FOO: u8`<br>`FOO_CHAR: char`<br>`FOO_STR: &str`    |
| **Composed Sequence** (Multi-byte strings, e.g. `ESC [ <`, `ESC [ 0 m`, `ESC ]`) | `&str`    | `formatcp!` / `define_ansi_const!`<br>`.as_bytes()`<br>`.len()` | `FOO_STR: &str`<br>`FOO: &[u8]`<br>`FOO_LEN: usize` |

---

## Quick Reference

| Principle              | Ask Yourself                                                                   |
| :--------------------- | :----------------------------------------------------------------------------- |
| Cognitive Load         | "How many concepts must a reader hold to understand this?"                     |
| Progressive Disclosure | "Can a beginner use the simple path without seeing complexity?"                |
| Illegal States         | "Can the type system prevent this bug?"                                        |
| Abstraction Worth      | "Does this abstraction make the code easier or harder to understand?"          |
| ADT Const Params       | "Can I use a const enum to replace a trait or runtime field?"                  |
| Type Co-location       | "Is this floating function constructing or decoding a co-located domain type?" |
| Constant Hierarchy     | "Is this atomic (base u8) or a composed sequence (base &str)?"                 |
| Wrapper Naming         | "Do `Option<T>` values start with `maybe_` and `Result<T, E>` with `res_`?"    |
| 4-Tier Outcome Naming  | "Is this an `Error`, `Result` alias, domain `Outcome`, or display `Report`?"   |
