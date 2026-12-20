//! Core counting logic for `ccwc`.
//!
//! Everything is computed in a **single pass** over the input, reading it in
//! fixed-size chunks. That way we never hold the whole file in memory, and
//! stdin, pipes and multi-gigabyte files all behave the same.

use std::io::{self, Read};

/// Size of the read buffer. 64 KiB is a common sweet spot: large enough to
/// amortise the cost of the `read` syscall, small enough to stay in cache.
const BUF_SIZE: usize = 64 * 1024;

/// How `-m` should interpret "character".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharMode {
    /// Single-byte locale (e.g. `C`/`POSIX`): one byte == one character.
    SingleByte,
    /// UTF-8 locale: one character == one Unicode scalar value.
    Utf8,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub lines: u64,
    pub words: u64,
    pub chars: u64,
    pub bytes: u64,
}

impl std::ops::AddAssign for Counts {
    fn add_assign(&mut self, o: Self) {
        self.lines += o.lines;
        self.words += o.words;
        self.chars += o.chars;
        self.bytes += o.bytes;
    }
}

/// Whitespace as the C/POSIX `isspace()` defines it.
///
/// Note: Rust's `u8::is_ascii_whitespace` is *not* the same thing. It leaves
/// out vertical tab (0x0B), so we spell out the set ourselves.
fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// Is `b` the first byte of a UTF-8 sequence?
///
/// UTF-8 continuation bytes always look like `10xxxxxx`. Counting the bytes
/// that are *not* continuation bytes counts the characters, and it needs no
/// state, so it works even when a multi-byte character is split across two
/// read chunks.
fn is_utf8_char_start(b: u8) -> bool {
    (b & 0b1100_0000) != 0b1000_0000
}

/// Counts lines, words, chars and bytes from any reader in one pass.
pub fn count<R: Read>(mut reader: R, mode: CharMode) -> io::Result<Counts> {
    let mut c = Counts::default();
    let mut buf = vec![0u8; BUF_SIZE];
    // Word state carried *across* chunks: a word may straddle two reads.
    let mut in_word = false;

    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let chunk = &buf[..n];
        c.bytes += n as u64;

        for &b in chunk {
            if b == b'\n' {
                // wc counts newline characters, not "lines": a last line
                // without a trailing '\n' is not counted (POSIX behaviour).
                c.lines += 1;
            }
            if is_space(b) {
                in_word = false;
            } else if !in_word {
                // Transition whitespace -> non-whitespace = a new word.
                in_word = true;
                c.words += 1;
            }
            if mode == CharMode::Utf8 && is_utf8_char_start(b) {
                c.chars += 1;
            }
        }
    }

    if mode == CharMode::SingleByte {
        c.chars = c.bytes;
    }
    Ok(c)
}

/// Works out the character mode from the environment, using the same
/// precedence as POSIX: `LC_ALL` > `LC_CTYPE` > `LANG`. The first one that is
/// set and non-empty wins. If none is set, the locale is `C`.
pub fn char_mode_from_env() -> CharMode {
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.is_empty())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if locale.contains("utf-8") || locale.contains("utf8") {
        CharMode::Utf8
    } else {
        CharMode::SingleByte
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf8(s: &str) -> Counts {
        count(s.as_bytes(), CharMode::Utf8).unwrap()
    }

    #[test]
    fn empty_input() {
        assert_eq!(utf8(""), Counts::default());
    }

    #[test]
    fn last_line_without_newline_is_not_a_line() {
        let c = utf8("hola\nmundo");
        assert_eq!(c.lines, 1);
        assert_eq!(c.words, 2);
    }

    #[test]
    fn all_posix_whitespace_separates_words() {
        assert_eq!(utf8("a b\tc\nd\x0Be\x0Cf\rg").words, 7);
    }

    #[test]
    fn multibyte_chars_vs_bytes() {
        let c = utf8("ñandú 🦀");
        assert_eq!(c.chars, 7);
        assert_eq!(c.bytes, 12); // ñ=2, ú=2, 🦀=4
    }

    #[test]
    fn single_byte_mode_chars_equal_bytes() {
        let c = count("ñandú".as_bytes(), CharMode::SingleByte).unwrap();
        assert_eq!(c.chars, c.bytes);
    }

    /// A reader that hands out one byte per `read`, to prove that words and
    /// UTF-8 characters split across chunk boundaries are counted right.
    struct OneByte<'a>(&'a [u8]);
    impl Read for OneByte<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.0.split_first() {
                Some((&b, rest)) => {
                    buf[0] = b;
                    self.0 = rest;
                    Ok(1)
                }
                None => Ok(0),
            }
        }
    }

    #[test]
    fn chunk_boundaries_do_not_matter() {
        let s = "palabra 🦀 ñu\n";
        assert_eq!(
            count(OneByte(s.as_bytes()), CharMode::Utf8).unwrap(),
            utf8(s)
        );
    }
}
