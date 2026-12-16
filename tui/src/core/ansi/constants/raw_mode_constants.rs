// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Raw mode terminal configuration constants.
//!
//! This module contains constants specific to raw mode terminal configuration,
//! particularly for POSIX [`termios`] special codes (VMIN and VTIME).
//!
//! # Architecture Context
//!
//! This module is part of a 3-layer raw mode architecture:
//!
//! ```text
//! ┌──────────────────────────────────────────────────────────────┐
//! │  terminal_lib_backends/raw_mode_backend.rs (High-level)      │
//! │  └─ RawModeGuard struct for render pipeline integration      │
//! ├──────────────────────────────────────────────────────────────┤
//! │  terminal_raw_mode/ (Mid-level)                              │
//! │  └─ try_enable_raw_mode(), try_disable_raw_mode(),           │
//! │     RawModeGuard                                             │
//! ├──────────────────────────────────────────────────────────────┤
//! │  constants/raw_mode_constants.rs (This module - Low-level) ◄─│
//! │  └─ VMIN_RAW_MODE, VTIME_RAW_MODE                            │
//! └──────────────────────────────────────────────────────────────┘
//! ```
//!
//! **You are here**: The constants layer, defining POSIX [`termios`] special codes
//! used by [`terminal_raw_mode`] when configuring the terminal.
//!
//! **See also**:
//! - [`terminal_raw_mode`] - Core enable/disable functions and an RAII guard
//! - [`RawModeGuard`] - High-level render pipeline integration
//!
//! # Raw Mode Configuration
//!
//! Raw mode disables terminal line buffering and processing, allowing applications
//! to read input character-by-character. The behavior is controlled by two special
//! codes in the [`termios`] structure:
//!
//! - **VMIN**: Minimum number of bytes to read before returning
//! - **VTIME**: Timeout in deciseconds (0.1s units)
//!
//! ## Standard Raw Mode Settings
//!
//! For typical raw mode (immediate, byte-by-byte input with no timeout):
//! - VMIN = 1: Return after reading at least 1 byte
//! - VTIME = 0: No timeout, blocking read
//!
//! This configuration is used by:
//! - `cfmakeraw()` in POSIX
//! - [`crossterm`]'s raw mode implementation
//! - Most TUI applications requiring immediate input
//!
//! ## Example Usage
//!
//! ```no_run
//! # #[cfg(not(unix))]
//! # fn main() {}
//! # #[cfg(unix)]
//! # fn main() {
//! use rustix::termios::{self, SpecialCodeIndex};
//! use std::io::stdin;
//! use r3bl_tui::{VMIN_RAW_MODE, VTIME_RAW_MODE};
//!
//! // Get current terminal settings
//! let mut termios = termios::tcgetattr(&stdin()).expect("conversion error");
//!
//! // Configure for raw mode: byte-by-byte, no timeout
//! termios.special_codes[SpecialCodeIndex::VMIN] = VMIN_RAW_MODE;
//! termios.special_codes[SpecialCodeIndex::VTIME] = VTIME_RAW_MODE;
//!
//! // Apply settings
//! termios::tcsetattr(&stdin(), termios::OptionalActions::Now, &termios).expect("conversion error");
//! # }
//! ```
//!
//! ## VMIN/VTIME Interaction Matrix
//!
//! | VMIN     | VTIME     | Behavior                                              |
//! | :------- | :-------- | :---------------------------------------------------- |
//! | 0        | 0         | Non-blocking: return immediately with available       |
//! | 0        | >0        | Timed read: return after timeout or data              |
//! | >0       | 0         | Blocking: return after VMIN bytes (no timeout)        |
//! | >0       | >0        | Interbyte timeout: return after VMIN or timeout       |
//!
//! Raw mode uses **VMIN=1, VTIME=0** for immediate, blocking input.
//!
//! [`crossterm`]: crossterm
//! [`RawModeGuard`]: crate::RawModeGuard
//! [`terminal_raw_mode`]: mod@crate::core::ansi::terminal_raw_mode
//! [`termios`]: https://en.wikipedia.org/wiki/Termios

// ==================== Special Codes for Raw Mode ====================

/// VMIN Raw Mode ([`termios`]): return after reading 1 byte.
///
/// Value: `1` dec, `01` hex.
///
/// In raw mode, `VMIN=1` means `read()` will block until at least one byte
/// is available, then return immediately with that byte. This enables
/// character-by-character input processing without line buffering.
///
/// This is the standard setting for:
/// - POSIX `cfmakeraw()`
/// - [`crossterm`] raw mode
/// - Interactive TUI applications
///
/// [`crossterm`]: crossterm
/// [`termios`]: https://en.wikipedia.org/wiki/Termios
pub const VMIN_RAW_MODE: u8 = 1;

/// VTIME Raw Mode ([`termios`]): no timeout (blocking read).
///
/// Value: `0` dec, `00` hex.
///
/// In raw mode, `VTIME=0` means `read()` will block indefinitely until
/// `VMIN` bytes are available (when VMIN > 0). Combined with `VMIN=1`,
/// this creates a simple blocking, byte-by-byte read behavior.
///
/// The unit for VTIME is deciseconds (0.1 second increments), so:
/// - 0 = no timeout (block forever)
/// - 1 = 0.1 second timeout
/// - 10 = 1 second timeout
///
/// [`termios`]: https://en.wikipedia.org/wiki/Termios
pub const VTIME_RAW_MODE: u8 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_raw_mode_special_codes() {
        // Verify standard raw mode configuration
        assert_eq!(
            VMIN_RAW_MODE, 1,
            "VMIN should be 1 for byte-by-byte reading"
        );
        assert_eq!(
            VTIME_RAW_MODE, 0,
            "VTIME should be 0 for no timeout (blocking)"
        );
    }

    #[test]
    fn test_vmin_enables_immediate_return() {
        // With VMIN=1, read() returns after receiving at least 1 byte
        // This is the key to character-by-character input
        assert_eq!(VMIN_RAW_MODE, 1);
    }

    #[test]
    fn test_vtime_disables_timeout() {
        // With VTIME=0, read() blocks indefinitely (no timeout)
        // Combined with VMIN=1, this creates blocking character reads
        assert_eq!(VTIME_RAW_MODE, 0);
    }
}
