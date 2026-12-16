// Copyright (c) 2024-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Human-friendly random identifier generation. See [`generate_friendly_random_id()`].
//!
//! [`generate_friendly_random_id()`]: crate::generate_friendly_random_id

use constants::{FRUIT_NAMES, NAMES, SEP};
use rand::{Rng, rngs::ThreadRng};
use std::fmt::Write;

/// Generates a human-friendly random identifier formatted as
/// `{name}-{fruit}-{16_hex_digits}`.
///
/// This function creates an easy-to-read, memorable `{name}-{fruit}` prefix (for logs,
/// filesystem paths, and telemetry). It has `64` bits of randomness (in the suffix) for
/// collision-free uniqueness across temporary directories ([`TempDir::try_new()`],
/// [`TempDir::try_new_in()`]), scratch filenames, and anonymous proxy machine IDs. You
/// get the best of both worlds: human readability and collision resistance.
///
/// # Returns
///
/// Each returned [`String`] is `25..=36` lowercase [`ASCII`] bytes (e.g.,
/// `rocky-kiwi-550e8400e29b41d4`), allocated once with exact capacity:
///
/// - `{name}-{fruit}` selects uniformly from [`NAMES`] and [`FRUIT_NAMES`].
/// - `{16_hex_digits}` formats a random `u64` as `16` zero-padded lowercase hexadecimal
///   digits, providing `64` bits of suffix randomness.
///
/// # Uniqueness
///
/// Combining `20` names, `20` fruit names, and a `64`-bit random suffix yields ~`72.6`
/// bits of [entropy]. Even accounting for the [birthday paradox] with one million IDs
/// alive at once, the chance of a collision is roughly one in `14.8` billion, allowing
/// callers like [`TempDir::try_new_in()`] to create directories directly without a
/// collision-retry loop. For multi-threaded staging stress coverage, see [`exec_file`]'s
/// [canary verification suite].
///
/// [`ASCII`]: https://en.wikipedia.org/wiki/ASCII
/// [`exec_file`]: mod@crate::core::script::exec_file
/// [`FRUIT_NAMES`]: constants::FRUIT_NAMES
/// [`NAMES`]: constants::NAMES
/// [`TempDir::try_new()`]: crate::TempDir::try_new
/// [`TempDir::try_new_in()`]: crate::TempDir::try_new_in
/// [birthday paradox]: https://en.wikipedia.org/wiki/Birthday_problem
/// [canary verification suite]:
///     mod@crate::core::script::exec_file#canary-verification-suite
/// [entropy]: https://en.wikipedia.org/wiki/Entropy_(information_theory)
#[must_use]
pub fn generate_friendly_random_id() -> String {
    let mut rng: ThreadRng = rand::rng();

    let name = NAMES[rng.random_range(0..NAMES.len())];
    let fruit = FRUIT_NAMES[rng.random_range(0..FRUIT_NAMES.len())];
    let id: u64 = rng.random();

    format_friendly_id(name, fruit, id)
}

/// Formats `{name}{SEP}{fruit}{SEP}{id:016x}` into a single exact-capacity [`String`].
/// This is a separate function, so that we can easily unit test it.
fn format_friendly_id(name: &str, fruit: &str, id: u64) -> String {
    // 16 lowercase hex digits for `u64`, 2 for `SEP`.
    let extra_size = 16 + SEP.len_utf8() * 2;
    let mut acc = String::with_capacity(name.len() + fruit.len() + extra_size);

    let _unused = write!(acc, "{name}{SEP}{fruit}{SEP}{id:016x}");

    acc
}

mod constants {
    pub const NAMES: [&str; 20] = [
        "buddy", "max", "bella", "charlie", "lucy", "daisy", "molly", "lola", "sadie",
        "maggie", "bailey", "sophie", "chloe", "duke", "lily", "rocky", "jack", "cooper",
        "riley", "zoey",
    ];

    pub const FRUIT_NAMES: [&str; 20] = [
        "apple",
        "banana",
        "orange",
        "pear",
        "peach",
        "strawberry",
        "grape",
        "kiwi",
        "mango",
        "pineapple",
        "watermelon",
        "cherry",
        "blueberry",
        "raspberry",
        "lemon",
        "lime",
        "grapefruit",
        "plum",
        "apricot",
        "pomegranate",
    ];

    pub const SEP: char = '-';
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constants_invariants() {
        for item in NAMES.iter().chain(&FRUIT_NAMES) {
            assert!(
                !item.is_empty() && item.as_bytes().iter().all(u8::is_ascii_lowercase),
                "constant {item:?} must be non-empty lowercase ASCII (no `{SEP}`)"
            );
        }

        // Verify the documented `25..=36` byte-length contract across all `NAMES` x
        // `FRUIT_NAMES` combinations.
        let min_name = NAMES.iter().copied().min_by_key(|s| s.len()).unwrap();
        let max_name = NAMES.iter().copied().max_by_key(|s| s.len()).unwrap();
        let min_fruit = FRUIT_NAMES.iter().copied().min_by_key(|s| s.len()).unwrap();
        let max_fruit = FRUIT_NAMES.iter().copied().max_by_key(|s| s.len()).unwrap();
        assert_eq!(format_friendly_id(min_name, min_fruit, 0).len(), 25);
        assert_eq!(format_friendly_id(max_name, max_fruit, u64::MAX).len(), 36);
    }

    #[test]
    fn test_format_friendly_id_boundaries_and_exact_capacity() {
        // Leading-zero padding (`:016x`) at minimum documented length (25 bytes).
        let min_id = format_friendly_id("max", "kiwi", 0);
        assert_eq!(min_id, "max-kiwi-0000000000000000");
        assert_eq!(min_id.len(), 25);
        assert_eq!(min_id.capacity(), min_id.len());

        // Lowercase hex digits (`a-f`) at maximum documented length (36 bytes).
        let max_id = format_friendly_id("charlie", "pomegranate", u64::MAX);
        assert_eq!(max_id, "charlie-pomegranate-ffffffffffffffff");
        assert_eq!(max_id.len(), 36);
        assert_eq!(max_id.capacity(), max_id.len());
    }

    #[test]
    fn test_generate_friendly_random_id() {
        let id = generate_friendly_random_id();

        // Exact single-allocation capacity (`extra_size = 16 + SEP.len_utf8() * 2`).
        assert_eq!(id.capacity(), id.len());
        assert!((25..=36).contains(&id.len()));

        let parts: Vec<&str> = id.split(SEP).collect();
        assert_eq!(parts.len(), 3);
        assert!(NAMES.contains(&parts[0]));
        assert!(FRUIT_NAMES.contains(&parts[1]));
        assert_eq!(parts[2].len(), 16);
        assert!(
            parts[2]
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
    }
}
