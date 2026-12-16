// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

//! # Performance considerations: `write!` vs `push_str()` vs `FastStringify`
//!
//! When working with string formatting in Rust, it's important to understand the
//! performance implications of different approaches:
//!
//! ## Performance hierarchy (fastest to slowest)
//!
//! ### 1. Direct `push_str()` - The absolute fastest
//!
//! Use `push_str()` when you have a `&str` that doesn't require formatting. This is the
//! lightweight path that directly appends the string without any overhead:
//!
//! ```
//! # use r3bl_tui::InlineString;
//! # let mut acc = InlineString::new();
//! acc.push_str("Hello, world!");  // Direct append, no formatting overhead
//! ```
//!
//! ### 2. `FastStringify` trait - Fast batched writing
//!
//! For complex types that need to build strings from multiple parts, use the
//! [`FastStringify`] trait (see
//! [`fast_stringify`]). This approach:
//! - Batches all string building into a single buffer
//! - Makes only one call to the formatter when implementing `Display`
//! - Allows mixing `push_str()` for literals with `write!` only when needed
//!
//! Even with `FastStringify`, using `write!` still incurs `FormatArgs` overhead, but the
//! batching minimizes the overall impact.
//!
//! ### 3. Direct `write!` - Slowest due to formatting overhead
//!
//! Use `write!` only when you need formatting capabilities like:
//! - Display formatting: `write!(acc, "{}", value)`
//! - Debug formatting: `write!(acc, "{:?}", value)`
//! - Custom formatting: `write!(acc, "Value: {:.2}", 3.14159)`
//!
//! ```
//! # use std::fmt::Write;
//! # use r3bl_tui::InlineString;
//! # let mut acc = InlineString::new();
//! # let value = 42;
//! write!(acc, "The answer is: {}", value).ok();  // Formatting required
//! ```
//!
//! ## Performance cost of `write!`
//!
//! The `write!` macro uses `FormatArgs` internally, which is the heavy code path that:
//! - Parses the format string at compile time
//! - Allocates temporary storage for formatting operations
//! - Invokes the formatting trait implementations
//! - Goes through the formatter's state machine (checking alignment, padding, etc.)
//!
//! This overhead is unnecessary when you're simply appending a string literal or `&str`
//! that doesn't need formatting.
//!
//! ## Best practices
//!
//! 1. **Always prefer `push_str()`** for string literals and `&str` values
//! 2. **Use `FastStringify`** when implementing `Display` for complex types
//! 3. **Only use `write!`** when you actually need formatting capabilities
//! 4. **Mix approaches**: In `FastStringify` implementations, use `push_str()` for
//!    literals and `write!` only for values that need formatting
//! 5. For repeated patterns, consider using the optimized macros in this module like
//!    `pad_fmt!` which avoid formatting overhead
//!
//! [`fast_stringify`]: mod@crate::core::common::fast_strings#string-allocation-performance-strategy
//! [`FastStringify`]: crate::FastStringify

use crate::DEFAULT_READ_BUFFER_SIZE;
use smallstr::SmallString;
use smallvec::Array;
use std::{fs::File,
          io::{Read, Write},
          path::{Path, PathBuf},
          str::from_utf8};

/// Error returned by [`read_from_file::try_read_file_path_into_inline_string`] and
/// [`write_to_file::try_write_str_to_file`] when reading, writing, or [`UTF-8`] decoding
/// fails.
///
/// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum InlineStringFileError {
    /// Opening, creating, reading, or writing `path` failed.
    #[error("Failed to read or write '{}'", path.display())]
    Io {
        /// File path involved in the I/O operation.
        path: PathBuf,
        /// Underlying OS I/O error.
        #[source]
        src_err: std::io::Error,
    },

    /// Read bytes from `path` were not valid [`UTF-8`].
    ///
    /// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
    #[error("File '{}' contains invalid UTF-8", path.display())]
    InvalidUtf8 {
        /// File path whose contents failed [`UTF-8`] validation.
        ///
        /// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
        path: PathBuf,
        /// Underlying [`std::str::Utf8Error`].
        #[source]
        src_err: std::str::Utf8Error,
    },
}

// XMARK: Clever Rust, use of decl macro w/ `tt` to allow any number of arguments.

/// A macro to pad a [`crate::InlineString`] (which is allocated elsewhere) with a
/// specified string repeated a specified number of times.
///
/// # Arguments
///
/// * `fmt: $acc` - The accumulator to write the padding into. It can be [String],
///   [`crate::InlineString`], [`crate::TinyInlineString`], or [`std::fmt::Formatter`],
///   basically anything that implements [`std::fmt::Write`].
/// * `pad_str: $pad_str` - The string to use for padding.
/// * `repeat_count: $repeat_count` - The number of times to repeat the padding string.
///
/// # Example
///
/// ```
/// use r3bl_tui::{pad_fmt, InlineString, ok};
///
/// let mut acc = InlineString::new();
/// pad_fmt!(fmt: acc, pad_str: "-", repeat_count: 5);
/// assert_eq!(acc, "-----");
///
/// use std::fmt::{Debug, Formatter, Write};
/// struct Foo;
/// impl Debug for Foo {
///     fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
///         // Note: pad_fmt! requires push_str method, so we use a String buffer
///         let mut buffer = String::new();
///         pad_fmt!(
///             fmt: buffer,
///             pad_str: "X",
///             repeat_count: 3
///         );
///         write!(f, "{}", buffer)?;
///         ok!()
///     }
/// }
/// assert_eq!(format!("{:?}", Foo), "XXX");
/// ```
#[macro_export]
macro_rules! pad_fmt {
    (
        fmt: $acc:expr,
        pad_str: $pad_str:expr,
        repeat_count: $repeat_count:expr
    ) => {{
        #[allow(clippy::reversed_empty_ranges)]
        for _ in 0..$repeat_count {
            $acc.push_str($pad_str);
        }
    }};
}

#[cfg(test)]
mod tests_pad_fmt {
    use crate::InlineString;
    #[test]
    fn test_pad() {
        let mut acc = InlineString::new();
        pad_fmt!(fmt: acc, pad_str: "-", repeat_count: 5);
        assert_eq!(acc, "-----");
    }

    #[test]
    fn test_pad_zero() {
        let mut acc = InlineString::new();
        pad_fmt!(fmt: acc, pad_str: "-", repeat_count: 0);
        assert_eq!(acc, "");
    }

    #[test]
    fn test_pad_multiple() {
        let mut acc = InlineString::new();
        pad_fmt!(fmt: acc, pad_str: "abc", repeat_count: 3);
        assert_eq!(acc, "abcabcabc");
    }
}

/// This macro is similar to [`crate::join`!] except that it also receives a
/// [`std::fmt::Formatter`] to write the display output into without allocating
/// anything. It does not return any errors.
///
/// # Arguments
///
/// - `fmt` can be a [String], [`crate::InlineString`], [`crate::TinyInlineString`], or
///   [`std::fmt::Formatter`], basically anything that implements [`std::fmt::Write`].
/// - `from` is the collection to iterate over.
/// - `each` is the identifier for each item in the collection.
/// - `delim` is the delimiter to insert between items.
/// - `format` is the format to apply to each item. This is whatever you would pass to
///   [format!] or [write!].
#[macro_export]
macro_rules! join_fmt {
    (
        fmt: $fmt:expr,
        from: $collection:expr,
        each: $item:ident,
        delim: $delim:expr,
        format: $($format:tt)*
    ) => {{
        #[allow(unused_imports)]
        use std::fmt::Write;
        let mut iter = $collection.iter();
        // First item.
        if let Some($item) = iter.next() {
            // We don't care about the result of this operation.
            write!($fmt, $($format)*).ok();
        }
        // Rest of the items.
        for $item in iter {
            // We don't care about the result of this operation.
            write!($fmt, "{}", $delim).ok();
            // We don't care about the result of this operation.
            write!($fmt, $($format)*).ok();
        }
    }};
}

#[cfg(test)]
mod tests_join_fmt {
    struct Foo {
        items: Vec<String>,
    }

    impl std::fmt::Display for Foo {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            join_fmt!(
                fmt: f,
                from: self.items,
                each: item,
                delim: ", ",
                format: "'{item}'"
            );
            ok!()
        }
    }

    #[test]
    fn test_join_fmt() {
        let items = ["apple", "banana", "cherry"];
        let foo = Foo {
            items: items.iter().map(ToString::to_string).collect(),
        };
        let result = format!("{foo}");
        assert_eq!(result, "'apple', 'banana', 'cherry'");
    }
}

/// This macro is similar to [`crate::join_with_index`!] except that it also receives a
/// [`std::fmt::Formatter`] to write the display output into without allocating
/// anything.
///
/// # Arguments
///
/// * `fmt: $acc` - The accumulator to write the padding into. It can be [String],
///   [`crate::InlineString`], [`crate::TinyInlineString`], or [`std::fmt::Formatter`],
///   basically anything that implements [`std::fmt::Write`].
/// * `from: $collection` - The collection to iterate over.
/// * `each: $item` - The identifier for each item in the collection.
/// * `index: $index` - The identifier for the index of each item in the collection.
/// * `delim: $delim` - The delimiter to insert between items.
/// * `format: $($format:tt)*` - The format to apply to each item. This is whatever you
///   would pass to [format!] or [write!].
#[macro_export]
macro_rules! join_with_index_fmt {
    (
        fmt: $fmt:expr,
        from: $collection:expr,
        each: $item:ident,
        index: $index:ident,
        delim: $delim:expr,
        format: $($format:tt)*
    ) => {{
        #[allow(unused_imports)]
        use std::fmt::Write;
        let mut iter = $collection.iter().enumerate();
        // First item.
        if let Some(($index, $item)) = iter.next() {
            // We don't care about the result of this operation.
            write!($fmt, $($format)*).ok();
        }
        // Rest of the items.
        for ($index, $item) in iter {
            // We don't care about the result of this operation.
            write!($fmt, "{}", $delim).ok();
            // We don't care about the result of this operation.
            write!($fmt, $($format)*).ok();
        }
    }};
}

#[cfg(test)]
mod tests_join_with_index_fmt {
    struct Foo {
        items: Vec<String>,
    }

    impl std::fmt::Display for Foo {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            join_with_index_fmt!(
                fmt: f,
                from: self.items,
                each: item,
                index: index,
                delim: ", ",
                format: "[{index}]'{item}'"
            );
            ok!()
        }
    }

    #[test]
    fn test_join_with_index_fmt() {
        let items = ["apple", "banana", "cherry"];
        let foo = Foo {
            items: items.iter().map(ToString::to_string).collect(),
        };
        let result = format!("{foo}");
        assert_eq!(result, "[0]'apple', [1]'banana', [2]'cherry'");
    }
}

#[allow(clippy::large_stack_arrays)]
pub mod read_from_file {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    // XMARK: Clever Rust, use of `A` to allow any size `Array` to be passed in.

    /// The generic argument `A` ensures that this function can mutate any size `Array` of
    /// `u8` that it receives. This removes any restrictions on this function knowing the
    /// size of the `Array` it receives.
    ///
    /// However, the caller, of this function, must still use `const` to specify the size
    /// of the `Array` they want to use (since this is stack allocated). It does not
    /// remove this restriction on their side, since it to be stack allocated the
    /// structure must be `Sized`, ie, its size known at compile time.
    ///
    /// The caller can make some reasonable assumptions (based on profiling or the nature
    /// of workloads that their code is used in) to determine what `const` size the
    /// `Array` should be. If it is greater than this, it will spill to the heap, and it
    /// is too small, then some memory will be wasted on the stack.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The file cannot be opened (doesn't exist, permissions)
    /// - I/O errors occur while reading the file
    /// - The file content is not valid [`UTF-8`]
    ///
    /// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
    pub fn try_read_file_path_into_inline_string<A: Array<Item = u8>>(
        acc: &mut SmallString<A>,
        arg_path: impl Into<PathBuf>,
    ) -> Result<(), InlineStringFileError> {
        // Open the file.
        let file_path: PathBuf = arg_path.into();
        let mut file =
            File::open(&file_path).map_err(|src_err| InlineStringFileError::Io {
                path: file_path.clone(),
                src_err,
            })?;

        // Create a buffer to hold the file contents.
        let mut read_buffer = [0u8; DEFAULT_READ_BUFFER_SIZE];

        // Read the entire file's content in chunks and append to the SmallString.
        loop {
            let num_bytes_read = file.read(&mut read_buffer).map_err(|src_err| {
                InlineStringFileError::Io {
                    path: file_path.clone(),
                    src_err,
                }
            })?;
            if num_bytes_read == 0 {
                break;
            }
            let chunk = from_utf8(&read_buffer[..num_bytes_read]).map_err(|src_err| {
                InlineStringFileError::InvalidUtf8 {
                    path: file_path.clone(),
                    src_err,
                }
            })?;
            acc.push_str(chunk);
        }

        ok!()
    }
}

pub mod write_to_file {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// Writes `contents` to a newly created or truncated file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`InlineStringFileError::Io`] if creating or writing `path` fails.
    pub fn try_write_str_to_file(
        path: impl AsRef<Path>,
        contents: &str,
    ) -> Result<(), InlineStringFileError> {
        let path = path.as_ref();
        let mut file =
            File::create(path).map_err(|src_err| InlineStringFileError::Io {
                path: path.to_path_buf(),
                src_err,
            })?;
        file.write_all(contents.as_bytes()).map_err(|src_err| {
            InlineStringFileError::Io {
                path: path.to_path_buf(),
                src_err,
            }
        })?;
        ok!()
    }
}

#[cfg(test)]
mod tests_write_to_file {
    use crate::{TempDir, write_to_file::try_write_str_to_file};
    use miette::IntoDiagnostic;
    use std::fs;

    #[test]
    #[allow(clippy::missing_errors_doc)]
    fn test_try_write_file_contents_success() -> miette::Result<()> {
        // 1. Create a temporary directory.
        let temp_dir = TempDir::try_new().expect("Failed to create temp dir");
        let file_path = temp_dir.try_join("test_output.txt")?;

        // 2. Define the content to write.
        let content = "Hello, world from test!";

        // 3. Call the function under test.
        let res_write = try_write_str_to_file(&file_path, content);

        // 4. Assert that the write was successful.
        assert!(res_write.is_ok());

        // 5. Verify the file content.
        let read_content = fs::read_to_string(&file_path).into_diagnostic()?;
        assert_eq!(read_content, content);

        // 6. Temp dir is automatically cleaned up when `temp_dir` goes out of scope.
        ok!()
    }

    #[test]
    fn test_try_write_file_contents_invalid_path() {
        // 1. Create a temporary directory (we still need it as a base).
        let temp_dir = TempDir::try_new().expect("Failed to create temp dir");

        // 2. Define an invalid path *relative* to the temp dir, pointing to a
        //    subdirectory that won't exist.
        let invalid_path = temp_dir
            .try_join("non_existent_sub_dir/test_output.txt")
            .unwrap();
        let content = "This won't be written";

        // 3. Call the function under test.
        let res_write = try_write_str_to_file(&invalid_path, content);

        // 4. Assert that the write failed (because the parent directory doesn't exist).
        assert!(res_write.is_err());

        // 5. Temp dir is automatically cleaned up.
    }
}

#[cfg(test)]
mod tests_read_from_file {
    use crate::{DEFAULT_DOCUMENT_SIZE, DocumentStorage, InlineString, TempDir,
                read_from_file::try_read_file_path_into_inline_string};
    use std::{fs::File, io::Write};

    #[test]
    fn test_read_tiny_file_into_inline_string() {
        // Create a temporary dir.
        let temp_dir = TempDir::try_new().expect("Failed to create temp dir");
        let temp_file_path = temp_dir
            .try_join("test_file.txt")
            .expect("Failed to join temp file path");

        // Create a temporary file & write some content into it.
        let content = "Hello, world!";
        let mut temp_file_handle =
            File::create(&temp_file_path).expect("Failed to create temp file");
        temp_file_handle
            .write_all(content.as_bytes())
            .expect("Failed to write to temp file");

        // Read the file into InlineString.
        let mut acc = InlineString::new();
        try_read_file_path_into_inline_string(&mut acc, &temp_file_path)
            .expect("Failed to read file into InlineString");

        // Verify the content.
        assert_eq!(content, acc.as_str());
    }

    #[test]
    fn test_read_large_file_into_inline_string() {
        // Create a temporary file.
        let temp_dir = TempDir::try_new().expect("Failed to create temp dir");
        let temp_file_path = temp_dir
            .try_join("test_file.txt")
            .expect("Failed to join temp file path");
        let mut temp_file_handle =
            File::create(&temp_file_path).expect("Failed to create temp file");

        // Write some content to the temporary file.
        let content = "A".repeat(DEFAULT_DOCUMENT_SIZE);
        temp_file_handle
            .write_all(content.as_bytes())
            .expect("Failed to write to temp file");

        assert!(temp_file_path.exists());
        let temp_file_handle =
            File::open(&temp_file_path).expect("Failed to open temp file");
        assert!(
            temp_file_handle.metadata().expect("conversion error").len()
                >= DEFAULT_DOCUMENT_SIZE.try_into().expect("conversion error"),
            "File size is not greater than 1MB"
        );

        // Read the file into DocumentStorage.
        let mut acc = DocumentStorage::new();
        try_read_file_path_into_inline_string(&mut acc, &temp_file_path)
            .expect("Failed to read file into DocumentStorage");

        // Verify the content.
        assert_eq!(content, acc.as_str());
        assert!(!acc.spilled());
    }

    #[test]
    fn test_read_empty_file_into_inline_string() {
        // Create a temporary file.
        let temp_dir = TempDir::try_new().expect("Failed to create temp dir");
        let temp_file_path = temp_dir
            .try_join("test_file.txt")
            .expect("Failed to join temp file path");
        let _unused: File =
            File::create(&temp_file_path).expect("Failed to create temp file");

        // Read the file into InlineString.
        let mut acc = InlineString::new();
        try_read_file_path_into_inline_string(&mut acc, &temp_file_path)
            .expect("Failed to read file into InlineString");

        // Verify the content.
        assert_eq!("", acc.as_str());
    }

    #[test]
    fn test_read_nonexistent_file_into_inline_string() {
        // Attempt to read a nonexistent file.
        let mut acc = InlineString::new();
        let temp_dir = TempDir::try_new().expect("Failed to create temp dir");
        let temp_file_path = temp_dir
            .try_join("nonexistent_file.txt")
            .expect("Failed to join temp file path");
        let result = try_read_file_path_into_inline_string(&mut acc, &temp_file_path);

        // Verify that an error is returned.
        assert!(result.is_err());
    }
}
