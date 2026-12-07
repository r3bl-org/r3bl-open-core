---
name: concurrency-safety
description:
    Concurrency safety patterns for R3BL - Chain of Custody, Loud Lock Releases, and
    Ergonomic Atomics. Use when working with threads, locks, or atomics.
---

# Concurrency Safety Skill

Apply these principles to ensure thread safety, prevent deadlocks, and maintain
high-performance, predictable execution in multi-threaded code.

## When to Use

- Proactively when working with `Mutex`, `RwLock`, `Atomic`, or `Condvar`.
- When designing thread-safe modules like `Reactor`, `Monitor`, or `Engine`.
- When refactoring state management to use `AtomicU8Ext`.
- When troubleshooting deadlocks or race conditions.

## Core Principles

### 1. Scoped Access (Deadlock Prevention)

For simple shared state, use closure-based access to structurally prevent deadlocks by
making it impossible to hold a lock guard longer than necessary.

**Guidelines:**

- **Closure-Based Access**: Restrict state access to closures. The closure's scope _is_
  the lock's scope.
- **Recursion Detection**: Use recursion detection (Safety-First) to prevent
  terminal-hanging deadlocks. Panic with a clear message if a recursive lock is detected.
- **Performance Opt-out**: For hot paths, opt-out of recursion detection at compile-time
  for zero overhead.
- **Fail-Fast vs. Poison-Safe**: Use Fail-Fast (panic) for normal logic, but Poison-Safe
  (recover) for cleanup paths to avoid Double Panic Aborts.

### 2. Chain of Custody (Guard Passing)

For complex state machines requiring `Condvar`, ensure linear ownership of locks by
passing and returning `MutexGuard` by value.

**Guidelines:**

- Pass `MutexGuard` as a parameter to internal helper functions to guarantee they operate
  within an existing critical section.
- Return `MutexGuard` from state-reading closures (e.g., `read_state`) to force the caller
  to be intentional about the lock's lifetime.
- Avoid "Stale Guards" by ensuring the guard is either consumed or explicitly dropped.

### 3. Loud Lock Releases

Make critical section boundaries explicit and easy to audit by using `drop(guard)`.

**Guidelines:**

- **Explicit Release**: Always call `drop(guard)` immediately when a critical section
  ends, especially before function returns, macro calls, or long-running operations.
- **Auditability**: Explicit drops make it clear to reviewers (and the compiler) exactly
  where a lock is held, preventing accidental deadlocks during refactoring.
- **No Implicit Drops**: Do not rely on scope-based implicit drops for complex logic or
  when calling into external code/macros.

### 4. Friction as a Feature (Ergonomic API Design)

Design APIs that make it harder to mismanage concurrency.

**Guidelines:**

- **Type-Safe Subscriptions**: Use specific enums (like `SubscriptionStrategy`) instead of
  generic types to map thread states to execution paths at compile time.
- **Ergonomic Atomics**: Always use `AtomicU8Ext` (e.g., `get()`, `set()`, `increment()`)
  instead of raw `load()`/`store()` with manual `Ordering`.

### 5. Sealing RAII Guards, Singletons & Split-Borrowed Handles

Balance ergonomic field access (such as `tokio::select!` split-borrowing) and
documentation links without opening struct-literal construction holes.

**Guidelines:**

- **Do Not Make Internal Fields `pub` Just for Docs**: Workspace doc builds pass
  `--document-private-items` (see `organize-modules`), so private and `pub(crate)` fields
  resolve intra-doc links automatically. Remember that **`mod.rs` barrel exports
  (`pub use submodule::*;`) do NOT hide `pub` struct fields** on a re-exported
  `pub struct`.
- **Never Use Bare `pub struct Guard;` Unit Structs for RAII**: Defining an RAII guard as
  `pub struct RawModeGuard;` or `pub struct GlobalLogFileGuard;` also exports a public
  value literal, allowing any caller to write `drop(RawModeGuard)` and run `Drop` teardown
  without ever acquiring the resource. Always add a private zero-sized `_witness: Witness`
  field and tag the witness definition with
  `// XMARK: Witness token to prevent direct creation of struct bypassing the constructor.`.
- **Never Use `pub(super)` — Use `pub(in crate::<path>)`**: When restricting a guard
  constructor or witness field to an enclosing module (e.g.,
  `pub(in crate::core::log)`, `pub(in crate::core::resilient_reactor_thread)`), always
  write the explicit `pub(in crate::<path>)` path instead of `pub(super)` so readers can
  see the exact allowed module boundary at a glance.
- **Explain *Why* in Plain English on Sealed RAII Constructors and Guard Structs**:
  - For **sealed constructors** (`new()` / `try_new()`, including
    `pub(in crate::<path>)` helpers): document (1) what `Drop` teardown does, (2) why
    restricting creation prevents outside modules from triggering accidental teardown or
    creating an inert guard, and (3) which public entry point callers should use instead.
  - For **constructorless helper structs** with `pub` fields (like `InterruptOnDrop`):
    document on the struct itself why external code must not instantiate a standalone
    struct literal directly, and which enclosing constructor owns its creation.
- **Seal Split-Borrowed Handles with `_witness: Witness`**: When a concurrency/session
  handle (`AsyncPtySession`, `ReadlineAsyncContext`, `SubscriberGuard`,
  `DirectToAnsiInputDevice`, `PtyTestWatchdog`, `RRT`) genuinely needs `pub` fields for
  `tokio::select!` split-borrowing, macros, or direct receiver polling, add a private
  `_witness: Witness` field and tag `struct Witness;` with
  `// XMARK: Witness token to prevent direct creation of struct bypassing the constructor.`
  (see `design-philosophy`) so callers must go through `new` / `try_new` / `try_subscribe`
  and cannot bypass singleton claims, thread spawns, or channel pairing. Keep fields
  **private** when post-construction mutation would corrupt `Drop` or state invariants.

## Supporting Files

- `patterns.md` - Good and Bad examples of concurrency safety patterns.

## Related Skills

- `design-philosophy` - Core principles (Cognitive Load, Progressive Disclosure).
- `check-code-quality` - Includes concurrency safety in its final checklist.
