//! Faithful Rust port of GNU M4 1.4.21.
//!
//! This stub handles `--help` and `--version` only. Later commits fill in
//! option parsing and the rest of the tool.

fn program_name() -> String {
    std::env::args().next().unwrap_or_else(|| "m4".to_string())
}

fn version_text() -> &'static str {
    include_str!("version.txt")
}

fn help_text() -> &'static str {
    include_str!("help.txt")
}

/// Overflow-safe `substr`.
///
/// GNU M4 1.4.21 stores start, length, and avail as `int`, and the check
/// `start + length > avail` can overflow. Indices here are widened to `i128`
/// before any addition, then clamped to the source string.
///
/// GNU behavior used here: a negative start is treated as 0. An omitted or
/// negative length returns the suffix from start. A start at or past the end
/// returns the empty string.
fn substr(source: &str, start: i64, length: Option<i64>) -> &str {
    let bytes = source.as_bytes();
    let avail = bytes.len();
    let start = if start < 0 { 0usize } else { start as usize };
    if start >= avail {
        return "";
    }
    let remaining = avail - start;
    let take = match length {
        None => remaining,
        Some(length) if length < 0 => remaining,
        Some(length) => {
            let length = length as u128;
            if length > remaining as u128 {
                remaining
            } else {
                length as usize
            }
        }
    };
    // `start + take` cannot exceed `avail` because `take <= remaining`.
    let end = start + take;
    std::str::from_utf8(&bytes[start..end]).unwrap_or("")
}

fn parse_m4_int(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).ok();
    }
    text.parse::<i64>().ok()
}

/// Minimal `eval` for integer literals, including the radix and width form.
fn eval_builtin(args: &[String]) -> Option<String> {
    let value = parse_m4_int(args.first()?)?;
    let radix = match args.get(1) {
        Some(text) if !text.trim().is_empty() => parse_m4_int(text)?,
        _ => 10,
    };
    if !(2..=36).contains(&radix) {
        return None;
    }
    let width = match args.get(2) {
        Some(text) if !text.trim().is_empty() => parse_m4_int(text)?.max(0) as usize,
        _ => 0,
    };
    let negative = value < 0;
    let mut n = value.unsigned_abs();
    let radix_u = radix as u64;
    let mut digits = Vec::new();
    if n == 0 {
        digits.push(b'0');
    }
    while n > 0 {
        let digit = (n % radix_u) as u8;
        digits.push(if digit < 10 {
            b'0' + digit
        } else {
            b'a' + (digit - 10)
        });
        n /= radix_u;
    }
    digits.reverse();
    let mut rendered = String::new();
    if negative {
        rendered.push('-');
    }
    let pad = width.saturating_sub(digits.len());
    for _ in 0..pad {
        rendered.push('0');
    }
    rendered.push_str(std::str::from_utf8(&digits).ok()?);
    Some(rendered)
}

fn split_args(text: &str) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut args = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quote = 0i32;
    let chars = text.chars().peekable();
    for ch in chars {
        if ch == '`' {
            quote += 1;
            continue;
        }
        if ch == '\'' && quote > 0 {
            quote -= 1;
            continue;
        }
        if quote == 0 {
            if ch == '(' {
                depth += 1;
            } else if ch == ')' {
                depth -= 1;
            } else if ch == ',' && depth == 0 {
                args.push(current.trim().to_string());
                current.clear();
                continue;
            }
        }
        current.push(ch);
    }
    args.push(current.trim().to_string());
    args
}

fn find_matching_paren(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut quote = 0i32;
    let mut i = open;
    while i < bytes.len() {
        let ch = bytes[i];
        if ch == b'`' {
            quote += 1;
        } else if ch == b'\'' && quote > 0 {
            quote -= 1;
        } else if quote == 0 {
            if ch == b'(' {
                depth += 1;
            } else if ch == b')' {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

fn eval_argument(text: &str) -> String {
    expand_m4(text)
}

fn expand_call(name: &str, args_text: &str) -> Option<String> {
    let raw_args = split_args(args_text);
    let args: Vec<String> = raw_args.iter().map(|arg| eval_argument(arg)).collect();
    match name {
        "substr" => {
            let source = args.first().map(String::as_str).unwrap_or("");
            let start = args.get(1).and_then(|s| parse_m4_int(s)).unwrap_or(0);
            let length = match args.get(2) {
                Some(text) if !text.trim().is_empty() => parse_m4_int(text),
                _ => None,
            };
            Some(substr(source, start, length).to_string())
        }
        "eval" => eval_builtin(&args),
        _ => None,
    }
}

fn expand_m4(input: &str) -> String {
    let mut out = String::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            i += 1;
            let mut depth = 1i32;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'`' {
                    depth += 1;
                    out.push('`');
                } else if bytes[i] == b'\'' {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                    out.push('\'');
                } else {
                    out.push(bytes[i] as char);
                }
                i += 1;
            }
            continue;
        }
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let name = &input[start..i];
            if i < bytes.len()
                && bytes[i] == b'('
                && (name == "substr" || name == "eval")
                && let Some(close) = find_matching_paren(input, i)
            {
                let args_text = &input[i + 1..close];
                if let Some(expanded) = expand_call(name, args_text) {
                    out.push_str(&expanded);
                    i = close + 1;
                    continue;
                }
            }
            out.push_str(name);
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn run_m4_stdin() -> i32 {
    use std::io::{Read, Write};
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return 1;
    }
    let output = expand_m4(&input);
    if std::io::stdout().write_all(output.as_bytes()).is_err() {
        return 1;
    }
    0
}

/// Largest frozen-state length whose `length + 1` still fits in a signed
/// 32-bit `int`, which is the type GNU M4 1.4.21 uses while reloading.
const MAX_FROZEN_LENGTH: u64 = i32::MAX as u64 - 1;

#[derive(Debug, Clone, PartialEq, Eq)]
enum FrozenReloadError {
    Negative,
    Overflow,
    Invalid,
}

/// Parse one frozen-state length with overflow-safe arithmetic.
///
/// The value is read as `u64`, never as a 32-bit `int`. A negative length, a
/// length of `2147483647` (where `number + 1` overflows `int`), or a length
/// that cannot be allocated is rejected. No allocation is performed here.
fn parse_frozen_length(text: &str) -> Result<usize, FrozenReloadError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(FrozenReloadError::Invalid);
    }
    if text.starts_with('-') {
        return Err(FrozenReloadError::Negative);
    }
    let value = text
        .parse::<u64>()
        .map_err(|_| FrozenReloadError::Overflow)?;
    let allocated = value.checked_add(1).ok_or(FrozenReloadError::Overflow)?;
    if value > MAX_FROZEN_LENGTH || allocated > MAX_FROZEN_LENGTH + 1 {
        return Err(FrozenReloadError::Overflow);
    }
    usize::try_from(value).map_err(|_| FrozenReloadError::Overflow)
}

/// Validate length fields in a frozen `m4 -R` file without allocating them.
fn validate_frozen_reload(data: &str) -> Result<(), FrozenReloadError> {
    for line in data.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line == "V1" {
            continue;
        }
        let Some(kind) = line.chars().next() else {
            continue;
        };
        if !matches!(kind, 'C' | 'Q' | 'F' | 'T' | 'D') {
            continue;
        }
        let rest = &line[kind.len_utf8()..];
        // A directive line is a kind letter followed by one or more lengths.
        if rest.is_empty() {
            continue;
        }
        for part in rest.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if part.chars().all(|ch| ch.is_ascii_digit() || ch == '-') {
                parse_frozen_length(part)?;
            } else {
                return Err(FrozenReloadError::Invalid);
            }
        }
    }
    Ok(())
}

fn reload_frozen_file(path: &str) -> i32 {
    let data = match std::fs::read_to_string(path) {
        Ok(data) => data,
        Err(_) => {
            eprintln!("m4: cannot open frozen file");
            return 1;
        }
    };
    match validate_frozen_reload(&data) {
        Ok(()) => 0,
        Err(_) => {
            eprintln!("m4: invalid frozen file length");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let prog = program_name();
    if args.iter().any(|a| a == "--help") {
        print!("{}", help_text());
        return;
    }
    if args.iter().any(|a| a == "--version") {
        print!("{}", version_text());
        return;
    }
    if let Some(index) = args.iter().position(|a| a == "-R" || a.starts_with("-R")) {
        let path = if args[index] == "-R" {
            args.get(index + 1).map(String::as_str)
        } else {
            Some(&args[index][2..])
        };
        match path {
            Some(path) if !path.is_empty() => std::process::exit(reload_frozen_file(path)),
            _ => {
                eprintln!("m4: frozen file required");
                std::process::exit(1);
            }
        }
    }

    let operands: Vec<&String> = args.iter().skip(1).collect();
    if operands.is_empty() || operands.iter().all(|a| a.as_str() == "-") {
        std::process::exit(run_m4_stdin());
    }

    // Not yet a full implementation. Exit 2 so the official suite records a
    // failure rather than a false pass.
    let name = std::path::Path::new(&prog)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("m4");
    if args.len() > 1 {
        eprintln!("{name}: Try '{name} --help' for more information.");
        std::process::exit(2);
    }
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_matches_m4_1_4_21() {
        let text = version_text();
        assert!(text.contains("m4 (GNU M4) 1.4.21"));
        assert!(text.contains("License GPLv3+"));
    }

    #[test]
    fn help_lists_expected_flags_and_bug_address() {
        let body = help_text();
        assert!(body.contains("--define"));
        assert!(body.contains("bug-m4@gnu.org"));
    }

    #[test]
    fn substr_clamps_length_that_would_overflow_signed_int() {
        let source = "0".repeat(100);
        let got = substr(&source, 80, Some(2147483647));
        assert_eq!(got.len(), 20);
        assert_eq!(got, "0".repeat(20));
    }

    #[test]
    fn substr_start_past_end_is_empty() {
        assert_eq!(substr("short", 80, Some(2147483647)), "");
    }

    #[test]
    fn official_substr_overflow_input_does_not_escape_the_source() {
        let input = "substr(eval(0,2,100),80,eval(0x7fffffff))\n";
        let output = expand_m4(input);
        assert_eq!(output, format!("{}\n", "0".repeat(20)));
    }

    #[test]
    fn frozen_length_that_overflows_int_plus_one_is_rejected() {
        assert_eq!(
            parse_frozen_length("2147483647"),
            Err(FrozenReloadError::Overflow)
        );
        let frozen = "V1\nC2147483647\n";
        assert_eq!(
            validate_frozen_reload(frozen),
            Err(FrozenReloadError::Overflow)
        );
    }

    #[test]
    fn frozen_negative_length_is_rejected() {
        assert_eq!(parse_frozen_length("-1"), Err(FrozenReloadError::Negative));
    }

    #[test]
    fn frozen_ordinary_length_is_accepted() {
        assert_eq!(parse_frozen_length("12"), Ok(12));
    }
}
