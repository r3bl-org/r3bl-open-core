// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Public API: [`DirectToAnsiInputDevice`].
//!
//! The main user-facing type for async terminal input. See
//! [`input_device_impl`] for internal implementation details.
//!
//! [`input_device_impl`]: super::input_device_impl

use super::{channel_types::{PollerEvent, SignalEvent, StdinEvent},
            input_device_impl::{InputSubscriberGuard, global_input_resource},
            mio_poller::MioPollWorkerCreateError};
use crate::{InputEvent,
            core::resilient_reactor_thread::{RRTEvent, SubscribeError},
            tui::DEBUG_DIRECT_TO_ANSI};
use std::fmt::Debug;
use tokio::sync::broadcast::error::RecvError;

/// Async input device for [`DirectToAnsi`] backend.
///
/// One of two real [`InputDevice`] backends (the other being [`CrosstermInputDevice`]).
/// Selected via [`TERMINAL_LIB_BACKEND`] on Linux; talks directly to the terminal using
/// [`ANSI`]/[`VT-100`] protocols without relying on [`crossterm`] for terminal I/O.
///
/// This **newtype** delegates to [`SINGLETON`] for [`std::io::Stdin`] reading and buffer
/// management. This process global singleton supports restart cycles with thread reuse
/// (fast path) to handle race conditions when apps rapidly create and drop input devices.
///
/// It manages asynchronous reading from terminal [`stdin`] via dedicated thread +
/// channel:
/// - [`stdin`] channel receiver (process global singleton, outlives device instances)
/// - Parsing happens in the reader thread using the [`more` flag pattern]
/// - [ESC key disambiguation]: waits for more bytes only when data is likely pending
/// - Dispatch to protocol parsers (keyboard, mouse, terminal events, [`UTF-8`])
///
/// # Architecture
///
/// This module provides cancel-safe async terminal input for a process, by bridging a
/// synchronous [`mio`]-based reader thread with async consumers via a [`broadcast`]
/// channel. It handles keyboard input (including [`ANSI`] escape sequences for arrow
/// keys, function keys, etc.) and terminal resize signals ([`SIGWINCH`]) reliably, even
/// over [`SSH`].
///
/// ## [Loosely Coupled And Strongly Coherent]
///
/// The [`broadcast`] channel **decouples** the reader thread from async consumers,
/// enabling independent lifecycle management:
/// - **Reuse existing thread** (fast path) when apps rapidly stop/start
/// - **Create new thread** when none exists or previous one terminated
/// - **Destroy thread** cleanly when no consumers need input
///
/// This decoupling also allows **multiple async consumers** to receive all input events
/// simultaneously—useful for debugging, logging, or event recording alongside the primary
/// TUI app consumer.
///
/// ## Why This Design? (Historical Context)
///
/// Our original "Tokio-heavy" approach created a [`DirectToAnsiInputDevice`] instance
/// on-demand, one-instance-per-app (which was not process-bound, rather it was bound to
/// each app-instance). It used:
/// - [`tokio::io::stdin()`] for input handling
/// - [`tokio::signal`] for [`SIGWINCH`] handling
///
/// ### The Problems
///
/// **This caused three problems that led us to the current design:**
///
/// 1. **UI freeze on resize.** [`Tokio's stdin`] uses a blocking threadpool. In the past,
///    in [`next()`], when [`tokio::select!`] canceled a [`tokio::io::stdin()`] read to
///    handle [`SIGWINCH`], the blocking read kept running in the background. The next
///    read conflicted with this "zombie" read leading to a UI freeze.
///
/// 2. **Dropped keystrokes.** Creating a new [`stdin`] handle lost access to data already
///    in the kernel buffer. When TUI "App A" exited and "App B" started, keystrokes typed
///    during the transition vanished. This was easily reproducible by:
///    - Running `cargo run --examples tui_apps`.
///    - Starting one app, exiting, **dropped keystrokes**, starting another, exit,
///      **dropped keystrokes**, starting another, and so on.
///
/// 3. **Flawed [`ESC`] detection over [`SSH`].** Our original approach had flawed logic
///    for distinguishing the [`ESC`] key from escape sequences (like `ESC [ A` for Up
///    Arrow). It worked locally but failed over [`SSH`]. We now use `more` flag heuristic
///    from [`crossterm`] (see [ESC Detection Limitations] in [`MaybeMore`]).
///
/// ### The Solution
///
/// A **process bound global singleton** with a dedicated reader thread that is the
/// **designated reader** of [`stdin`]. The thread uses [`mio::Poll`] to wait on both
/// [`stdin`] data and [`SIGWINCH`] signals.
///
/// <div class="warning">
///
/// **No exclusive access**: Any thread can call [`std::io::stdin()`] and read from it—
/// there is no OS or Rust mechanism to prevent this. If another thread reads from
/// [`stdin`], bytes will be stolen, causing interleaved reads that corrupt the input
/// stream and break the [`VT-100`] parser. See [No exclusive access] in
/// [`MioPollWorker`].
///
/// </div>
///
/// Although sync and blocking, [`mio`] is efficient. It uses OS primitives ([`epoll`] on
/// Linux, [`kqueue`] on BSD/macOS) that put the thread to sleep until data arrives,
/// consuming no CPU while waiting. See [How It Works] in [`MioPollWorker`] for details.
///
/// ```text
///     Process-bound Global Singleton                       Async Consumers
/// ┌─────────────────────────────────────┐           ┌─────────────────────────────┐
/// │ Sync Blocking (std::thread + mio)   │           │ Primary: TUI input handler  │
/// │                                     │           │ Optional: Debug logger      │
/// │ Designated reader of:               │           │ Optional: Event recorder    │
/// │   • stdin (not exclusive access!)   │           │                             │
/// │   • Parser state                    │           │                             │
/// │   • SIGWINCH watcher                │           │                             │
/// │                                     │ broadcast │                             │
/// │ sender.send(InputEvent)  ───────────┼──────► receiver.recv().await            │
/// │                                     │ channel   │ (cancel-safe, fan-out!)     │
/// └─────────────────────────────────────┘    │      └─────────────────────────────┘
///                                            ▼
///                                     Sync -> Async Bridge
/// ```
///
/// This solves the first two problems completely:
/// 1. **Cancel-safe**: Channel receive is truly async - no zombie reads
/// 2. **Data preserved**: Global state survives TUI app lifecycle transitions in the same
///    process.
///
/// To solve the third problem for [`ESC`] detection, we use the `more` flag heuristic
/// from [`crossterm`] (see [ESC Detection Limitations] in [`MaybeMore`]).
///
/// ## Architecture Overview
///
/// ```text
/// ┌─────────────────────────────────────────────────────────────────────────┐
/// │ SINGLETON (process-global RRT<MioPollWorker>, crate-internal)           │
/// │ internal:                                                               │
/// │  • mio-poller thread: holds sender, reads stdin, runs VT-100 parser     │
/// │ external:                                                               │
/// │  • stdin_receiver: broadcast receiver (async consumers recv() from here)│
/// └───────────────────────────────────────┬─────────────────────────────────┘
///                                         │
///            ┌────────────────────────────┴─────────────────────────┐
///            │                                                      │
/// ┌──────────▼──────────────────────┐       ┌──────────────────────▼──────────┐
/// │ DirectToAnsiInputDevice         │       │ InputSubscriberGuard clones     │
/// │   (unique device handle)        │       │   (replicated from a guard)     │
/// │   • Owns seed subscriber guard  │       │   • Logging / debugging         │
/// │   • Calls next()                │       │   • Broadcast fan-out consumers │
/// └─────────────────────────────────┘       └─────────────────────────────────┘
///
/// 🎉 Data preserved during transitions - same channel used throughout!
/// ```
///
/// The key insight: [`stdin`] handles must persist across device lifecycle boundaries.
/// Only one [`DirectToAnsiInputDevice`] can exist at a time. Additional consumers are
/// represented as replicated [`SubscriberGuard`] handles. All handles share the same
/// underlying channel and process-global reader resource.
///
/// See [`MioPollWorker`] for details on how the [`mio`] poller thread works, including
/// file descriptor handling, parsing, thread lifecycle, and [`ESC`] detection
/// limitations.
///
/// # Device Lifecycle
///
/// A single process can create and drop [`DirectToAnsiInputDevice`] instances repeatedly.
/// The global [`SINGLETON`] `static` persists, but the **thread** spawns and exits with
/// each app lifecycle:
///
/// ```text
/// ┌───────────────────────────────────────────────────────────────────────────────┐
/// │ PROCESS LIFETIME                                                              │
/// │                                                                               │
/// │ SINGLETON: RRT<MioPollWorker>                                                 │
/// │ (static persists; channel/state are reused across thread generations)         │
/// │                                                                               │
/// │ ═════════════════════════════════════════════════════════════════════════════ │
/// │                                                                               │
/// │ ┌───────────────────────────────────────────────────────────────────────────┐ │
/// │ │ TUI app A lifecycle                                                       │ │
/// │ │                                                                           │ │
/// │ │  1. DirectToAnsiInputDevice::try_new()                                    │ │
/// │ │  2. try_new() calls RRT::try_subscribe()                                  │ │
/// │ │  3. ThreadState::Stopped → Starting → Running                             │ │
/// │ │       • Initializes channel + shared_state monitor                        │ │
/// │ │       • Spawns mio-poller thread #1                                       │ │
/// │ │       • thread #1 owns MioPollWorker struct                               │ │
/// │ │  4. TUI app A runs, receiving events from receiver                        │ │
/// │ │  5. TUI app A exits → device dropped → receiver dropped                   │ │
/// │ │  6. Thread #1 detects 0 receivers → exits gracefully                      │ │
/// │ │  7. MioPollWorker::drop() → liveness = Terminated                         │ │
/// │ │                                                                           │ │
/// │ └───────────────────────────────────────────────────────────────────────────┘ │
/// │                                                                               │
/// │ ┌───────────────────────────────────────────────────────────────────────────┐ │
/// │ │ TUI app B lifecycle                                                       │ │
/// │ │                                                                           │ │
/// │ │  1. DirectToAnsiInputDevice::try_new()                                    │ │
/// │ │  2. try_new() calls RRT::try_subscribe()                                  │ │
/// │ │  3. ThreadState::Stopped → Starting → Running                             │ │
/// │ │       • Re-enters Running with a fresh worker/waker pair                  │ │
/// │ │       • Spawns mio-poller thread #2 (NOT the same as #1!)                 │ │
/// │ │       • thread #2 owns its own MioPollWorker struct                       │ │
/// │ │  4. TUI app B runs, receiving events from receiver                        │ │
/// │ │  5. TUI app B exits → device dropped → receiver dropped                   │ │
/// │ │  6. Thread #2 detects 0 receivers → exits gracefully                      │ │
/// │ │  7. MioPollWorker::drop() → liveness = Terminated                         │ │
/// │ │                                                                           │ │
/// │ └───────────────────────────────────────────────────────────────────────────┘ │
/// │                                                                               │
/// │ ... pattern repeats for App C, D, etc. ...                                    │
/// │                                                                               │
/// └───────────────────────────────────────────────────────────────────────────────┘
/// ```
///
/// **Key insight**: The [`mio_poller`] thread is NOT persistent across the lifetime of
/// the process. Each app lifecycle spawns a new thread generation. The RRT state machine
/// enables this by allowing [`try_new()`] to subscribe and spawn after prior exits.
///
/// ## Why Keystrokes Aren't Lost During Transitions
///
/// Given the [Device Lifecycle] above—where threads exit and restart between apps—a
/// natural question arises: **why don't keystrokes get lost during the transition?**
///
/// The historical problem (see [The Problems]) was that the old "Tokio-heavy" approach
/// created a new [`tokio::io::stdin()`] handle per app. When `App A` exited and `App B`
/// started, keystrokes typed during the transition vanished because
/// [`tokio::io::stdin()`] uses **application-level buffering**—when that handle is
/// dropped, its internal buffer is lost forever.
///
/// The current design provides **three layers of protection**:
///
/// | Layer                       | Protection Mechanism                                                                                           |
/// | :-------------------------- | :------------------------------------------------------------------------------------------------------------- |
/// | **Kernel buffer persists**  | Even after thread restart, unread bytes remain in the kernel's [`fd`] `0` buffer                               |
/// | **No app-level buffering**  | Direct [`std::io::Stdin`] reads with immediate parsing—no internal buffer to lose                              |
/// | **Fast-path reuse**         | If new app subscribes before thread exits, existing thread continues; see [`pty_mio_poller_thread_reuse_test`] |
///
/// ### Data Flow During App Switching
///
/// ```text
/// ┌──────────────────────────────────────────────────────────────────────────────┐
/// │ App A exits, drops receiver                                                  │
/// │   • SubscriberGuard::drop() calls waker..wake_and_unblock_dedicated_thread() │
/// │   • Thread may continue running (fast) OR exit (slow)                        │
/// └──────────────────────────────┬───────────────────────────────────────────────┘
///                                │
/// ┌──────────────────────────────▼───────────────────────────────────────────────┐
/// │ User types keystrokes during transition                                      │
/// │   • Bytes arrive in kernel stdin buffer (fd 0)                               │
/// │   • If thread still running: reads immediately, sends to channel             │
/// │   • If thread exited: kernel buffer holds bytes until new thread reads       │
/// └──────────────────────────────┬───────────────────────────────────────────────┘
///                                │
/// ┌──────────────────────────────▼───────────────────────────────────────────────┐
/// │ App B starts, calls DirectToAnsiInputDevice::try_new()                       │
/// │   • RRT::try_subscribe() checks thread state                                 │
/// │   • If Running: reuses existing thread (no gap in reading)                   │
/// │   • If Stopped: spawns new thread → reads kernel buffer → no data loss       │
/// └──────────────────────────────────────────────────────────────────────────────┘
/// ```
///
/// The key insight: the **kernel's [`stdin`] buffer for [`fd`] `0` persists** regardless
/// of which thread is reading. Unlike the application-level buffer in
/// [`tokio::io::stdin()`], the kernel buffer survives handle creation/destruction. When a
/// new thread calls [`std::io::stdin()`], it gets a handle to the **same kernel buffer**
/// containing any unread bytes.
///
/// ## Call Chain (fallible + handle-first)
///
/// ```text
/// DirectToAnsiInputDevice::try_new()                  (fallible)
///     ├─► claim_and_assert()                          (singleton gate)
///     └─► SINGLETON.try_subscribe()?                  (may spawn/restart thread)
///         └─► return Self { subscriber_guard }
///
/// DirectToAnsiInputDevice::try_subscribe()            (fallible, handle-first)
///     └─► self.subscriber_guard.try_subscribe()?      (replicate from handle)
///
/// DirectToAnsiInputDevice::next()
///     └─► self.subscriber_guard.receiver.recv().await
/// ```
///
/// **Key points:**
/// - [`DirectToAnsiInputDevice`] is a newtype holding [`SubscriberGuard`]
/// - Global state ([`SINGLETON`]) persists across handle lifetimes
/// - Eager subscription - each device subscribes at construction time in [`try_new()`]
/// - Handle-first fan-out - clone additional subscribers from existing guards
/// - Fallible APIs - callers handle subscription setup failures explicitly
///
/// # Full I/O Pipeline
///
/// This device sits in the backend executor layer, bridging raw I/O to the protocol
/// parser, then converting protocol IR to the public API:
///
/// ```text
/// ┌───────────────────────────────────────────────────────────────────┐
/// │ Raw ANSI bytes: "1B[A" (hex)                                      │
/// │ std::io::stdin in mio-poller thread (SINGLETON)                   │
/// └────────────────────────────┬──────────────────────────────────────┘
///                              │
/// ┌────────────────────────────▼──────────────────────────────────────┐
/// │ mio-poller thread (input_device.rs)                               │
/// │   • mio::Poll waits on stdin data + SIGWINCH signals              │
/// │   • Parses bytes using `more` flag for ESC disambiguation         │
/// │   • Applies paste state machine                                   │
/// │   • Sends InputEvent through broadcast channel                    │
/// │                                                                   │
/// │ vt_100_terminal_input_parser/ (Protocol Layer - IR)               │
/// │   try_parse_input_event() dispatches to:                          │
/// │   ├─ parse_keyboard_sequence() → VT100InputEventIR::Keyboard      │
/// │   ├─ parse_mouse_sequence()    → VT100InputEventIR::Mouse         │
/// │   ├─ parse_terminal_event()    → VT100InputEventIR::Focus/Resize  │
/// │   └─ parse_utf8_text()         → VT100InputEventIR::Keyboard      │
/// │                                                                   │
/// │ protocol_conversion.rs (IR → Public API)                          │
/// │   convert_input_event()           VT100InputEventIR → InputEvent  │
/// │   convert_key_code_to_keypress()  VT100KeyCodeIR → KeyPress       │
/// └────────────────────────────┬──────────────────────────────────────┘
///                              │ broadcast channel
/// ┌────────────────────────────▼──────────────────────────────────────┐
/// │ THIS DEVICE: DirectToAnsiInputDevice (Backend Executor)           │
/// │   • Zero-sized handle struct (delegates to SINGLETON)             │
/// │   • Receives pre-parsed InputEvent from channel                   │
/// │   • Resize events carry Size directly (queried at signal time)    │
/// └────────────────────────────┬──────────────────────────────────────┘
///                              │
/// ┌────────────────────────────▼──────────────────────────────────────┐
/// │ Public API (Application Layer)                                    │
/// │   InputEvent::Keyboard(KeyPress)                                  │
/// │   InputEvent::Mouse(MouseInput)                                   │
/// │   InputEvent::Resize(Size)                                        │
/// │   InputEvent::Focus(FocusEvent)                                   │
/// │   InputEvent::BracketedPaste(String)                              │
/// │   InputEvent::Shutdown(ShutdownReason)                            │
/// └───────────────────────────────────────────────────────────────────┘
/// ```
///
/// For details on thread lifecycle (spawn/exit/relaunch), see the [Device Lifecycle]
/// section above.
///
/// # Data Flow Diagram
///
/// Here's the complete data flow for [`next()`]:
///
/// ```text
/// ┌───────────────────────────────────────────────────────────────────────────┐
/// │ 0. DirectToAnsiInputDevice::try_new() called                              │
/// │    └─► try_subscribe() (eager, at construction time)                      │
/// │        └─► If no thread running: spawns mio-poller thread                 │
/// │                                                                           │
/// │ 1. next() called                                                          │
/// │    └─► Loop: stdin_receiver.recv().await                                  │
/// │         ├─► Event(e) → return e                                           │
/// │         ├─► Resize(size) → return InputEvent::Resize(size)                │
/// │         └─► Eof/Error → return None                                       │
/// └───────────────────────────────────▲───────────────────────────────────────┘
///                                     │ broadcast channel
/// ┌───────────────────────────────────┴─────────────────────────────────────────┐
/// │ 2. mio-poller thread                                                        │
/// │    std::thread::spawn("mio-poller")                                         │
/// │                                                                             │
/// │    Uses mio::Poll to wait on stdin data + SIGWINCH signals:                 │
/// │    ┌─────────────────────────────────────────────────────────────────────┐  │
/// │    │ loop {                                                              │  │
/// │    │   poll.poll(&mut events, None)?;           // Wait for stdin/signal │  │
/// │    │   let bytes_read = stdin.read(&mut buffer)?;    // Read avail bytes │  │
/// │    │   let maybe_more =                                                  │  │
/// │    │     MaybeMore::from_read_count(bytes_read, STDIN_READ_BUFFER_SIZE); │  │
/// │    │   parser.process_incoming_bytes(&buffer[..bytes_read], maybe_more); │  │
/// │    │   for event in parser { sender.send(Event(event))?; }               │  │
/// │    │ }                                                                   │  │
/// │    └─────────────────────────────────────────────────────────────────────┘  │
/// │    See module docs for thread lifecycle (exits when all receivers drop)     │
/// └─────────────────────────────────────────────────────────────────────────────┘
/// ```
///
/// # Underlying Protocol Parser
///
/// - [`vt_100_terminal_input_parser`]: The protocol parser that converts raw bytes to
///   [`VT100InputEventIR`]. This device calls [`try_parse_input_event`] to perform the
///   actual parsing.
///
/// # [`ESC`] Key Disambiguation ([`crossterm`] `more` flag pattern)
///
/// **The Problem**: Distinguishing [`ESC`] key presses from escape sequences (e.g., Up
/// Arrow = `ESC [ A`). When we see a lone `0x1B` byte, is it the [`ESC`] key or the start
/// of an escape sequence?
///
/// **The Solution**: We use [`crossterm`]'s `more` flag pattern - a clever heuristic
/// based on read buffer fullness:
///
/// ```text
/// let bytes_read = stdin.read(&mut buffer)?; // Read available bytes
/// let more = bytes_read == STDIN_READ_BUFFER_SIZE; // true if buffer was filled completely
///
/// // In parser:
/// if buffer == [ESC] && more {
///     return None;  // Wait for more bytes (likely escape sequence)
/// } else if buffer == [ESC] && !more {
///     return ESC key;  // No more data, user pressed ESC
/// }
/// ```
///
/// ## How It Works
///
/// - **`more = true`**: Read filled the entire buffer, meaning more data is likely
///   waiting in the kernel buffer. Wait before deciding—this [`ESC`] is probably the
///   start of an escape sequence.
/// - **`more = false`**: Read returned fewer bytes than buffer size, meaning we've
///   drained all available input. A lone [`ESC`] is the [`ESC`] key.
///
/// ## Why This Works
///
/// Terminal emulators send escape sequences atomically in a single `write()` [`syscall`].
/// When you press Up Arrow, the terminal sends `ESC [ A` (3 bytes) together. The kernel
/// buffers these bytes, and our `read()` typically gets all of them at once.
///
/// ```text
/// User presses Up Arrow
///   ↓
/// Terminal: write(stdout, "1B[A" (hex), 3)  ← One syscall, 3 bytes
///   ↓
/// Kernel buffer: [1B, 5B, 41]               ← All bytes arrive together
///   ↓
/// stdin.read() → 3 bytes                    ← We get all 3 bytes
///   ↓
/// more = (3 == 1024) = false                ← Buffer not full
///   ↓
/// Parser sees [ESC, '[', 'A']               → Up Arrow event ✓
/// ```
///
/// ## SSH and High-Latency Connections
///
/// Over high-latency or jittery SSH connections, TCP packet fragmentation can split
/// multi-byte escape sequences across separate read operations:
/// - **Split After Prefix**: If fragmentation occurs after `ESC [` or `ESC ]`, the parser
///   recognizes an incomplete sequence and successfully reassembles it across `read()`
///   calls.
/// - **Split Immediately After [`ESC`]**: If a lone [`ESC`] byte arrives in a packet
///   smaller than 1024 bytes, the stream appears drained and [`ESC`] is emitted
///   immediately (the zero-latency trade-off).
///
/// See [ESC Detection Limitations] in [`MaybeMore`] for the complete architectural
/// breakdown of all three packet fragmentation scenarios.
///
/// ## Attribution
///
/// This pattern is adapted from [`crossterm`]'s `mio.rs` implementation. See the
/// [Architecture] section above for details on our [`mio`]-based architecture.
///
/// We looked at [`crossterm`] source code for design inspiration:
/// 1. **Global state pattern**: [`crossterm`] uses a global [`INTERNAL_EVENT_READER`]
///    that holds the `tty` file descriptor and event buffer, ensuring data in the kernel
///    buffer is not lost when [`EventStream`] instances are created and dropped. And we
///    have the same global singleton pattern here.
/// 2. **[`mio`]-based polling**: Their [`mio.rs`] uses [`mio::Poll`] with
///    [`signal-hook-mio`] for [`SIGWINCH`] and we do the same.
/// 3. **[`ESC`] disambiguation**: The `more` flag heuristic for distinguishing [`ESC`]
///    key from escape sequences without timeouts. We inherit both its benefits (zero
///    latency) and limitations (see [ESC Detection Limitations] in [`MaybeMore`]).
/// 4. **Process-lifetime cleanup**: They rely on OS cleanup at process exit rather than
///    explicit thread termination, and so do we.
///
/// # Drop behavior
///
/// When this device is dropped:
/// 1. [`super::at_most_one_instance_assert::release()`] is called, allowing a new device
///    to be created.
/// 2. Rust's drop glue drops [`Self::subscriber_guard`], triggering [`SubscriberGuard`
///    drop behavior] (thread lifecycle protocol).
///
/// For the complete lifecycle diagram including the [race condition] where a fast
/// subscriber can reuse the existing thread, see the [inherent race condition] docs.
///
/// [`ANSI`]: https://en.wikipedia.org/wiki/ANSI_escape_code
/// [`broadcast`]: tokio::sync::broadcast
/// [`crossterm`]: crossterm
/// [`CrosstermInputDevice`]: crate::crossterm_backend::CrosstermInputDevice
/// [`DirectToAnsi`]: mod@crate::direct_to_ansi
/// [`epoll`]: https://manpages.debian.org/epoll.7
/// [`ESC`]: crate::EscSequence
/// [`EventStream`]: crossterm::event::EventStream
/// [`fd`]: https://manpages.debian.org/open.2
/// [`InputDevice`]: crate::InputDevice
/// [`INTERNAL_EVENT_READER`]:
///     https://github.com/crossterm-rs/crossterm/blob/0.29/src/event.rs#L149
/// [`kqueue`]: https://en.wikipedia.org/wiki/Kqueue
/// [`MaybeMore`]: crate::core::ansi::vt_100_terminal_input_parser::MaybeMore
/// [`mio.rs`]:
///     https://github.com/crossterm-rs/crossterm/blob/0.29/src/event/source/unix/mio.rs
/// [`mio::Poll`]: mio::Poll
/// [`mio_poller`]: super::mio_poller
/// [`mio`]: mio
/// [`MioPollWorker`]: super::mio_poller::MioPollWorker
/// [`more` flag pattern]: Self#esc-key-disambiguation-crossterm-more-flag-pattern
/// [`next()`]: Self::next
/// [`pty_mio_poller_thread_reuse_test`]:
///     crate::vt_100_terminal_input_parser::vt_100_parser_integration_tests::pty_mio_poller_thread_reuse_test
/// [`signal-hook-mio`]: signal_hook_mio
/// [`SIGWINCH`]: signal_hook::consts::SIGWINCH
/// [`SINGLETON`]: super::input_device_impl::global_input_resource::SINGLETON
/// [`SSH`]: https://en.wikipedia.org/wiki/Secure_Shell
/// [`std::io::stdin()`]: std::io::stdin
/// [`std::io::Stdin`]: std::io::Stdin
/// [`stdin`]: std::io::stdin
/// [`SubscriberGuard` drop behavior]: crate::SubscriberGuard#drop-behavior
/// [`SubscriberGuard`]: crate::SubscriberGuard
/// [`super::at_most_one_instance_assert::release()`]:
///     super::at_most_one_instance_assert::release
/// [`syscall`]: https://manpages.debian.org/syscalls.2
/// [`TERMINAL_LIB_BACKEND`]: crate::tui::TERMINAL_LIB_BACKEND
/// [`Tokio's stdin`]: tokio::io::stdin
/// [`tokio::io::stdin()`]: tokio::io::stdin
/// [`tokio::select!`]: tokio::select
/// [`tokio::signal`]: tokio::signal
/// [`try_new()`]: Self::try_new
/// [`try_parse_input_event`]: crate::vt_100_terminal_input_parser::try_parse_input_event
/// [`try_subscribe()`]: crate::RRT::try_subscribe
/// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
/// [`VT-100`]: https://vt100.net/docs/vt100-ug/chapter3.html
/// [`VT100InputEventIR`]: crate::vt_100_terminal_input_parser::VT100InputEventIR
/// [`vt_100_terminal_input_parser`]: mod@crate::vt_100_terminal_input_parser
/// [Architecture]: Self#architecture
/// [Device Lifecycle]: Self#device-lifecycle
/// [ESC Detection Limitations]:
///     crate::core::ansi::vt_100_terminal_input_parser::MaybeMore
/// [ESC key disambiguation]: Self#esc-key-disambiguation-crossterm-more-flag-pattern
/// [How It Works]: super::mio_poller#how-it-works
/// [inherent race condition]:
///     crate::core::resilient_reactor_thread#race-conditions-handled
/// [Loosely Coupled And Strongly Coherent]:
///     https://developerlife.com/2015/11/05/loosely-coupled-strongly-coherent/
/// [No exclusive access]: super::mio_poller#no-exclusive-access
/// [race condition]: crate::core::resilient_reactor_thread#race-conditions-handled
/// [The Problems]: Self#the-problems
pub struct DirectToAnsiInputDevice {
    /// This device's subscription to the global input broadcast channel.
    ///
    /// Initialized eagerly in [`try_new()`] to ensure the thread sees a receiver if one
    /// is needed. This is critical for correct thread lifecycle management: if a device
    /// is dropped and a new one created "immediately", the new device's subscription
    /// must be visible to the thread when it checks [`receiver_count()`].
    ///
    /// Uses [`InputSubscriberGuard`] to wake the [`mio_poller`] thread when dropped,
    /// allowing thread lifecycle management.
    ///
    /// [`InputSubscriberGuard`]: super::input_device_impl::InputSubscriberGuard
    /// [`mio_poller`]: crate::direct_to_ansi::input::mio_poller
    /// [`receiver_count()`]: tokio::sync::broadcast::Sender::receiver_count
    /// [`try_new()`]: Self::try_new
    pub subscriber_guard: InputSubscriberGuard,

    /// Zero-sized witness enforcing singleton construction via [`Self::try_new`].
    _witness: Witness,
}

/// Zero-sized private token preventing struct-literal construction of
/// [`DirectToAnsiInputDevice`] outside [`DirectToAnsiInputDevice::try_new`].
struct Witness;

impl DirectToAnsiInputDevice {
    /// Creates the input device.
    ///
    /// # Singleton Semantics
    ///
    /// Only ONE [`DirectToAnsiInputDevice`] can exist at a time. There is only one
    /// [`stdin`], so having multiple "devices" is semantically incorrect.
    ///
    /// Construction is sealed to [`try_new()`] so callers cannot build a struct literal
    /// directly, bypass the singleton assertion, or trigger [`Drop`] (which releases the
    /// singleton claim and drops `subscriber_guard`) without owning the singleton.
    ///
    /// For additional receivers, use [`try_subscribe()`] (fallible) to get an
    /// [`InputSubscriberGuard`], then replicate from that guard using
    /// [`InputSubscriberGuard::try_subscribe()`].
    ///
    /// # Errors
    ///
    /// This API is intentionally fallible ("total honesty"). It returns
    /// [`SubscribeError`] when OS resource allocation fails during subscription to the
    /// global input thread.
    ///
    /// # Panics
    ///
    /// Panics if called while another device exists. The panic message guides you to the
    /// fallible guard-replication path (`try_subscribe()` then
    /// [`InputSubscriberGuard::try_subscribe()`]).
    ///
    /// # Thread Lifecycle
    ///
    /// Creates the [`mio_poller`] thread **eagerly** if it doesn't exist. This is
    /// critical for correct lifecycle: if `device A` is dropped and `device B` is created
    /// immediately, then the `device B` subscription must be visible to the thread when
    /// it checks [`receiver_count()`] (before it decides to exit). See the [race
    /// condition documentation] in [`SubscriberGuard`] for details.
    ///
    /// [`InputSubscriberGuard::try_subscribe()`]:
    ///     super::input_device_impl::InputSubscriberGuard::try_subscribe
    /// [`mio_poller`]: crate::direct_to_ansi::input::mio_poller
    /// [`receiver_count()`]: tokio::sync::broadcast::Sender::receiver_count
    /// [`stdin`]: std::io::stdin
    /// [`SubscribeError`]: crate::core::resilient_reactor_thread::SubscribeError
    /// [`SubscriberGuard`]: super::input_device_impl::InputSubscriberGuard
    /// [`try_new()`]: Self::try_new
    /// [`try_subscribe()`]: Self::try_subscribe
    /// [race condition documentation]:
    ///     super::input_device_impl::InputSubscriberGuard#race-condition-and-correctness
    pub fn try_new() -> Result<Self, SubscribeError<MioPollWorkerCreateError>> {
        super::at_most_one_instance_assert::claim_and_assert();
        match global_input_resource::SINGLETON.try_subscribe(()) {
            Ok(subscriber_guard) => Ok(Self {
                subscriber_guard,
                _witness: Witness,
            }),
            Err(err) => {
                super::at_most_one_instance_assert::release();
                Err(err)
            }
        }
    }

    /// Gets an additional subscriber (async consumer) by replicating this device's
    /// existing guard (handle-first path).
    ///
    /// Use this for logging, debugging, or multiple concurrent consumers. Each
    /// subscriber independently receives all input events. When dropped, notifies
    /// the [`mio_poller`] thread to check if it should exit.
    ///
    /// This is a convenience wrapper around [`InputSubscriberGuard::try_subscribe()`]. It
    /// is intentionally capability-gated by `&self`: you can only call
    /// [`try_subscribe()`] after successfully creating the primary device via
    /// [`try_new()`].
    ///
    /// # Recovery Guidance
    ///
    /// This method clones from an existing handle; it does not establish a new singleton
    /// ownership claim. If the input thread has shut down and you received
    /// [`InputEvent::Shutdown`], allocate a fresh device with [`try_new()`] to re-enter
    /// the full subscription path.
    ///
    /// See [`pty_mio_poller_subscribe_test`] for integration tests demonstrating
    /// broadcast semantics (both device and subscriber receive the same events).
    ///
    /// # Errors
    ///
    /// Returns [`SubscribeError`] if the shared state lock is poisoned while cloning.
    ///
    /// [`InputEvent::Shutdown`]: crate::InputEvent::Shutdown
    /// [`InputSubscriberGuard::try_subscribe()`]:
    ///     super::input_device_impl::InputSubscriberGuard::try_subscribe
    /// [`mio_poller`]: super::mio_poller
    /// [`pty_mio_poller_subscribe_test`]:
    ///     crate::vt_100_terminal_input_parser::vt_100_parser_integration_tests::pty_mio_poller_subscribe_test
    /// [`SubscribeError`]: crate::core::resilient_reactor_thread::SubscribeError
    /// [`try_new()`]: Self::try_new
    /// [`try_subscribe()`]: Self::try_subscribe
    pub fn try_subscribe(
        &self,
    ) -> Result<InputSubscriberGuard, SubscribeError<MioPollWorkerCreateError>> {
        self.subscriber_guard.try_subscribe(())
    }

    /// Read the next input event asynchronously.
    ///
    /// # Returns
    ///
    /// `None` if [`stdin`] is closed ([`EOF`]). Or [`InputEvent`] variants for:
    /// - **Keyboard**: Character input, arrow keys, function keys, modifiers (with 0ms
    ///   [`ESC`] latency)
    /// - **Mouse**: Clicks, drags, motion, scrolling with position and modifiers
    /// - **Resize**: Terminal window size change (rows, cols)
    /// - **Focus**: Terminal gained/lost focus
    /// - **Paste**: [`Bracketed paste`] mode text
    /// - **Terminal color**: Terminal foreground, background, and palette color reports
    /// - **Shutdown**: The RRT framework shut down the input thread ([`RestartPolicy`]
    ///   exhausted or panic caught). See [`ShutdownReason`] for details.
    ///
    /// # Usage
    ///
    /// This method is called once by the main event loop of the program using this
    /// [`InputDevice`] and this [`DirectToAnsiInputDevice`] struct is persisted for the
    /// entire lifetime of the program's event loop. Typical usage pattern:
    ///
    /// ```no_run
    /// #[cfg(target_os = "linux")]
    /// fn main() -> miette::Result<()> { tokio::runtime::Runtime::new().expect("conversion error").block_on(async_main()) }
    /// #[cfg(target_os = "linux")]
    /// async fn async_main() -> miette::Result<()> {
    /// use r3bl_tui::{DirectToAnsiInputDevice, ok, InputEvent};
    /// use tokio::signal;
    ///
    /// // Create device once at startup, reuse until program exit
    /// let mut input_device = DirectToAnsiInputDevice::try_new()?;
    /// let mut sigint = signal::unix::signal(signal::unix::SignalKind::interrupt())
    ///     .map_err(|e| miette::miette!("Failed to setup signal handler: {}", e))?;
    ///
    /// // Main event loop - handle multiple concurrent event sources with tokio::select!
    /// loop {
    ///     tokio::select! {
    ///         // Handle terminal input events
    ///         input_event = input_device.next() => {
    ///             match input_event {
    ///                 Some(InputEvent::Keyboard(key_press)) => {
    ///                     // Handle keyboard input
    ///                 }
    ///                 Some(InputEvent::Mouse(mouse_input)) => {
    ///                     // Handle mouse input
    ///                 }
    ///                 Some(InputEvent::Resize(size)) => {
    ///                     // Handle terminal resize
    ///                 }
    ///                 Some(InputEvent::BracketedPaste(text)) => {
    ///                     // Handle bracketed paste
    ///                 }
    ///                 Some(InputEvent::Focus(_)) => {
    ///                     // Handle focus events
    ///                 }
    ///                 Some(InputEvent::TerminalColorReport(_color_report)) => {
    ///                     // Handle terminal color query report
    ///                 }
    ///                 Some(InputEvent::Shutdown(reason)) => {
    ///                     // Input thread shut down (restart policy exhausted or panic).
    ///                     // Exit or try re-subscribing.
    ///                     eprintln!("Input thread shutdown: {reason:?}");
    ///                     break;
    ///                 }
    ///                 None => {
    ///                     // stdin closed (EOF) - signal program to exit
    ///                     break;
    ///                 }
    ///             }
    ///         }
    ///         // Handle system signals (e.g., Ctrl+C)
    ///         _ = sigint.recv() => {
    ///             eprintln!("Received SIGINT, shutting down...");
    ///             break;
    ///         }
    ///         // Handle other concurrent tasks as needed
    ///         // _ = some_background_task => { ... }
    ///     }
    /// }
    /// ok!()
    /// }
    /// #[cfg(not(target_os = "linux"))]
    /// fn main() {}
    /// ```
    ///
    /// **Key points about the code above:**
    /// - The device can be **created and dropped multiple times** - the process-global
    ///   [`SINGLETON`], its broadcast channel, and the kernel's [`stdin`] buffer all
    ///   persist across device lifetimes.
    /// - This method is **called repeatedly** by the async main event loop to get input
    ///   events as they arrive.
    /// - Returns [`None`] when [`stdin`] is closed (program should exit).
    ///
    /// # Implementation
    ///
    /// Async loop receiving pre-parsed events:
    /// 1. Check event queue for buffered events (from previous reads)
    /// 2. Wait for events from [`stdin`] reader channel (yields until data ready)
    /// 3. Apply paste state machine and return event
    ///
    /// # Event Parsing & Disambiguation
    ///
    /// Events arrive fully parsed from the reader thread via
    /// [`ChunkFramer`]. See [ESC key disambiguation] and [`MaybeMore`]
    /// for details on zero-latency [`ESC`] detection.
    ///
    /// # Cancel Safety
    ///
    /// This method is cancel-safe. The internal broadcast channel receive
    /// ([`tokio::sync::broadcast::Receiver::recv`]) is truly cancel-safe: if canceled,
    /// the data remains in the channel for the next receive.
    ///
    /// See the [Architecture] section for why we use a dedicated thread with
    /// [`mio::Poll`] and channel instead of [`tokio::io::stdin()`] (which is NOT
    /// cancel-safe).
    ///
    /// # Panics
    ///
    /// Panics if called after [`Drop`] has already been invoked (internal invariant).
    ///
    /// [`Bracketed paste`]: https://en.wikipedia.org/wiki/Bracketed-paste
    /// [`ChunkFramer`]: crate::core::ansi::vt_100_terminal_input_parser::ChunkFramer
    /// [`EOF`]: https://en.wikipedia.org/wiki/End-of-file
    /// [`ESC`]: crate::EscSequence
    /// [`InputDevice::next()`]: crate::InputDevice::next
    /// [`InputDevice`]: crate::InputDevice
    /// [`MaybeMore`]: crate::core::ansi::vt_100_terminal_input_parser::MaybeMore
    /// [`mio::Poll`]: mio::Poll
    /// [`RestartPolicy`]: crate::RestartPolicy
    /// [`Self::next()`]: Self::next
    /// [`ShutdownReason`]: crate::ShutdownReason
    /// [`SINGLETON`]: super::input_device_impl::global_input_resource::SINGLETON
    /// [`stdin`]: std::io::stdin
    /// [`tokio::io::stdin()`]: tokio::io::stdin
    /// [`tokio::sync::broadcast::Receiver::recv`]: tokio::sync::broadcast::Receiver::recv
    /// [Architecture]: Self#architecture
    /// [ESC key disambiguation]: Self#esc-key-disambiguation-crossterm-more-flag-pattern
    pub async fn next(&mut self) -> Option<InputEvent> {
        // Receiver was subscribed eagerly in try_new() - just use it.
        let subscriber_guard = &mut self.subscriber_guard;

        // Wait for fully-formed InputEvent instances through the broadcast channel.
        loop {
            let poller_rx_result = subscriber_guard.receiver.recv().await;

            let rrt_event = match poller_rx_result {
                // Got a message from the channel.
                Ok(msg) => msg,
                // The sender was dropped.
                Err(RecvError::Closed) => {
                    // Channel closed - reader thread exited.
                    return None;
                }
                // This receiver fell behind and messages were dropped.
                Err(RecvError::Lagged(skipped)) => {
                    // This receiver fell behind - some messages were dropped.
                    // Log and continue from the current position.
                    DEBUG_DIRECT_TO_ANSI.then(|| {
                        tracing::warn!(
                            "DirectToAnsiInputDevice: receiver lagged, skipped {skipped} messages"
                        );
                    });
                    continue;
                }
            };

            match rrt_event {
                RRTEvent::Worker(poller_event) => match poller_event {
                    PollerEvent::Stdin(StdinEvent::Input(event)) => {
                        return Some(event);
                    }
                    PollerEvent::Stdin(StdinEvent::Eof | StdinEvent::Error) => {
                        return None;
                    }
                    PollerEvent::Signal(SignalEvent::Resize(size)) => {
                        return Some(InputEvent::Resize(size));
                    }
                },
                RRTEvent::Shutdown(reason) => {
                    return Some(InputEvent::Shutdown(reason));
                }
            }
        }
    }
}

impl Debug for DirectToAnsiInputDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DirectToAnsiInputDevice")
            .field("global_resource", &"<SINGLETON>")
            .finish()
    }
}

impl Default for DirectToAnsiInputDevice {
    fn default() -> Self {
        Self::try_new().expect("Failed to initialize DirectToAnsiInputDevice")
    }
}

impl Drop for DirectToAnsiInputDevice {
    /// Clears gate, then Rust drops [`Self::subscriber_guard`], which triggers
    /// [`SubscriberGuard::drop()`]. See [Drop behavior] for full mechanism.
    ///
    /// [`SubscriberGuard::drop()`]: super::input_device_impl::InputSubscriberGuard#drop-behavior
    /// [Drop behavior]: DirectToAnsiInputDevice#drop-behavior
    fn drop(&mut self) { super::at_most_one_instance_assert::release(); }
}
