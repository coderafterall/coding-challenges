use std::fs::{self, File};
use std::io::{self, Write};
use std::process::ExitCode;

use ccwc::{char_mode_from_env, count, CharMode, Counts};

/// Which counters the user asked for. The output order is always
/// lines, words, chars, bytes, whatever order the flags came in (like GNU wc).
#[derive(Default)]
struct Selection {
    lines: bool,
    words: bool,
    chars: bool,
    bytes: bool,
}

impl Selection {
    fn how_many(&self) -> usize {
        [self.lines, self.words, self.chars, self.bytes]
            .iter()
            .filter(|&&x| x)
            .count()
    }
}

/// An input: a file path, or `None` for stdin.
type Input = Option<String>;

const USAGE: &str = "usage: ccwc [-clmw] [file ...]";

/// Hand-written argument parsing. With four flags, a dependency like `clap`
/// would do more than we need. Writing it ourselves shows the conventions:
/// clustered flags (`-lw`), `--` to end options, and `-` meaning stdin.
fn parse_args(args: impl Iterator<Item = String>) -> Result<(Selection, Vec<Input>), String> {
    let mut sel = Selection::default();
    let mut inputs = Vec::new();
    let mut options_done = false;

    for arg in args {
        if options_done || arg == "-" || !arg.starts_with('-') {
            inputs.push(if arg == "-" { None } else { Some(arg) });
            continue;
        }
        match arg.as_str() {
            "--" => options_done = true,
            "--lines" => sel.lines = true,
            "--words" => sel.words = true,
            "--chars" => sel.chars = true,
            "--bytes" => sel.bytes = true,
            long if long.starts_with("--") => {
                return Err(format!("unrecognized option '{long}'"));
            }
            cluster => {
                for f in cluster[1..].chars() {
                    match f {
                        'l' => sel.lines = true,
                        'w' => sel.words = true,
                        'm' => sel.chars = true,
                        'c' => sel.bytes = true,
                        other => return Err(format!("invalid option -- '{other}'")),
                    }
                }
            }
        }
    }

    // With no flags, the default is `-l -w -c` (step 5).
    if sel.how_many() == 0 {
        sel = Selection { lines: true, words: true, bytes: true, chars: false };
    }
    // With no files, read stdin (final step).
    if inputs.is_empty() {
        inputs.push(None);
    }
    Ok((sel, inputs))
}

/// Column width, worked out the way GNU wc does it:
/// - one counter and one input: no padding at all;
/// - otherwise, wide enough for the total size of all regular files, and at
///   least 7 if any input is not a regular file (a pipe has no known size).
fn column_width(sel: &Selection, inputs: &[Input]) -> usize {
    if sel.how_many() == 1 && inputs.len() == 1 {
        return 1;
    }
    let mut total: u64 = 0;
    let mut min_width = 1;
    for input in inputs {
        let path = input.as_deref().unwrap_or("/dev/stdin");
        match fs::metadata(path) {
            Ok(m) if m.is_file() => total += m.len(),
            Ok(_) => min_width = 7,
            Err(_) => {}
        }
    }
    total.to_string().len().max(min_width)
}

fn format_line(c: &Counts, sel: &Selection, width: usize, name: Option<&str>) -> String {
    let mut fields: Vec<String> = Vec::with_capacity(5);
    for (on, n) in [
        (sel.lines, c.lines),
        (sel.words, c.words),
        (sel.chars, c.chars),
        (sel.bytes, c.bytes),
    ] {
        if on {
            fields.push(format!("{n:>width$}"));
        }
    }
    if let Some(name) = name {
        fields.push(name.to_string());
    }
    fields.join(" ")
}

fn count_input(input: &Input, sel: &Selection, mode: CharMode) -> io::Result<Counts> {
    let path = match input {
        None => return count(io::stdin().lock(), mode),
        Some(path) => path,
    };
    let file = File::open(path)?;

    // Shortcut copied from GNU wc: if only `-c` is wanted and this is a
    // regular file, the file system already knows the size, so there is no
    // need to read 100 MB to count it. We skip the shortcut when the size is
    // 0, because files like /proc/cpuinfo report 0 but do have content.
    if sel.bytes && sel.how_many() == 1 {
        let meta = file.metadata()?;
        if meta.is_file() && meta.len() > 0 {
            return Ok(Counts { bytes: meta.len(), ..Counts::default() });
        }
    }
    count(file, mode)
}

fn main() -> ExitCode {
    let (sel, inputs) = match parse_args(std::env::args().skip(1)) {
        Ok(parsed) => parsed,
        Err(msg) => {
            eprintln!("ccwc: {msg}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };

    // Only work out the locale if `-m` actually needs it.
    let mode = if sel.chars { char_mode_from_env() } else { CharMode::SingleByte };
    let width = column_width(&sel, &inputs);

    let mut out = io::stdout().lock();
    let mut total = Counts::default();
    let mut failed = false;

    for input in &inputs {
        match count_input(input, &sel, mode) {
            Ok(c) => {
                total += c;
                let line = format_line(&c, &sel, width, input.as_deref());
                // A closed pipe (e.g. `ccwc ... | head`) is not an error worth a panic.
                if writeln!(out, "{line}").is_err() {
                    return ExitCode::FAILURE;
                }
            }
            Err(e) => {
                // Like wc: report it, carry on with the other files, and fail at the end.
                // io::Error prints "... (os error 2)"; wc shows only the strerror text.
                let msg = e.to_string();
                let msg = msg.split(" (os error").next().unwrap_or(&msg);
                eprintln!("ccwc: {}: {msg}", input.as_deref().unwrap_or("-"));
                failed = true;
            }
        }
    }

    if inputs.len() > 1 {
        let _ = writeln!(out, "{}", format_line(&total, &sel, width, Some("total")));
    }

    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
