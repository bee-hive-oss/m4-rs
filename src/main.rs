//! Faithful Rust port of GNU M4 1.4.21.
//!
//! This stub handles `--help`, `--version`, and standard input that needs no
//! builtin but `substr` and `eval` of a number. Everything else ends with exit
//! status 2 instead of wrong output. Later commits fill in the rest of the tool.

fn program_name() -> String {
    arguments().next().unwrap_or_else(|| "m4".to_string())
}

/// The command line. A byte that is not UTF-8 is no reason to panic.
fn arguments() -> impl Iterator<Item = String> {
    std::env::args_os().map(|arg| arg.to_string_lossy().into_owned())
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
/// GNU behavior used here: an omitted length returns the suffix from start.
/// A negative start or length, or a start at or past the end, returns the
/// empty string.
fn substr(source: &[u8], start: i64, length: Option<i64>) -> &[u8] {
    let avail = source.len();
    if start < 0 || start as usize >= avail {
        return b"";
    }
    let start = start as usize;
    let remaining = avail - start;
    let take = match length {
        None => remaining,
        Some(length) if length < 0 => 0,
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
    &source[start..end]
}

/// Why expansion ended early.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    /// An error in the input: its line, and GNU's message for it.
    Error(usize, &'static str),
    /// Something this port cannot do yet.
    Unsupported(String),
}

/// GNU 1.4.21 builtins that are recognized only in front of a `(`.
const NEED_PARENTHESIS: &[&str] = &[
    "builtin", "decr", "define", "defn", "errprint", "esyscmd", "eval", "format", "ifdef",
    "ifelse", "include", "incr", "index", "indir", "len", "m4wrap", "maketemp", "mkstemp",
    "patsubst", "popdef", "pushdef", "regexp", "shift", "sinclude", "substr", "syscmd",
    "translit", "undefine",
];

/// GNU 1.4.21 builtins that are recognized anywhere.
const ALWAYS: &[&str] = &[
    "__file__", "__gnu__", "__line__", "__program__", "__unix__", "changecom", "changequote",
    "debugfile", "debugmode", "divert", "divnum", "dnl", "dumpdef", "m4exit", "sysval",
    "traceoff", "traceon", "undivert",
];

/// Widest result of `eval`. Two billion zeros would need gigabytes.
const WIDTH_LIMIT: i64 = 1 << 27;

/// Deepest nesting of calls inside arguments.
const NESTING_LIMIT: usize = 1024;

/// An integer as GNU reads it: `strtol`, then cut to 32 bits.
fn parse_m4_int(text: &str) -> Option<i64> {
    Some(i64::from(text.parse::<i64>().ok()? as i32))
}

/// One number as `eval` reads it, with GNU's prefixes and 32-bit wraparound.
fn parse_eval_literal(text: &str) -> Option<i32> {
    // Not `trim`: it takes Unicode white space, which GNU calls bad input.
    let text = text.trim_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r']);
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (digits, radix) = if let Some(hex) = text.strip_prefix("0x").or(text.strip_prefix("0X")) {
        (hex, 16)
    } else if let Some(binary) = text.strip_prefix("0b").or(text.strip_prefix("0B")) {
        (binary, 2)
    } else if text.len() > 1 && text.starts_with('0') {
        (&text[1..], 8)
    } else {
        (text, 10)
    };
    if digits.starts_with('+') {
        return None;
    }
    let value = u64::from_str_radix(digits, radix).ok()? as i32;
    Some(if negative { value.wrapping_neg() } else { value })
}

/// Minimal `eval` for integer literals, including the radix and width form.
/// `None` for every expression and for each case where GNU prints a warning.
fn eval_builtin(args: &[&str]) -> Option<String> {
    let value = parse_eval_literal(args.first()?)?;
    let radix = match args.get(1) {
        Some(&"") | None => 10,
        Some(text) => parse_m4_int(text)?,
    };
    let width = args.get(2).map_or(Some(0), |text| parse_m4_int(text))?;
    if !(2..=36).contains(&radix) || !(0..=WIDTH_LIMIT).contains(&width) || args.len() > 3 {
        return None;
    }
    let mut n = value.unsigned_abs();
    let radix_u = radix as u32;
    let mut digits = Vec::new();
    while n > 0 || digits.is_empty() {
        digits.push(char::from_digit(n % radix_u, radix_u)?);
        n /= radix_u;
    }
    // Not `{:0>width$}`: `format!` panics for a width above 65535.
    let zeros = (width as usize).saturating_sub(digits.len());
    digits.resize(digits.len() + zeros, '0');
    if value < 0 {
        digits.push('-');
    }
    Some(digits.iter().rev().collect())
}

/// The result of a supported builtin, or `None` when only GNU can tell.
fn expand_call(name: &str, args: &[Vec<u8>]) -> Option<Vec<u8>> {
    if name == "substr" {
        let number = |i: usize| args.get(i).map(|arg| parse_m4_int(str::from_utf8(arg).ok()?));
        let length = match number(2) {
            Some(length) => Some(length?),
            None => None,
        };
        return (args.len() <= 3)
            .then_some(number(1)??)
            .map(|start| substr(&args[0], start, length).to_vec());
    }
    let args: Option<Vec<&str>> = args.iter().map(|arg| str::from_utf8(arg).ok()).collect();
    (name == "eval").then(|| eval_builtin(&args?).map(String::into_bytes))?
}

enum Token {
    Byte(u8),
    /// The inside of a quoted string, or a comment with its newline.
    Text(Vec<u8>),
    Word(Vec<u8>),
}

struct Input<'a> {
    text: &'a [u8],
    /// Expansions, which are read again before `text`. Last byte first.
    pushed: Vec<u8>,
    line: usize,
    nesting: usize,
}

impl Input<'_> {
    fn peek(&self) -> Option<u8> {
        self.pushed.last().or(self.text.first()).copied()
    }

    fn next(&mut self) -> Option<u8> {
        if let Some(byte) = self.pushed.pop() {
            return Some(byte);
        }
        let (&byte, rest) = self.text.split_first()?;
        self.text = rest;
        self.line += usize::from(byte == b'\n');
        Some(byte)
    }

    fn token(&mut self) -> Result<Option<Token>, Stop> {
        let line = self.line;
        let Some(first) = self.next() else {
            return Ok(None);
        };
        let mut text = Vec::new();
        if first == b'#' {
            text.push(first);
            while text.last() != Some(&b'\n')
                && let Some(byte) = self.next()
            {
                text.push(byte);
            }
            return Ok(Some(Token::Text(text)));
        }
        if first == b'`' {
            let mut depth = 1;
            while let Some(byte) = self.next() {
                match byte {
                    b'`' => depth += 1,
                    b'\'' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    return Ok(Some(Token::Text(text)));
                }
                text.push(byte);
            }
            return Err(Stop::Error(line, "end of file in string"));
        }
        if !first.is_ascii_alphabetic() && first != b'_' {
            return Ok(Some(Token::Byte(first)));
        }
        text.push(first);
        while let Some(byte) = self.peek().filter(|&b| b.is_ascii_alphanumeric() || b == b'_') {
            text.push(byte);
            self.next();
        }
        Ok(Some(Token::Word(text)))
    }

    /// Replaces a call to a builtin by its result, which is then read again.
    /// `false` when `word` is ordinary text.
    fn call(&mut self, word: &[u8]) -> Result<bool, Stop> {
        let Ok(name) = str::from_utf8(word) else {
            return Ok(false);
        };
        let open = self.peek() == Some(b'(');
        if !ALWAYS.contains(&name) && !(open && NEED_PARENTHESIS.contains(&name)) {
            return Ok(false);
        }
        if name != "substr" && name != "eval" {
            return Err(Stop::Unsupported(format!("`{name}' is not implemented yet")));
        }
        if self.nesting == NESTING_LIMIT {
            return Err(Stop::Unsupported("calls are nested too deeply".to_string()));
        }
        self.nesting += 1;
        let args = self.arguments()?;
        self.nesting -= 1;
        let result = expand_call(name, &args).ok_or_else(|| {
            Stop::Unsupported(format!("this use of `{name}' is not implemented yet"))
        })?;
        self.pushed.extend(result.iter().rev());
        Ok(true)
    }

    /// Reads `(arg, arg)`. Calls inside an argument are expanded, quoted text is not.
    fn arguments(&mut self) -> Result<Vec<Vec<u8>>, Stop> {
        let line = self.line;
        self.next();
        let mut args = vec![Vec::new()];
        let mut depth = 0;
        // White space in front of an argument does not count.
        let mut leading = true;
        while let Some(token) = self.token()? {
            let arg = args.last_mut().expect("one argument is always there");
            match token {
                Token::Byte(b')') if depth == 0 => return Ok(args),
                Token::Byte(b',') if depth == 0 => {
                    args.push(Vec::new());
                    leading = true;
                    continue;
                }
                Token::Byte(byte) if leading && matches!(byte, b' ' | b'\t'..=b'\r') => continue,
                Token::Byte(byte) => {
                    depth += i32::from(byte == b'(') - i32::from(byte == b')');
                    arg.push(byte);
                }
                Token::Text(text) => arg.extend(text),
                Token::Word(word) => {
                    if !self.call(&word)? {
                        arg.extend(word);
                    }
                }
            }
            leading = false;
        }
        Err(Stop::Error(line, "end of file in argument list"))
    }
}

/// Appends the expansion of `text` to `out`, as far as it goes.
fn expand_into(text: &[u8], out: &mut Vec<u8>) -> Result<(), Stop> {
    let mut input = Input {
        text,
        pushed: Vec::new(),
        line: 1,
        nesting: 0,
    };
    while let Some(token) = input.token()? {
        match token {
            Token::Byte(byte) => out.push(byte),
            Token::Text(text) => out.extend(text),
            Token::Word(word) => {
                if !input.call(&word)? {
                    out.extend(word);
                }
            }
        }
    }
    Ok(())
}

fn run_m4_stdin() -> i32 {
    use std::io::Read;
    let mut input = Vec::new();
    if let Err(err) = std::io::stdin().read_to_end(&mut input) {
        eprintln!("m4: cannot read standard input: {err}");
        return 1;
    }
    let mut output = Vec::new();
    let stop = expand_into(&input, &mut output).err();
    // Exit 2 and no output, as for options: a copy of the input would look like success.
    if let Some(Stop::Unsupported(what)) = &stop {
        eprintln!("m4: {what}");
        return 2;
    }
    let code = write_output(&output);
    if let Some(Stop::Error(line, message)) = stop {
        eprintln!("m4:stdin:{line}: ERROR: {message}");
        return 1;
    }
    code
}

/// Writes to standard output and returns the exit status. `print!` would panic
/// on a full disk or a closed pipe.
fn write_output(bytes: &[u8]) -> i32 {
    use std::io::Write;
    let mut stdout = std::io::stdout();
    match stdout.write_all(bytes).and_then(|()| stdout.flush()) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("m4: write error: {err}");
            1
        }
    }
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
        Ok(()) => {
            // The lengths are fine, but nothing has been loaded or run.
            eprintln!("m4: reloading a frozen file is not implemented yet");
            2
        }
        Err(_) => {
            eprintln!("m4: invalid frozen file length");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = arguments().collect();
    let prog = program_name();
    let options = || args.iter().take_while(|a| *a != "--");
    if options().any(|a| a == "--help") {
        std::process::exit(write_output(help_text().as_bytes()));
    }
    if options().any(|a| a == "--version") {
        std::process::exit(write_output(version_text().as_bytes()));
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
        let got = substr(source.as_bytes(), 80, Some(2147483647));
        assert_eq!(got.len(), 20);
        assert_eq!(got, "0".repeat(20).as_bytes());
    }

    #[test]
    fn substr_start_past_end_is_empty() {
        assert_eq!(substr(b"short", 80, Some(2147483647)), b"");
    }

    #[test]
    fn substr_with_a_negative_number_is_empty() {
        assert_eq!(substr(b"short", -1, None), b"");
        assert_eq!(substr(b"short", 0, Some(-1)), b"");
    }

    fn expand(input: impl AsRef<[u8]>) -> Result<Vec<u8>, Stop> {
        let mut out = Vec::new();
        expand_into(input.as_ref(), &mut out).map(|()| out)
    }

    #[test]
    fn plain_text_keeps_every_byte() {
        for text in [&b"Gr\xc3\xbc\xc3\x9fe\n"[..], b"a\xffb", b"it's (, ) define eval\n"] {
            assert_eq!(expand(text), Ok(text.to_vec()));
        }
        assert_eq!(expand("# don't, define(a)\n`x'"), Ok(b"# don't, define(a)\nx".to_vec()));
    }

    #[test]
    fn unimplemented_builtins_are_refused() {
        for text in ["define(`x', `y')x", "a dnl b", "eval(1+2)", "eval(1,1)", "substr(a, b)"] {
            assert!(matches!(expand(text), Err(Stop::Unsupported(_))), "{text}");
        }
        assert!(matches!(expand("eval(1,10,2147483647)"), Err(Stop::Unsupported(_))));
        let deep = "eval(".repeat(100_000);
        assert!(matches!(expand(deep), Err(Stop::Unsupported(_))));
    }

    #[test]
    fn unfinished_input_is_an_error() {
        assert_eq!(expand("a\n`b\n"), Err(Stop::Error(2, "end of file in string")));
        let want = Err(Stop::Error(2, "end of file in argument list"));
        assert_eq!(expand("a\nsubstr(\nb,"), want);
    }

    #[test]
    fn calls_expand_as_in_gnu() {
        for (text, want) in [
            ("substr( abc ,1)|", "bc |"),
            ("substr(`a,b',0,2)", "a,"),
            ("substr(``eval(3)'',0)", "eval(3)"),
            ("substr(`xeval(3)',1)", "3"),
            ("substr(ab`'c,1)d", "bcd"),
            ("substr(xsubstr(abc,1),1)", "bc"),
            ("substr(substr(`x ab',1),0)", " ab"),
            ("substr(abcdef,eval(4294967297),2)", "bc"),
            ("eval(4294967295) eval(0x80000000) eval(010) eval(0b11)", "-1 -2147483648 8 3"),
            ("eval(-7,2,8) eval(35,36) eval(0)", "-00000111 z 0"),
        ] {
            assert_eq!(expand(text), Ok(want.into()), "{text}");
        }
        // Only the white space of C is skipped, not that of Unicode.
        assert_eq!(expand("eval(`\t\x0b 1\x0c')"), Ok("1".into()));
        for text in ["eval(\u{a0}1)", "eval(1\u{85})", "eval(1\u{2003})"] {
            assert!(matches!(expand(text), Err(Stop::Unsupported(_))), "{text}");
        }
        for width in [65_535, 65_536, 2_000_000] {
            let got = expand(format!("eval(-7,10,{width})")).unwrap();
            assert_eq!((got.len(), &got[..2], got.last()), (width + 1, &b"-0"[..], Some(&b'7')));
        }
    }

    #[test]
    fn official_substr_overflow_input_does_not_escape_the_source() {
        let input = "substr(eval(0,2,100),80,eval(0x7fffffff))\n";
        let output = expand(input);
        assert_eq!(output, Ok(format!("{}\n", "0".repeat(20)).into_bytes()));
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
