---
name: write-documentation
description: >-
    Write and format Rust documentation correctly. Apply proactively when writing code
    with rustdoc comments (//! or ///). Covers voice & tone, prose style (opening lines,
    explicit subjects, verb tense), structure (inverted pyramid), intra-doc links (crate::
    paths, reference-style), constant conventions (binary/byte literal/decimal), and
    formatting (cargo rustdoc-fmt). Also use retroactively via /fix-intradoc-links,
    /fix-comments, or /fix-md-tables commands.
---

# Writing Good Rust Documentation

This consolidated skill covers all aspects of writing high-quality rustdoc:

1. **Voice & Tone** - Serious, meaningful, precise, and fun
2. **Prose Style** - Opening lines, explicit subjects, verb tense
3. **Structure** - Inverted pyramid principle
4. **Links** - Intra-doc link patterns
5. **Constants** - Human-readable numeric literals
6. **Formatting** - Markdown tables and cargo rustdoc-fmt
7. **ANSI Escape Codes** - Spaced `ESC [` notation (see `ansi-escape-codes.md`)

## When to Use

### Proactively (While Writing Code)

- Writing new code that includes `///` or `//!` doc comments
- Creating new modules, traits, structs, or functions
- Adding links to other types or modules in documentation
- Defining byte/u8 constants

### Retroactively (Fixing Issues)

- `/fix-intradoc-links` - Fix broken links, convert inline to reference-style
- `/fix-comments` - Fix constant conventions in doc comments
- `/fix-md-tables` - Fix markdown table formatting
- `/docs` - Full documentation check and fix

---

## Two-Layer Rule: Rust `std` Baseline + R3BL Overlay

Write and review rustdocs in **two distinct layers**, in this exact order:

1. **Layer 1 (Baseline: Rust `std` lib style):** First, write rustdoc prose, structure,
   and section headings in the style of the Rust standard library (`std::fs::File`,
   `std::process::Command`, `std::vec::Vec`, `std::sync::MutexGuard`):
    - Open with a crisp, separate 1-sentence summary paragraph describing what the item
      _is_ (or _does_ for methods and functions).
    - Follow with calm, plain declarative sentences using explicit subjects (avoid dense
      parenthetical run-ons in summary lines).
    - Document drop, ownership, and lifecycle behavior clearly.
    - Use standard Rustdoc sections (`# Examples`, `# Errors`, `# Panics`, `# Safety`).
2. **Layer 2 (Overlay: R3BL conventions):** Next, layer this skill's repo-specific
   conventions on top of that `std` baseline: reference-style intra-doc links placed at
   the bottom of each comment block, no connecting dashes/en dashes/em dashes, backticked
   wire/OS acronyms vs. plain prose initialisms, pedagogical links (e.g., `[RAII]`),
   `<kbd>` keystrokes, font-safe Unicode box diagrams, inverted pyramid organization, and
   `cargo rustdoc-fmt` formatting.

---

## Voice & Tone

**r3bl is serious & meaningful & precise. r3bl is also fun.**

Documentation should be rigorous about content, playful about presentation:

| Aspect                 | Serious & Precise                        | Fun                              |
| ---------------------- | ---------------------------------------- | -------------------------------- |
| **Technical accuracy** | Correct terminology, proper distinctions | -                                |
| **Links**              | Intra-doc links, authoritative sources   | -                                |
| **Visual aids**        | ASCII diagrams, tables                   | Emoji for scannability           |
| **Language**           | Clear, unambiguous                       | Literary references, personality |

### Examples

**Emoji for visual scanning** (semantic, not decorative):

```rust
//! 🐧 **Linux**: Uses `epoll` for I/O multiplexing
//! 🍎 **macOS**: Uses `kqueue` (with PTY limitations)
//! 🪟 **Windows**: Uses IOCP for async I/O
```

**Severity with visual metaphors:**

```rust
//! 1. 🐢 **Multi-threaded runtime**: Reduced throughput but still running
//! 2. 🧊 **Single-threaded runtime**: Total blockage - nothing else runs
```

**Literary references with layered meaning:**

```rust
//! What's in a name? 😛 The three core properties:
```

The 😛 is a visual pun on "tongue in cheek" - Shakespeare's Juliet argues names _don't_
matter, but here we use the quote to explain why RRT's name _does_ matter. The emoji
signals the irony.

**Rule:** Emoji must have semantic meaning (OS icons, severity levels). Never use random
🚀✨🎉 for "excitement."

### Unicode Over Emoji in Diagrams

For ASCII art diagrams in rustdoc, **use only glyphs listed in [`docs/boxes.md`]**. That
file is the approved set - every glyph there has been tested across multiple fonts and
terminals on macOS, Linux, and Windows. Emoji and other Unicode characters outside that
set may render with incorrect widths or as tofu boxes.

#### Box-Drawing Characters

See [`docs/boxes.md`] for the complete approved set. Common patterns:

```text
┌─────────────────────────────────────────────────────────────────────────┐
│                         Box with header                                 │
├─────────────────────────────────────────────────────────────────────────┤
│   Content here                                                          │
└─────────────────────────────────────────────────────────────────────────┘
```

#### Arrows

| Use | Instead of | Unicode                             |
| --- | ---------- | ----------------------------------- |
| `→` | `➡️`       | U+2192 RIGHTWARDS ARROW             |
| `←` | `⬅️`       | U+2190 LEFTWARDS ARROW              |
| `▼` | `⬇️`       | U+25BC BLACK DOWN-POINTING TRIANGLE |
| `▲` | `⬆️`       | U+25B2 BLACK UP-POINTING TRIANGLE   |
| `►` | `▶️`       | U+25BA BLACK RIGHT-POINTING POINTER |
| `◄` | `◀️`       | U+25C4 BLACK LEFT-POINTING POINTER  |

#### Status/Result Indicators

| Use | Instead of   | Unicode             | Meaning     |
| --- | ------------ | ------------------- | ----------- |
| `■` | `✅` `✓`     | U+25A0 BLACK SQUARE | Success/yes |
| `□` | `❌` `✗` `✘` | U+25A1 WHITE SQUARE | Failure/no  |

#### Example: Before and After

```rust
// ❌ Bad: Emoji may not render correctly
//! Timeline: create ──► spawn ──► ❌ fails

// ■ Good: Font-safe Unicode renders everywhere
//! Timeline: create ──► spawn ──► □ fails
```

**Exception:** OS-identifying emoji (🐧 🍎 🪟) are acceptable in prose because they're
semantic and commonly supported. But in ASCII art diagrams, stick to standard Unicode.

[`docs/boxes.md`]: ../../../docs/boxes.md

---

## Prose Style

Doc comments should read naturally and have clear subjects. Avoid abrupt sentence starts.

### Dashes, En Dashes & Em Dashes: Do Not Use to Connect Sentences

The ASCII **hyphen** / **hyphen-minus** (`-`, `U+002D`) is the **ONLY** dash character
permitted anywhere in the codebase. Non-ASCII en dashes (`–`) and em dashes (`—`,
endash/emdash) are strictly forbidden.

**Do NOT use hyphens (`-`), en dashes (`–`), or em dashes (`—`) to connect clauses or
sentences in documentation.**

- Connecting sentences or clauses with dashes, en dashes, or em dashes creates an awkward
  writing style.
- Use separate sentences or standard punctuation (colons, semicolons, commas, or
  parentheses) instead.
- Hyphens (`-`) should only be used for compound words (`type-safe`, `zero-cost`),
  markdown bullet points (`- Item`), or code/operators, never to join independent thoughts
  or clauses.

```rust
// ❌ Bad: Connecting sentences/clauses with dashes, en dashes, or em dashes
/// This is the main trait - implement it to add your logic.
/// This is the main trait – implement it to add your logic.
/// This is the main trait — implement it to add your logic.

// ✅ Good: Separate sentences or proper punctuation
/// This is the main trait. Implement it to add your logic.
/// This is the main trait: implement it to add your logic.
```

### No "Source of Truth (SOT)" Buzzwords

**Never use phrases like `"Authoritative Source of Truth (SOT)"`,
`"Single Source of Truth (SSOT)"`, `"Source of Truth (SOT)"`, or the acronyms `"SOT"` /
`"SSOT"` in documentation, comments, or prose.**

- They are strange robotic phrases, not natural human English.
- They add zero information and act as pure noise.
- State directly what the type, constant, or module is in plain English.

```rust
// ❌ Bad: Robotic noise
/// Authoritative Source of Truth (SOT) URL for R3BL crate versions.
pub const R3BL_VERSIONS_JSON_URL: &str = "https://r3bl.com/versions.jsonc";

/// Single Source of Truth (SSOT) schema for the centralized version manifest.
pub struct VersionsManifest { ... }

// ✅ Good: Direct human English
/// URL for R3BL crate versions.
pub const R3BL_VERSIONS_JSON_URL: &str = "https://r3bl.com/versions.jsonc";

/// Schema for the centralized version manifest.
pub struct VersionsManifest { ... }
```

### Technical Terminology Precision

**Use precise terms for the code lifecycle and generics to maintain low cognitive load.**

- **Declaration (Header)** vs. **Definition (Body)** vs. **Usage (Call Site)**.
- **Parameters (Slots)** belong to the **Header** and **Body**.
- **Arguments (Fillers)** belong to the **Call Site**.

See [Technical Terminology Precision] for the complete mental model and table.

[Technical Terminology Precision]: terminology-precision.md

### Escape Sequences: Use `ESC` Notation, Not `\x1B`

**In documentation prose, write escape sequences using human-readable `ESC` notation, not
Rust hex escape syntax.**

- `\x1B` is Rust/C escape syntax for byte 27. In prose, it forces the reader to mentally
  decode hex before understanding the sequence.
- `ESC` is the standard terminal notation used in `VT-100` specs, Wikipedia, and terminal
  documentation. A reader instantly knows "escape byte" without hex decoding.
- Space-separate the components (`ESC [ A`, not `ESC[A`) so each part (escape prefix,
  intermediary, final byte) is visually distinct.

```rust
// ❌ Bad: Rust escape syntax in documentation prose
/// Sends `\x1BOA` in application mode or `\x1B[A` in normal mode.
/// The detector scans for `\x1B[?1h` and `\x1B[?1l`.

// ✅ Good: Standard terminal notation
/// Sends `ESC O A` in application mode or `ESC [ A` in normal mode.
/// The detector scans for `ESC [ ? 1 h` and `ESC [ ? 1 l`.
```

**Exception:** In Rust code, doctests, and byte literals, continue using `\x1B` or
`0x1B` - that's actual Rust syntax the compiler needs.

### Acronym & Initialism Formatting: Domain/Wire Identifiers vs. General Prose

Distinguish between **domain-specific / wire-level technical identifiers** (which get
backticks) and **general computing / web / data-format initialisms** (which stay plain
text). Putting everyday computing vocabulary in code font creates a "ransom-note" effect
without adding semantic precision.

#### What Gets Backticks: Terminal, Wire-Protocol, & OS Syscall/Signal Identifiers

Backtick acronyms and mnemonics that represent **terminal protocols, escape sequences,
character/byte encodings, or exact OS/libc/hardware primitives**:

| Category                                            | Examples (Backticked)                                                                                                                                                                                                                                                          |
| :-------------------------------------------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Terminal & Escape Sequence Protocols**            | `` `ANSI` ``, `` `VT-100` ``, `` `VT-220` ``, `` `CSI` ``, `` `OSC` ``, `` `SGR` ``, `` `ESC` ``, `` `DCS` ``, `` `DSR` ``, `` `SS3` ``, `` `DEC` ``, `` `DECSTBM` ``, `` `DECAWM` ``, `` `DECSC` ``, `` `DECRC` ``, `` `DECTCEM` ``, `` `X10` ``, `` `RXVT` ``, `` `URXVT` `` |
| **Terminal & Multiplexing Subsystems**              | ``[`PTY`]``, ``[`TUI`]``, ``[`VTE`]``, `` `TTY` ``                                                                                                                                                                                                                             |
| **Byte / Character / Color Encodings**              | `` `UTF-8` ``, `` `ASCII` ``, `` `RGB` ``, `` `EOF` ``, `` `BEL` ``, `` `CR` ``, `` `LF` ``, `` `C0` ``                                                                                                                                                                        |
| **OS Signals, Errnos, Termios & Kernel Primitives** | `` `SIGWINCH` ``, `` `SIGINT` ``, `` `EINTR` ``, `` `EIO` ``, `` `EINVAL` ``, `` `POLLIN` ``, `` `EPOLLIN` ``, `` `ICANON` ``, `` `ECHO` ``, `` `VMIN` ``, `` `VTIME` ``, `` `FIFO` ``, `` `IOCP` ``                                                                           |
| **Exact Protocol Verbs, Status Codes & Env Vars**   | `` `HEAD` ``, `` `GET` ``, `` `302` ``, `` `CI` ``, `` `$PATH` ``, `` `TERM` ``, `` `COLORTERM` ``, `` `NO_COLOR` ``                                                                                                                                                           |

```rust
// ❌ Bad: Plain text terminal/wire-protocol acronyms
/// Uses ANSI escape sequences to parse PTY output via the VTE parser.

// ✅ Good: Terminal/wire-protocol acronyms backticked
/// Uses `ANSI` escape sequences to parse `PTY` output via the `VTE` parser.
```

#### When Linking Backticked Acronyms: Use ``[`ACRONYM`]``

When a backticked acronym has a useful link target, wrap it in `[` `]` to create a
reference-style intra-doc link. **Prefer local links** when the target is a dependency in
`Cargo.toml` (validated at build time, works offline, version-matched). Fall back to
external URLs (Wikipedia, man pages) only when no local target exists:

```rust
/// Parses [`PTY`] output using the [`VTE`] parser over [`SSH`] connections.
///
/// [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal   // No local target
/// [`VTE`]: mod@vte                                        // Local dep in Cargo.toml
/// [`SSH`]: https://en.wikipedia.org/wiki/Secure_Shell     // No local target
```

Common linked acronyms and their targets:

| Acronym        | Link Target                                                            | Source                         |
| :------------- | :--------------------------------------------------------------------- | :----------------------------- |
| ``[`TUI`]``    | `crate::tui::TerminalWindow::main_event_loop`                          | Local (crate item)             |
| ``[`VTE`]``    | `mod@vte`                                                              | Local (Cargo.toml dep)         |
| ``[`PTY`]``    | `https://en.wikipedia.org/wiki/Pseudoterminal`                         | External (OS concept)          |
| ``[`SSH`]``    | `https://en.wikipedia.org/wiki/Secure_Shell`                           | External (protocol)            |
| ``[`TCP`]``    | `https://en.wikipedia.org/wiki/Transmission_Control_Protocol`          | External (protocol)            |
| ``[`DCS`]``    | Spec URL or crate path as appropriate                                  | Depends on context             |
| `[RAII]`       | `https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization` | External (pedagogical pattern) |
| ``[`SemVer`]`` | `https://semver.org/`                                                  | External (spec)                |

> **Pedagogical & Spec Acronym Exception (`[RAII]`, `[`SemVer`]`)**: When an acronym
> represents a specific design pattern or specification that benefits from a hover/click
> definition for newcomers (see
> [Pedagogical Links for Inclusivity](#pedagogical-links-for-inclusivity)), wrap it in
> ``[`...`]`` with a reference link definition. When used unlinked in table cells or `//`
> comments, keep it as plain text (`RAII`, `SemVer`).

#### Without a Link: Plain Backticks

When used inline without a link target, plain backticks are sufficient:

```rust
/// The `CSI` sequence `ESC [ 38 ; 5 ; n m` sets 256-color foreground.
/// This `SGR` parameter handles `RGB` true color via `ANSI` escape codes.
```

Common unlinked acronyms: `` `SGR` ``, `` `CSI` ``, `` `OSC` ``, `` `ANSI` ``,
`` `ASCII` ``, `` `RGB` ``, `` `UTF-8` ``, `` `EOF` ``, `` `FIFO` ``.

#### Software Product and Project Names

Software names are technical identifiers and get backticks:

```rust
// ❌ Bad: Plain text product names
/// Compatible with xterm, Alacritty, and kitty terminals.

// ✅ Good: Backticked product names
/// Compatible with `xterm`, `Alacritty`, and `kitty` terminals.
```

Common product names: `` `xterm` ``, `` `Alacritty` ``, `` `kitty` ``, `` `GNOME VTE` ``,
`` `st` `` (suckless terminal), `` `glibc` ``.

When linking to an external project: ``[`GNOME VTE`]: https://gitlab.gnome.org/GNOME/vte``

#### What Stays Plain Text

General English/UI/development initialisms, web/data-format names, general CS/hardware
terms, time/checksum standards, and specification document identifiers stay as **plain
text** (not backticked) because they are ordinary prose vocabulary, not wire-protocol or
code identifiers:

| Category                                   | Examples (Plain Text)                                                         |
| :----------------------------------------- | :---------------------------------------------------------------------------- |
| **General UI & Dev Initialisms**           | CLI, IDE, UI, GUI, API, SDK, REPL, PR, CI/CD                                  |
| **Web, Networking & Data Formats**         | URL, URI, HTTP, HTTPS, CDN, DNS, JSON, JSONC, TOML, YAML, XML, HTML, CSS, CSV |
| **General CS, Compiler & Design Terms**    | AST, CST, LRU, SIMD (plus RAII and SemVer when unlinked)                      |
| **General OS, Hardware & Toolchain Terms** | OS, CPU, GPU, RAM, I/O, ABI, FFI, IPC, PID, C, MSVC, POSIX                    |
| **Time, Cryptography & Binary Units**      | UTC, ISO 8601, RFC 3339, SHA-256, MD5, KiB, MiB, GiB                          |
| **Spec Document Identifiers**              | ECMA-48, ITU-T Rec. T.416, ISO 8613-6                                         |

When linking a multi-word spec or plain-text phrase to an external reference, use
plain-text link syntax (`[ITU-T Rec. T.416]: https://...` or
`[design pattern]: https://...`).

#### DEC Private Modes

`DEC` private mode mnemonics are acronyms and get backticks: `` `DECAWM` ``,
`` `DECSC` ``, `` `DECRC` ``, `` `DECSM` ``.

When linking to a crate constant: ``[`DECAWM`]: crate::DECAWM_AUTO_WRAP``

### Opening Lines by Item Type

The first line/paragraph of a doc comment should describe **what the item IS**, not what
it does. Follow Rust std conventions.

**IMPORTANT: The first paragraph must be separate.** Rustdoc uses it as the **summary**
in:

- Module listings (each item shows only its first paragraph)
- IDE tooltips and autocomplete
- Search results

```rust
// ❌ Bad: Summary and details merged
/// A trait for creating workers. This trait implements two-phase setup.

// ✅ Good: Summary is separate paragraph
/// A trait for creating workers.
///
/// This trait implements two-phase setup.
```

#### Structs - Noun Phrase

Start with "A/An [noun]..." describing what it is:

```rust
// From std:
/// A contiguous growable array type, written as `Vec<T>`, short for 'vector'.
pub struct Vec<T> { ... }

/// A UTF-8-encoded, growable string.
pub struct String { ... }

/// A mutual exclusion primitive useful for protecting shared data.
pub struct Mutex<T> { ... }

// Our style:
/// A thread-safe container for managing worker thread lifecycle.
pub struct ThreadSafeGlobalState<F> { ... }

/// An offscreen buffer for testing terminal rendering.
pub struct OffscreenBuffer { ... }
```

#### Enums - What It Represents

Start with "A/An [noun]..." or "The [type]...":

```rust
// From std:
/// An `Ordering` is the result of a comparison between two values.
pub enum Ordering { Less, Equal, Greater }

/// An IP address, either IPv4 or IPv6.
pub enum IpAddr { V4(...), V6(...) }

// Our style:
/// An indication of whether the worker thread is running or terminated.
pub enum LivenessState { Running, Terminated }

/// A decision about whether the worker thread should shut down.
pub enum ShutdownDecision { ContinueRunning, ShutdownNow }
```

#### Traits - "A trait for..."

```rust
// Our style:
/// A trait for creating the coupled [`Worker`] + [`Waker`] pair atomically.
pub trait RRTFactory { ... }

/// A trait for implementing the blocking I/O loop on the dedicated RRT thread.
pub trait RRTWorker { ... }
```

#### Methods & Functions - Third-Person Verb

Start with what the method/function **does** using third-person:

```rust
// From std:
/// Constructs a new, empty `Vec<T>`.
pub fn new() -> Vec<T> { ... }

/// Returns the number of elements in the vector.
pub fn len(&self) -> usize { ... }

/// Appends an element to the back of a collection.
pub fn push(&mut self, value: T) { ... }

/// Returns the contained `Some` value, consuming the `self` value.
pub fn unwrap(self) -> T { ... }

// Our style:
/// Creates new thread state with fresh liveness tracking.
pub fn new(waker: W) -> Self { ... }

/// Checks if the thread should self-terminate.
pub fn should_self_terminate(&self) -> ShutdownDecision { ... }
```

#### Associated Types - "The type of..." or "The type..."

Follow the Rust std convention (e.g., `Iterator::Item`, `Future::Output`):

```rust
// From std:
/// The type of the elements being iterated over.
type Item;

/// The type of value produced on completion.
type Output;

// Our style (user-provided types use "Your type"):
/// The type broadcast from your [`Worker`] to async subscribers.
type Event;

/// Your type implementing one iteration of the blocking I/O loop.
type Worker: RRTWorker<Event = Self::Event>;

/// Your type for interrupting the blocked dedicated RRT worker thread.
type Waker: RRTWaker;
```

**Pattern:** Use "The type [verb]..." or "Your concrete type [verb]..." where the verb
describes what the type does:

- "The concrete type broadcast..." (Event - gets broadcast)
- "Your concrete type implementing..." (Worker - user provides this)
- "Your concrete type for..." (Waker - user provides this)

**When to use "Your concrete type":** For associated types that the user must provide -
types with trait bounds like `: RRTWorker`. The word "concrete" emphasizes they provide an
actual struct/enum, not just satisfy an abstract contract.

**When to use "of":** Only when describing what a type _contains_ rather than what it
_is_:

- std's `Iterator::Item`: "The type **of the elements**..." - Item contains elements
- std's `Future::Output`: "The type **of value**..." - Output contains a value

**Parenthetical clarifiers:** When context is needed, use parentheticals:

```rust
/// Your concrete type (that implements this method) is an injected dependency...
```

**Gold standard:** See [`RRTFactory`] in `tui/src/core/resilient_reactor_thread/types.rs`
for a complete example of complex trait documentation with associated types.

[`RRTFactory`]: crate::core::resilient_reactor_thread::RRTFactory

#### Constants - Noun Phrase

```rust
/// Capacity of the broadcast channel for events.
pub const CHANNEL_CAPACITY: usize = 4_096;

/// ESC byte (1B in hex).
pub const ANSI_ESC: u8 = 27;
```

**Note:** All ANSI constants in `tui/src/core/ansi/constants/` MUST follow the
Standardized Doc Template. See [`constant-conventions.md`] for details.

#### Quick Reference Table

| Item Type                           | Pattern                        | Example Opening                       |
| ----------------------------------- | ------------------------------ | ------------------------------------- |
| **Struct**                          | `A/An [noun]...`               | `A thread-safe container for...`      |
| **Enum**                            | `A/An [noun]...`               | `An indication of whether...`         |
| **Trait**                           | `A trait for...`               | `A trait for creating...`             |
| **Associated Type** (user-provided) | `Your concrete type [verb]...` | `Your concrete type implementing...`  |
| **Associated Type** (framework)     | `The concrete type [verb]...`  | `The concrete type broadcast...`      |
| **Method**                          | Third-person verb              | `Returns the...`, `Creates a...`      |
| **Function**                        | Third-person verb              | `Constructs a new...`, `Checks if...` |
| **Constant**                        | Noun phrase                    | `Capacity of the...`, `ESC byte...`   |

### Module-Level Docs for Single-Type Files

When a file contains primarily one struct, enum, or trait, keep module docs minimal - just
identify the file's purpose and link to the main type:

#### Single Type - Link to It

```rust
//! Thread-safe global state manager for the Resilient Reactor Thread pattern. See
//! [`ThreadSafeGlobalState`] for details.
```

#### Dedicated Test Files (PTY Tests)

For files dedicated to a single [`PTY`] integration test, use module-level documentation
to describe the test's intent and provide execution instructions. This keeps the
[`generate_pty_test!`] macro call clean.

**Standard Pattern:**

1.  **Summary**: What the test validates.
2.  **Detailed Description/Protocol**: Explaining the test logic and ANSI sequences.
3.  **Run with section**: MUST be the **last paragraph** before link definitions, using an
    H1 header (`# Run with:`).

````rust
//! [`PTY`]-based integration test for [Feature Name].
//!
//! Validates that [specific behavior] works correctly in a real terminal environment.
//!
//! [Detailed description...]
//!
//! # Run with:
//!
//! ```bash
//! cargo test -p r3bl_tui --lib [test_name] -- --nocapture
//! ```
//!
//! [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
````

**Why this matters:**

- **Immediately actionable**: "Run with" instructions are at the top of the file.
- **Clean implementation**: Documentation is separated from the macro configuration.
- **Docs.rs discovery**: Module-level docs are the first thing users see when clicking the
  module on docs.rs.

[`generate_pty_test!`]: crate::generate_pty_test
[`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal

#### Multiple Types - Bullet List

When a file contains multiple related types, use a brief intro + bullet list:

```rust
//! Core traits for the Resilient Reactor Thread (RRT) pattern.
//!
//! - [`RRTFactory`]: Creates coupled worker thread + waker
//! - [`RRTWorker`]: Work loop running on the thread
//! - [`RRTWaker`]: Interrupt a blocked thread
//!
//! See [module docs] for the full RRT pattern explanation.
//!
//! [module docs]: super
```

```rust
//! Thread liveness tracking for the Resilient Reactor Thread pattern. See
//! [`ThreadLiveness`], [`LivenessState`], and [`ShutdownDecision`].
```

**Why minimal?** The detailed documentation belongs on the types themselves (inverted
pyramid). Module docs just help readers navigate to the right type. Don't duplicate
content.

### Follow-Up Sentences Need Explicit Subjects

After the opening line, subsequent sentences should use explicit subjects - don't start
with verbs that leave the subject ambiguous:

#### ❌ Bad: Abrupt Starts

```rust
/// A trait for interrupting blocked threads.
///
/// Called by `SubscriberGuard::drop()` to signal shutdown.
```

What's "called"? The trait? A method? The reader must guess.

#### ✅ Good: Explicit Subjects

```rust
/// A trait for interrupting blocked threads.
///
/// [`SubscriberGuard::drop()`] calls [`wake_and_unblock_dedicated_thread()`] on implementors of this trait to signal
/// shutdown.
```

Now it's clear: the _method_ is what's being called, on _implementors_ of the trait.

**Note:** Traits themselves aren't "called" - methods are. Say what valid actions a trait
can take: "This trait **solves**...", "This trait **requires**...", "This trait
**defines**...". Don't say "This trait is called...".

### Common Patterns to Fix

| Abrupt Start     | Fix With Explicit Subject                                              |
| ---------------- | ---------------------------------------------------------------------- |
| `Called by...`   | `[`Foo::bar()`] calls this method...` or `This method is called by...` |
| `Returned by...` | `This enum is returned by...`                                          |
| `Used to...`     | `This struct is used to...`                                            |
| `Manages...`     | `This struct manages...`                                               |
| `Centralizes...` | `This module centralizes...`                                           |
| `Solves...`      | `This trait solves...`                                                 |

### Method Doc Verb Tense

Methods should use **third-person** verbs (like Rust std docs), not imperative:

| ❌ Imperative          | ✅ Third-Person         |
| ---------------------- | ----------------------- |
| `Create a new buffer.` | `Creates a new buffer.` |
| `Return the length.`   | `Returns the length.`   |
| `Check if empty.`      | `Checks if empty.`      |
| `Subscribe to events.` | `Subscribes to events.` |

**Why third-person?** It reads naturally as "This method _creates_..." without needing to
say "This method". Imperative form ("Create...") sounds like a command to the reader.

### Self-Reference in Different Contexts

| Context             | Self-Reference                            |
| ------------------- | ----------------------------------------- |
| Trait doc           | `This trait...`                           |
| Struct doc          | `This struct...`                          |
| Enum doc            | `This enum...`                            |
| Module doc (`//!`)  | `This module...`                          |
| Method doc          | Implicit (verb alone) or `This method...` |
| Associated type doc | `This type...`                            |

### Section Headings for Reference Implementations

Use `# Example` (not `# Concrete Implementation`) when linking to reference
implementations:

```rust
// ❌ Bad: Sounds like THE canonical implementation
/// # Concrete Implementation
///
/// See [`MioPollWorker`] for a concrete implementation.

// ✅ Good: Idiomatic Rust, implies there could be others
/// # Example
///
/// See [`MioPollWorker`] for an example implementation.
```

**Why `# Example`?**

- Matches Rust std lib conventions
- "example implementation" signals "one of potentially many"
- "concrete implementation" sounds like THE canonical choice

---

## Part 1: Structure (Inverted Pyramid)

### Heading Levels and Sidebar Navigation

The `cargo doc` static site only shows `#` (h1) and `##` (h2) headings in the sidebar
navigation. `###` (h3) and below are **not shown** in the sidebar.

For sub-sections within a `##` heading, use **bold text** (`**bold**`) instead of `###`:

```rust
//! ## How It Works                     // ← Shown in sidebar
//!
//! **Creation and reuse** - ...        // ← NOT in sidebar, but visually distinct
//!
//! **Cooperative shutdown** - ...      // ← NOT in sidebar, but visually distinct
```

**Why this matters:** Using `###` creates a false promise of navigability - readers expect
to find it in the sidebar but can't. Bold text is visually similar but sets correct
expectations.

### Short, Meaningful Headings (Detail in the First Sentence)

Keep headings in both rustdoc (`//!`, `///`) and Markdown files (`task/*.md`, `docs/*.md`)
short and meaningful (typically 2-5 words). Overly long headings clutter the `cargo doc`
sidebar and IDE outline (note: never insert `mktoc`/`doctoc` TOC blocks in `.md` task or
doc files, as they waste tokens). Put parenthetical lists, type combinations, or extra
context into the first sentence immediately following the heading.

```markdown
<!-- ❌ Bad: Overly long heading that bloats the outline and sidebar -->

### Algorithm 1: Session / Thread Completion to Future (`StdThreadRunner::run_async` + `ThreadJoinFuture<T>`)

<!-- ✅ Good: Short heading + detail in the first sentence -->

### Algorithm 1: One-Shot Thread Future

Algorithm 1 (`StdThreadRunner::run_async` + `ThreadJoinFuture<T>`) bridges a dedicated OS
thread or full interactive TUI session completion into a `std::future::Future`.
```

### Inverted Pyramid

Structure documentation with high-level concepts at the top, details below:

```text
╲────────────╱
 ╲          ╱  High-level concepts - Module/trait/struct documentation
  ╲────────╱
   ╲      ╱  Mid-level details - Method group documentation
    ╲────╱
     ╲  ╱  Low-level specifics - Individual method documentation
      ╲╱
```

**Avoid making readers hunt through method docs for the big picture.**

### Placement Guidelines

| Level            | What to Document                                          | Example Style        |
| ---------------- | --------------------------------------------------------- | -------------------- |
| **Module/Trait** | Why, when, conceptual examples, workflows, ASCII diagrams | Comprehensive        |
| **Method**       | How to call, exact types, parameters                      | Brief (IDE tooltips) |

### Reference Up, Not Down

```rust
/// See the [module-level documentation] for complete usage examples.
///
/// [module-level documentation]: mod@crate::example
pub fn some_method(&self) -> Result<()> { /* ... */ }
```

---

## Part 2: Intra-doc Links

### Golden Rules

1. **Use `crate::` paths** (not `super::`) - absolute paths are stable
2. **Use reference-style links** - keep prose clean
3. **Place all link definitions at bottom** of comment block
4. **Include `()` for functions/methods** - distinguishes from types
5. **Use short explicit link labels (`[text][alias]`) when a definition exceeds 90
   chars** - keeps each link definition on one line (`comment_width = 90` in
   `rustfmt.toml`)

### Link Source Priority

When deciding local vs external links, follow this priority:

| Priority | Source                                        | Link Style     | Example                                          |
| -------- | --------------------------------------------- | -------------- | ------------------------------------------------ |
| 1        | Code in this monorepo                         | `crate::` path | `[`Foo`]: crate::module::Foo`                    |
| 2        | `[dependencies]` in Cargo.toml                | Crate path     | `[`mio`]: mio`                                   |
| 3        | OS/CS/hardware terms                          | External URL   | `[`epoll`]: https://manpages.debian.org/epoll.7` |
| 4        | Pedagogical/domain terms                      | Wikipedia URL  | `[design pattern]: https://en.wikipedia.org/...` |
| 5        | Non-dependency or `[dev-dependencies]` crates | docs.rs URL    | `[`mockito`]: https://docs.rs/mockito`           |

**Key principle:** If it's in `[dependencies]` in Cargo.toml, use local links (validated,
offline-capable, version-matched). Cargo does **not** link `[dev-dependencies]` during
`cargo doc`, so rustdocs compiled under `cfg(doc)` must link `[dev-dependencies]` via
`https://docs.rs/<crate>`.

### Link All Symbols for Refactoring Safety

**Every codebase symbol in backticks must be a link.** This isn't just style -it's safety.

When you rename, move, or delete a symbol:

- **With links**: `cargo doc` fails with a clear error pointing to the stale reference
- **Without links**: The docs silently rot, referencing symbols that no longer exist

| Docs say          | Symbol renamed to | With link      | Without link      |
| ----------------- | ----------------- | -------------- | ----------------- |
| ``[`Parser`]``    | `Tokenizer`       | ❌ Build error | ✅ Silently stale |
| ``[`process()`]`` | `handle()`        | ❌ Build error | ✅ Silently stale |

**Rule:** If it's a symbol from your codebase and it's in backticks, make it a link.

```rust
// ❌ Bad: Will silently rot when Parser is renamed
/// Uses `Parser` for tokenization.

// ✅ Good: cargo doc will catch if Parser is renamed
/// Uses [`Parser`] for tokenization.
///
/// [`Parser`]: crate::Parser
```

### Quick Reference

| Link To          | Pattern                                    |
| ---------------- | ------------------------------------------ |
| Struct           | `[`Foo`]: crate::Foo`                      |
| Function         | `[`process()`]: crate::process`            |
| Method           | `[`run()`]: Self::run`                     |
| Module           | `[`parser`]: mod@crate::parser`            |
| Section heading  | `[`docs`]: mod@crate::module#section-name` |
| Dependency crate | `[`tokio::spawn()`]: tokio::spawn`         |

### ✅ Good: Reference-Style Links

```rust
/// This struct uses [`Position`] to track cursor location.
///
/// The [`render()`] method updates the display.
///
/// [`Position`]: crate::Position
/// [`render()`]: Self::render
```

### ❌ Bad: Inline Links

```rust
/// This struct uses [`Position`](crate::Position) to track cursor location.
```

### ❌ Bad: No Links

```rust
/// This struct uses `Position` to track cursor location.
```

### Long Link Definitions (> 90 Chars): Use Explicit Short Labels

When a shorthand link definition like ``[`LongType::method`]: crate::...`` exceeds `90`
characters (including the `/// ` or `//! ` prefix, matching `comment_width = 90` in
`rustfmt.toml`), introduce a reference-style link with an explicit short label
(`[text][alias]`) so the definition stays on a single line:

```rust
// ❌ Bad: Shorthand definition exceeds 90 chars and forces 2-line wrapping
//! [`DeferredUpgradeOutcome::handle_upgrade_on_exit`]:
//!     crate::self_upgrade::DeferredUpgradeOutcome::handle_upgrade_on_exit

// ✅ Good: Explicit short label keeps each definition on a single line (<= 90 chars)
//! Handles [`DeferredUpgradeOutcome::handle_upgrade_on_exit`][on-exit] for
//! [`CrateDistribution::ClosedSource`][cs] failures
//! ([`UpgradeResolution::UpgradeFailed`][failed]).
//!
//! [cs]: crate::self_upgrade::CrateDistribution::ClosedSource
//! [failed]: crate::self_upgrade::UpgradeResolution::UpgradeFailed
//! [on-exit]: crate::self_upgrade::DeferredUpgradeOutcome::handle_upgrade_on_exit
```

Use short, descriptive, kebab-case aliases (e.g., `[cs]`, `[failed]`, `[latch]`,
`[non-tty]`, `[notify]`, `[on-exit]`, `[panicked]`, `[prompt]`, `[rustup]`). See
`link-patterns.md` for details.

### Linking to Dependency Crates

For crates listed in your `Cargo.toml` dependencies, **use direct intra-doc links**
instead of external hyperlinks to docs.rs. Rustdoc automatically resolves these when the
dependency is built.

| Link To           | Pattern                                    |
| ----------------- | ------------------------------------------ |
| Crate root        | `[`crossterm`]: ::crossterm`               |
| Type in crate     | `[`mio::Poll`]: mio::Poll`                 |
| Function in crate | `[`tokio::io::stdin()`]: tokio::io::stdin` |
| Macro in crate    | `[`tokio::select!`]: tokio::select`        |

#### ✅ Good: Direct Dependency Links

```rust
//! **UI freezes** on terminal resize when using [`tokio::io::stdin()`].
//! Internally, cancelling a [`tokio::select!`] branch doesn't stop the read.
//! However, the use of [Tokio's stdin] caused the first two issues.
//!
//! [`tokio::select!`]: tokio::select
//! [`tokio::io::stdin()`]: tokio::io::stdin
//! [Tokio's stdin]: tokio::io::stdin
```

```rust
/// Uses [`mio::Poll`] to efficiently wait on file descriptor events.
///
/// [`mio::Poll`]: mio::Poll
```

```rust
//! Use [`crossterm`]'s `enable_raw_mode` for terminal input.
//!
//! [`crossterm`]: ::crossterm
```

#### ❌ Bad: External docs.rs Links for Dependencies

```rust
/// Uses [mio::Poll](https://docs.rs/mio/latest/mio/struct.Poll.html) to wait.
```

Don't use docs.rs URLs for crates that are **already in your `Cargo.toml`**.

**Why direct links are better for dependencies:**

- Clickable in local `cargo doc` output (works offline)
- Version-matched to your actual dependency version
- Validated by rustdoc (broken links caught at build time)
- Consistent style with internal crate links

#### ✅ OK: External docs.rs Links for Non-Dependencies

For crates that are **not** in your `Cargo.toml`, external links are fine:

```rust
/// This is similar to how [rayon](https://docs.rs/rayon) handles parallel iteration.
```

Since `rayon` isn't a dependency, there's no local documentation to link to.

#### ✅ OK: External Links for OS/CS/Hardware Terminology

For operating system concepts, computer science terminology, or hardware references that
**aren't Rust crates**, use external URLs (man pages, Wikipedia, specs):

```rust
//! Uses [`epoll`] for efficient I/O multiplexing on Linux.
//! Implements the [`Actor`] pattern for message passing.
//! Reads from [`stdin`] which is a [`file descriptor`].
//!
//! [`epoll`]: https://manpages.debian.org/epoll.7
//! [`Actor`]: https://en.wikipedia.org/wiki/Actor_model
//! [`stdin`]: std::io::stdin
//! [`file descriptor`]: https://manpages.debian.org/open.2
```

**Common external link targets:**

| Type                | URL Pattern              | Example                                     |
| ------------------- | ------------------------ | ------------------------------------------- |
| Linux syscalls/APIs | `manpages.debian.org/`   | `epoll.7`, `signalfd.2`, `io_uring.7`       |
| BSD APIs            | `man.freebsd.org/`       | `kqueue`                                    |
| GNU utilities       | `en.wikipedia.org/wiki/` | `Bash (Unix shell)`, `Env`                  |
| CS concepts         | `en.wikipedia.org/wiki/` | `Actor model`, `Reactor pattern`            |
| Pedagogical terms   | `en.wikipedia.org/wiki/` | `design pattern`, `RAII`, `file descriptor` |
| Specs/RFCs          | Official spec sites      | ANSI escape codes, UTF-8                    |

> [!IMPORTANT] **Link Checker Safety (`lychee`)**:
>
> - **Linux man pages**: Always use `https://manpages.debian.org/<name>.<sec>` (e.g.
>   `https://manpages.debian.org/epoll.7`). Never use `man7.org` (frequently times out or
>   drops connections for link checkers).
> - **GNU tools & utilities**: Always link to Wikipedia
>   (`https://en.wikipedia.org/wiki/...`), never `gnu.org` (drops automated link checker
>   traffic).

**Key distinction:**

- `mio` (Rust crate in Cargo.toml) → `[`mio`]: mio` (local)
- `epoll` (Linux kernel API) → `[`epoll`]: https://manpages.debian.org/epoll.7` (external)

### Pedagogical Links for Inclusivity

Link domain-specific terminology to external references (typically Wikipedia) even when
the concept seems "obvious." This makes documentation accessible to readers of all
backgrounds - not everyone comes from a CS degree or has the same experience level.

**Rule:** If a term has a formal definition that would help a newcomer understand the
docs, link it. The cost of an extra link is near zero; the cost of excluding a reader is
high.

```rust
// ✅ Good: Links pedagogical terms for inclusivity
//! This [design pattern] avoids all of this and allows async code to...
//! Resources are cleaned up via [RAII] when the guard is dropped.
//!
//! [design pattern]: https://en.wikipedia.org/wiki/Software_design_pattern
//! [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
```

```rust
// ❌ Bad: Assumes reader already knows these terms
//! This design pattern avoids all of this and allows async code to...
//! Resources are cleaned up via RAII when the guard is dropped.
```

**Common pedagogical link targets:**

| Term                 | URL                                                                    |
| -------------------- | ---------------------------------------------------------------------- |
| design pattern       | `https://en.wikipedia.org/wiki/Software_design_pattern`                |
| RAII                 | `https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization` |
| file descriptor      | `https://manpages.debian.org/open.2`                                   |
| dependency injection | `https://en.wikipedia.org/wiki/Dependency_injection`                   |
| inversion of control | `https://en.wikipedia.org/wiki/Inversion_of_control`                   |
| Actor model          | `https://en.wikipedia.org/wiki/Actor_model`                            |
| Reactor pattern      | `https://en.wikipedia.org/wiki/Reactor_pattern`                        |

> **Note:** The link source priority is also documented in `link-patterns.md`. This
> redundancy is intentional -SKILL.md content is loaded when the skill triggers, ensuring
> reliable application during doc generation. Supporting files require explicit reads and
> serve as detailed reference.

---

## Part 3: Constant Conventions

Use human-readable numeric literals for byte constants:

| Type                                  | Format       | Example          |
| ------------------------------------- | ------------ | ---------------- |
| **Bitmasks** (used in `&`, `\|`, `^`) | Binary       | `0b0110_0000`    |
| **Printable ASCII**                   | Byte literal | `b'['`           |
| **Non-printable bytes**               | Decimal      | `27`             |
| **Comments**                          | Show hex     | `// (1B in hex)` |

### ✅ Good: Human-Readable

```rust
/// ESC byte (1B in hex).
pub const ANSI_ESC: u8 = 27;

/// CSI bracket byte: `[` (91 decimal, 5B hex).
pub const ANSI_CSI_BRACKET: u8 = b'[';

/// Mask to convert control character to lowercase (60 in hex).
pub const CTRL_TO_LOWERCASE_MASK: u8 = 0b0110_0000;
```

### ❌ Bad: Hex Everywhere

```rust
pub const ANSI_ESC: u8 = 0x1B;
pub const ANSI_CSI_BRACKET: u8 = 0x5B;
pub const CTRL_TO_LOWERCASE_MASK: u8 = 0x60;
```

**For detailed conventions, see `constant-conventions.md` in this skill.**

---

## Part 4: Formatting

### Run cargo rustdoc-fmt

```bash
# Format specific file
cargo rustdoc-fmt path/to/file.rs

# Format all git-changed files
cargo rustdoc-fmt

# Format entire workspace
cargo rustdoc-fmt --workspace
```

**What it does:**

- Formats markdown tables with proper column alignment
- Converts inline links to reference-style
- Preserves code examples

**If not installed:**

```bash
cd build-infra && cargo install --path . --force
```

### Markdown Table Alignment

**Always use left-aligned columns** in markdown tables. This is the default and most
readable alignment for technical documentation.

#### Alignment Syntax

```markdown
| Left-aligned | Left-aligned | Left-aligned |
| :----------- | :----------- | :----------- |
| data         | data         | data         |
```

The `:` on the left side of the dashes indicates left alignment. While the `:` is optional
for left alignment (it's the default), **always include it explicitly** for consistency.

#### ✅ Good: Left-Aligned (Default)

```markdown
| Item Type | Pattern       | Example                      |
| :-------- | :------------ | :--------------------------- |
| Struct    | `A/An`        | `A thread-safe container...` |
| Trait     | `A trait for` | `A trait for creating...`    |
```

Renders as:

| Item Type | Pattern       | Example                      |
| :-------- | :------------ | :--------------------------- |
| Struct    | `A/An`        | `A thread-safe container...` |
| Trait     | `A trait for` | `A trait for creating...`    |

#### ❌ Avoid: Center or Right Alignment

```markdown
| Item Type | Pattern |           Example            |
| :-------: | ------: | :--------------------------: |
|  Struct   |  `A/An` | `A thread-safe container...` |
```

Center (`:---:`) and right (`---:`) alignment are harder to scan and rarely appropriate
for technical docs. Use them only when the content semantically requires it (e.g., numeric
columns that should right-align for decimal alignment).

#### Why Left-Align?

- **Scannability** - Eyes naturally start at the left margin
- **Consistency** - All tables look the same throughout the codebase
- **Prose readability** - Technical descriptions flow better left-to-right
- **Code snippets** - Backtick content is easier to read left-aligned

### Use `<kbd>` for Physical Keyboard Keystrokes

When documenting physical keyboard input in rustdoc comments or markdown (such as user key
presses, shortcut chords, or contrasting physical keys with terminal escape sequences),
**always use the HTML `<kbd>` tag** rather than raw backticks or plain text:

- `<kbd>Esc</kbd>`
- `<kbd>Enter</kbd>`
- `<kbd>Ctrl+C</kbd>`
- `<kbd>Alt</kbd>+<kbd>]</kbd>`
- `<kbd>Shift + Home</kbd>`

#### Why `<kbd>`?

1. **Native Rustdoc Styling**: Rustdoc's CSS includes dedicated rules for `<kbd>`
   (`border: solid 1px`, `border-radius: 3px`, `box-shadow: inset 0 -1px 0`, and
   theme-aware colors across Light, Dark, and Ayu themes). It renders with a distinct 3D
   rectangular keycap button appearance.
2. **Visual Contrast**: It creates an immediate visual distinction between:
    - **Physical keyboard keys** that human fingers press (<kbd>Alt</kbd>+<kbd>]</kbd>),
      and
    - **Terminal escape sequences or code bytes** emitted over the wire (`ESC ]`, `1B 5D`,
      `b"\x1b]"`).
3. **Consistency**: Aligns keyboard shortcut presentation across editor, dialog, readline,
   and parser modules.

### No `$` or LaTeX Math Delimiters

Do NOT use `$` or `$$` or `\(...\)` LaTeX math delimiters in rustdoc comments or chat
responses. They do not render in the user's UI or standard markdown viewers. Use standard
Markdown text, backticks (e.g., `[start, start+len)`), or code blocks instead.

### Verify Documentation Builds

```bash
./check.fish --quick-doc
# (runs: cargo doc --no-deps, directly to serving dir; fastest for iteration)
# Use --doc for final verification before commits (includes staging/sync)

./check.fish --test
# (runs: cargo test --doc)
```

> [!IMPORTANT] **Frequency Directive:** Do NOT run `./check.fish --quick-doc` or
> `./check.fish --test` after minor, isolated doc comment edits. Fast typechecking
> (`./check.fish --quick`) is sufficient for routine edits. Run `--quick-doc` and doctests
> only when:
>
> 1. Explicitly requested by the user (or running `/docs`).
> 2. Performing a dedicated documentation refactoring pass.
> 3. At final pre-commit verification before creating a commit or PR.

> [!TIP] **Run in a Subagent:** Building workspace documentation and running doctests can
> take 1 to 2+ minutes. Delegate these commands to a background subagent (`self`) with
> `Model: "inherit"` so the active conversation with the user is not blocked.

---

## Code Examples in Docs

**Golden Rule:** Don't use `ignore` unless absolutely necessary.

| Scenario                   | Use                                            |
| -------------------------- | ---------------------------------------------- |
| Example compiles and runs  | ` ``` ` (default)                              |
| Compiles but shouldn't run | ` ```no_run `                                  |
| Can't make it compile      | Link to real code instead                      |
| Macro syntax               | ` ```ignore ` with HTML comment explaining why |

### Linking to Test Modules and Functions

Workspace doc builds enable `--document-private-items` globally via `.cargo/config.toml`
(`[build] rustdocflags`), `check_docs.fish` (`RUSTDOCFLAGS`), and each crate's
`Cargo.toml` (`[package.metadata.docs.rs]`), alongside
`[workspace.lints.rustdoc] private_intra_doc_links = "allow"` in the root `Cargo.toml`.

Because private items and modules are documented directly across the workspace, production
modules do **not** use dual-arm `#[cfg(any(test, doc))]` shims:

- **Local production modules**: Use plain `mod` (e.g., `mod debug;` in
  `tui/src/tui/terminal_lib_backends/direct_to_ansi/mod.rs` and
  `mod input_device_public_api;` in
  `tui/src/tui/terminal_lib_backends/direct_to_ansi/input/mod.rs`).
- **Crate-internal production modules**: Use `pub(crate) mod` when sibling modules, tests,
  or `mod@crate::...` links need path access without exposing the module in the public API
  (e.g., `pub(crate) mod output;` and `#[cfg(target_os = "linux")] pub(crate) mod input;`
  in `direct_to_ansi/mod.rs`, and `pub(crate) mod input_device_impl;` in
  `direct_to_ansi/input/mod.rs`).
- **Test-only modules**: `--document-private-items` does **not** enable `cfg(test)`, so
  `#[cfg(test)]` modules are omitted from the AST during `cargo doc`. Keep a single-arm
  `#[cfg(any(test, doc))] pub(crate) mod ...;` guard on test-only modules (and single-arm
  `#[cfg(any(test, doc))]` on doc-only test stubs such as `integration_tests_stub` in
  `direct_to_ansi/input/mod.rs`), and keep `#[cfg_attr(not(doc), test)]` or
  `#[cfg_attr(not(doc), tokio::test)]` on linked test functions.

```rust
/// See [`test_example`] for actual usage.
///
/// [`test_example`]: crate::tests::test_example
```

Include a test-only module in the doc AST with single-arm `#[cfg(any(test, doc))]`:

```rust
#[cfg(any(test, doc))]
pub(crate) mod tests;
```

#### Platform-Specific Test Modules

**When you see this warning:**

> "unresolved link to `crate::path::test_module`"
>
> And the module is `#[cfg(test)]` only

**Don't give up on links**: Keep the test-only module in the doc AST with single-arm
`#[cfg(any(test, doc))]` and `pub(crate)` visibility instead of falling back to plain
text:

```rust
// Before (omitted when cargo doc runs without cfg(test)):
#[cfg(test)]
mod backend_tests;

// After (included in doc AST and crate tests, excluded from release binaries):
#[cfg(any(test, doc))]
pub(crate) mod backend_tests;
```

#### Cross-Platform Docs for Platform-Specific Code

Production modules that target a single platform simply keep their platform guard with
`mod` or `pub(crate) mod` (for example,
`#[cfg(target_os = "linux")] pub(crate) mod input;` in `direct_to_ansi/mod.rs`), without
dual-arm `#[cfg(any(test, doc))]` fallbacks.

For **test-only modules** that run on specific platforms (e.g., Linux) but should have
docs generated on **all platforms** (so developers on macOS can read them locally), keep a
single-arm `any(doc, ...)` guard:

```rust
// ❌ Broken: Docs won't generate on macOS!
#[cfg(all(target_os = "linux", any(test, doc)))]
pub(crate) mod linux_only_tests;

// ✅ Fixed: Docs generate on all platforms, tests run only on Linux (excluded from release)
#[cfg(any(doc, all(target_os = "linux", test)))]
pub(crate) mod linux_only_tests;
```

**Key insight:** The `doc` cfg flag does not override other conditions: it is just another
flag. Use `any(doc, ...)` on test-only modules to make documentation an **alternative
path**, not an additional requirement:

| Pattern                                    | Meaning                 | Docs on macOS? |
| :----------------------------------------- | :---------------------- | :------------- |
| `all(target_os = "linux", any(test, doc))` | Linux AND (test OR doc) | ❌ No          |
| `any(doc, all(target_os = "linux", test))` | doc OR (Linux AND test) | ✅ Yes         |

**Apply at all levels**: If linking to a nested test module, both parent and child
test-only modules need the single-arm `#[cfg(any(...))]` AST inclusion and `pub(crate)`
visibility. See `organize-modules` skill for complete patterns and examples.

#### ⚠️ Unix Dependency Caveat

The `cfg(any(doc, ...))` pattern on a test-only module assumes its code **compiles on all
platforms**. When a test-only module uses Unix-only APIs (e.g., `mio::unix::SourceFd`,
`signal_hook`, `std::os::fd::AsRawFd`), use `cfg(any(all(unix, doc), ...))` instead to
restrict doc builds to Unix platforms where the dependencies exist.

**Three-tier platform hierarchy for test-only cfg doc patterns:**

| Module dependencies                                   | Pattern                                        | Docs on Linux | Docs on macOS | Docs on Windows |
| :---------------------------------------------------- | :--------------------------------------------- | :------------ | :------------ | :-------------- |
| Platform-agnostic (pure Rust, cross-platform deps)    | `cfg(any(doc, ...))`                           | ✅            | ✅            | ✅              |
| Unix APIs (`mio::unix`, `signal_hook`, `std::os::fd`) | `cfg(any(all(unix, doc), ...))`                | ✅            | ✅            | excluded        |
| Linux-only APIs (hypothetical)                        | `cfg(any(all(target_os = "linux", doc), ...))` | ✅            | excluded      | excluded        |

**Example (Unix-restricted test module doc build):**

```rust
// Test-only module using mio::unix::SourceFd or signal_hook (Unix-only APIs).
// Dependencies in Cargo.toml are gated with cfg(unix).
// Doc builds are restricted to Unix where the dependencies exist; tests run on Linux.
#[cfg(any(all(unix, doc), all(target_os = "linux", test)))]
pub(crate) mod linux_pty_tests;
```

**Rule of thumb:** Match your `doc` cfg guard to your dependency's `cfg` guard. If the dep
uses `cfg(unix)`, gate docs with `all(unix, doc)`. If the dep uses
`cfg(target_os = "linux")`, gate docs with `all(target_os = "linux", doc)`. For production
modules (such as `input` in `direct_to_ansi/mod.rs`), use
`#[cfg(target_os = "linux")] pub(crate) mod input;` without dual-arm `doc` shims.

#### Cross-Platform Doctests with Platform-Specific APIs

When writing doctests (or doc code examples) that reference platform-specific APIs (such
as Linux-only `DirectToAnsiInputDevice` or `MioPollWorker`), **never downgrade the code
example to a generic mock or use ` ```ignore `**. Real types provide concrete value and
clickable intra-doc links for readers.

However, `cargo test --doc` executes across multiple operating systems (Linux, macOS,
Windows). If a doctest references Linux-only symbols at the root level, it will fail to
compile on Windows and macOS with unresolved import errors.

##### The `linux_only` Module Wrapper Pattern

To allow the doctest to showcase real Linux production types on Linux while cleanly
passing on non-Linux platforms (Windows and macOS), wrap the Linux-specific code in a
hidden module and conditionally re-export `main`:

````rust
/// ```no_run
/// # #[cfg(not(target_os = "linux"))]
/// # fn main() {}
/// # #[cfg(target_os = "linux")]
/// # use linux_only::main;
/// # #[cfg(target_os = "linux")]
/// # mod linux_only {
/// use r3bl_tui::{MioPollWorker, ok};
/// use r3bl_tui::core::resilient_reactor_thread::RRT;
///
/// // Global resources (static + const fn = singleton).
/// static SINGLETON: RRT<MioPollWorker> = RRT::new();
///
/// pub fn main() -> miette::Result<()> {
///     // Subscribe to get a guard that auto-manages the thread.
///     let guard = SINGLETON.try_subscribe(())?;
///     ok!()
/// }
/// # }
/// ```
````

##### For Macros and Non-Main Doctests

For macros like `generate_pty_test!` where the macro itself generates functions rather
than a `main` function:

````rust
//! ```no_run
//! # #[cfg(not(target_os = "linux"))]
//! # fn main() {}
//! # #[cfg(target_os = "linux")]
//! # fn main() {}
//! # #[cfg(target_os = "linux")]
//! # mod linux_only {
//! use r3bl_tui::{
//!     generate_pty_test, PtyTestMode, DirectToAnsiInputDevice,
//!     PtyPair, PtyTestChild, PtyTestContext
//! };
//! use std::io::{Write, BufRead};
//! fn process_terminal_events(_: &DirectToAnsiInputDevice) {}
//! generate_pty_test! {
//!     test_fn: interactive_input_parsing,
//!     controller: |context: PtyTestContext| {
//!         // ...
//!     },
//!     controlled: || {
//!         let mut input_device = DirectToAnsiInputDevice::new()
//!             .expect("Failed to initialize DirectToAnsiInputDevice");
//!         println!("CONTROLLED_READY");
//!         process_terminal_events(&input_device);
//!         std::process::exit(0);
//!     },
//!     mode: PtyTestMode::Raw,
//! }
//! # }
//! ```
````

##### Why This Works

1. **Clean Rendered Docs**: In rendered rustdoc HTML, all `#` lines are stripped. Readers
   only see the clean, real-world code featuring production types without platform-gating
   noise or mock boilerplate.
2. **Linux Type Verification**: On Linux, rustdoc compiles and runs the real
   `linux_only::main`, validating production types and preventing regressions.
3. **macOS & Windows Safety**: On non-Linux platforms, `rustc` compiles the trivial empty
   `fn main() {}`. Because `mod linux_only` is guarded by `#[cfg(target_os = "linux")]`,
   the compiler never evaluates or resolves the Linux-only imports, compiling in less than
   1 ms without errors.

---

## Checklist

Before committing documentation:

- [ ] Two-layer check applied: written in Rust `std` lib style first, with R3BL
      conventions layered on top
- [ ] Opening lines describe what the item IS (traits: "A trait for...", structs: "A/An X
      that...")
- [ ] First paragraph is separate (used as summary in module listings, IDE tooltips,
      search)
- [ ] Follow-up sentences use explicit subjects ("This trait...", "This struct...")
- [ ] Methods use third-person verbs (Creates, Returns, Checks - not Create, Return,
      Check)
- [ ] Terminal/wire-protocol/encoding/syscall acronyms backticked (`` `ANSI` ``,
      `` `PTY` ``, `` `VTE` ``, `` `UTF-8` ``) and linked when target exists
      (``[`VTE`]``); general prose initialisms (CLI, UI, API, URL, HTTP, JSON, JSONC, OS,
      CPU, ABI, AST, CST, UTC, SHA-256) kept as plain text
- [ ] Software product names backticked (`` `xterm` ``, `` `Alacritty` ``, `` `kitty` ``)
- [ ] No dashes, en dashes, or em dashes (`-`, `–`, or `—`, endash/emdash) used to connect
      sentences or clauses (use proper punctuation or separate sentences)
- [ ] Escape sequences use `ESC` notation in prose, not `\x1B` (exception: code/doctests)
- [ ] ASCII diagrams use font-safe Unicode (`■` `□` `→` `▼`) not emoji (`❌` `➡️` `⬇️`)
- [ ] Markdown tables use left-aligned columns (`:---`)
- [ ] Only `#` and `##` headings used (not `###` - use **bold** for sub-sections)
- [ ] High-level concepts at module/trait level (inverted pyramid)
- [ ] All links use reference-style with `crate::` paths
- [ ] All link definitions at bottom of comment blocks
- [ ] Link definitions > 90 chars use short explicit labels (``[`LongSymbol`][alias]`` ->
      `[alias]: crate::...`) so each definition stays on one line
- [ ] Constants use binary/byte literal/decimal (not hex)
- [ ] Hex shown in comments for cross-reference
- [ ] ANSI constants follow [Standardized Doc Template]
- [ ] Markdown tables formatted (`cargo rustdoc-fmt`)
- [ ] No broken links (`./check.fish --quick-doc`)
- [ ] Heading anchors updated after heading renames (fragment links are **not** validated
      by rustdoc)
- [ ] All code examples compile (`./check.fish --test`)

---

## Supporting Files

| File                       | Content                                        | When to Read                                                                        |
| -------------------------- | ---------------------------------------------- | ----------------------------------------------------------------------------------- |
| `link-patterns.md`         | Link source rubric + 15 detailed patterns      | Choosing local vs external links, modules, private types, test functions, fragments |
| `terminology-precision.md` | Full code lifecycle & generics terminology map | Ensuring precise use of "parameter", "argument", "declaration", etc.                |
| `constant-conventions.md`  | Full human-readable constants guide            | Writing byte constants, decision guide                                              |
| `examples.md`              | 5 production-quality doc examples              | Need to see inverted pyramid in action                                              |
| `rustdoc-formatting.md`    | cargo rustdoc-fmt deep dive                    | Installing, troubleshooting formatter                                               |

---

## Related Commands

| Command               | Purpose                                       |
| --------------------- | --------------------------------------------- |
| `/docs`               | Full documentation check (invokes this skill) |
| `/fix-intradoc-links` | Fix only link issues                          |
| `/fix-comments`       | Fix only constant conventions                 |
| `/fix-md-tables`      | Fix only markdown tables                      |

---

## Related Skills

- `check-code-quality`: Includes doc verification step
- `organize-modules`: Re-export chains, crate-internal `pub(crate) mod` visibility and doc
  links
- `run-clippy`: May suggest doc improvements
