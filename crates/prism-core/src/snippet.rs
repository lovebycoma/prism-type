//! Snippet text with variables: `{date}`, `{time}`, `{date:yyyy-mm-dd}`, and
//! `{random}`.
//!
//! `{random}` is random text, new at each use, such as a password: 32
//! characters from capitals, small letters, digits, and symbols, with at
//! least one digit and one symbol. Options follow a colon, separated by
//! spaces: a length, the kinds to use (`upper`, `lower`, `digits`, `symbols`;
//! all four when none is named), `digits=2` or `symbols=2` for how many at
//! least (which never drops the other kinds), and `clear` to leave out
//! characters that look alike (0 O o 1 l I). `{random:16 lower digits}` and
//! `{random:20 clear symbols=3}` both work.
//!
//! Formats follow spreadsheet conventions: `yyyy`, `yy`, `M`/`MM`, `d`/`dd`,
//! `MMM`/`MMMM` (Mar, March), `H`/`HH` (24-hour), `h`/`hh` (12-hour), `m`/`mm`, `s`/`ss`, `AM/PM`,
//! `오전/오후`, `ddd`/`dddd` (Mon, Monday), and `aaa`/`aaaa` (월, 월요일).
//! A lowercase `m` or `mm` means minutes right after an hour or before
//! seconds, and the month anywhere else, so `yyyy mm dd` and `HH:mm` both
//! read naturally. Text in single quotes stays as written.

/// A wall-clock time, already in the user's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalTime {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    /// 1 to 31.
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// 0 is Sunday.
    pub weekday: u32,
}

impl LocalTime {
    /// The time in UTC, for when no time zone is known.
    pub fn utc_now() -> LocalTime {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        LocalTime::from_unix(secs)
    }

    /// Splits seconds since 1970 into calendar fields, without a time zone.
    pub fn from_unix(secs: i64) -> LocalTime {
        let days = secs.div_euclid(86_400);
        let rest = secs.rem_euclid(86_400) as u32;
        // Howard Hinnant's days-to-civil algorithm.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        LocalTime {
            year,
            month,
            day,
            hour: rest / 3600,
            minute: rest / 60 % 60,
            second: rest % 60,
            weekday: (days + 4).rem_euclid(7) as u32,
        }
    }
}

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS_KO: [&str; 7] = ["일", "월", "화", "수", "목", "금", "토"];

const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!@#$%^&*()-_=+[];:,.?";
/// Characters that look alike in many fonts.
const AMBIGUOUS: &str = "0Oo1lI";

/// What `{random}` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Random {
    pub length: usize,
    pub upper: bool,
    pub lower: bool,
    pub digits: bool,
    pub symbols: bool,
    /// At least this many digits and symbols, when their kind is used.
    pub min_digits: usize,
    pub min_symbols: usize,
    /// Leaves out characters that look alike (0 O o 1 l I).
    pub clear: bool,
}

impl Default for Random {
    fn default() -> Self {
        Random {
            length: 32,
            upper: true,
            lower: true,
            digits: true,
            symbols: true,
            min_digits: 1,
            min_symbols: 1,
            clear: false,
        }
    }
}

impl Random {
    pub const MAX_LENGTH: usize = 256;

    /// Reads the options after `random:`. `None` when one is unknown.
    pub fn parse(options: &str) -> Option<Random> {
        let mut r = Random::default();
        // Kinds named alone pick the kinds; one with a count only sets it.
        let mut named = [false; 4];
        let mut minimum = [None; 4];
        for word in options.split([' ', ',']).filter(|w| !w.is_empty()) {
            let (name, count) = match word.split_once('=') {
                Some((name, count)) => (name, Some(count.parse::<usize>().ok()?)),
                None => (word, None),
            };
            let kind = ["upper", "lower", "digits", "symbols"]
                .iter()
                .position(|k| name.eq_ignore_ascii_case(k));
            match (kind, count) {
                (Some(i), None) => named[i] = true,
                (Some(i), Some(_)) if i >= 2 => minimum[i] = count,
                (None, None) if name.eq_ignore_ascii_case("clear") => r.clear = true,
                (None, None) => r.length = name.parse().ok()?,
                _ => return None,
            }
        }
        if named.contains(&true) {
            r.upper = named[0];
            r.lower = named[1];
            r.digits = named[2] || minimum[2].is_some();
            r.symbols = named[3] || minimum[3].is_some();
        }
        r.min_digits = minimum[2].unwrap_or(1);
        r.min_symbols = minimum[3].unwrap_or(1);
        r.length = r.length.clamp(1, Self::MAX_LENGTH);
        Some(r)
    }

    /// The variable that makes this, as snippet text: `{random:16 lower digits}`.
    pub fn variable(&self) -> String {
        let default = Random::default();
        let mut words = Vec::new();
        if self.length != default.length {
            words.push(self.length.to_string());
        }
        let all = self.upper && self.lower && self.digits && self.symbols;
        // A count alone keeps every kind, so when some kind is off, one of
        // the others is also named alone (`digits digits=3`).
        let mut named = all;
        for (on, name, min) in [
            (self.upper, "upper", 1),
            (self.lower, "lower", 1),
            (self.digits, "digits", self.min_digits),
            (self.symbols, "symbols", self.min_symbols),
        ] {
            if on && (min == 1 || !named) && !all {
                words.push(name.to_string());
                named = true;
            }
            if on && min != 1 {
                words.push(format!("{name}={min}"));
            }
        }
        if self.clear {
            words.push("clear".into());
        }
        if words.is_empty() {
            "{random}".into()
        } else {
            format!("{{random:{}}}", words.join(" "))
        }
    }

    /// Random text from bytes of `source`, which must be unpredictable.
    pub fn generate(&self, source: &mut dyn FnMut(&mut [u8])) -> String {
        let usable = |on: bool, set: &str| -> Vec<char> {
            set.chars()
                .filter(|c| on && !(self.clear && AMBIGUOUS.contains(*c)))
                .collect()
        };
        let digits = usable(self.digits, DIGITS);
        let symbols = usable(self.symbols, SYMBOLS);
        let mut pool = usable(self.upper, UPPER);
        pool.extend(usable(self.lower, LOWER));
        pool.extend(&digits);
        pool.extend(&symbols);
        // No kind at all: letters, so something still comes out.
        if pool.is_empty() {
            pool = LOWER.chars().collect();
        }
        let length = self.length.clamp(1, Self::MAX_LENGTH);
        // Without bias: a draw past the last full multiple is thrown away.
        let mut below = |n: usize| -> usize {
            let limit = (u16::MAX as usize + 1) / n * n;
            loop {
                let mut bytes = [0u8; 2];
                source(&mut bytes);
                let draw = u16::from_le_bytes(bytes) as usize;
                if draw < limit {
                    return draw % n;
                }
            }
        };
        let mut out = Vec::with_capacity(length);
        for (set, min) in [(&digits, self.min_digits), (&symbols, self.min_symbols)] {
            for _ in 0..min {
                if !set.is_empty() && out.len() < length {
                    out.push(set[below(set.len())]);
                }
            }
        }
        while out.len() < length {
            out.push(pool[below(pool.len())]);
        }
        for i in (1..out.len()).rev() {
            out.swap(i, below(i + 1));
        }
        out.into_iter().collect()
    }
}

/// Unpredictable bytes from the system.
pub fn system_random(bytes: &mut [u8]) {
    use std::hash::{BuildHasher, Hasher};
    use std::io::Read;
    let read = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(bytes));
    if read.is_err() {
        // The standard library seeds each hasher from the system as well.
        for chunk in bytes.chunks_mut(8) {
            let value = std::collections::hash_map::RandomState::new()
                .build_hasher()
                .finish();
            chunk.copy_from_slice(&value.to_le_bytes()[..chunk.len()]);
        }
    }
}

/// Fills the variables in a snippet. Unknown `{...}` stays as written.
pub fn render(template: &str, now: &LocalTime) -> String {
    render_with(template, now, &mut system_random)
}

/// Like `render`, with the bytes `{random}` draws from.
pub fn render_with(template: &str, now: &LocalTime, source: &mut dyn FnMut(&mut [u8])) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = &after[..end];
        // The earlier brace didn't open a variable ({ return {date} }).
        if let Some(next) = inner.rfind('{') {
            out.push_str(&rest[start..=start + next]);
            rest = &after[next..];
            continue;
        }
        let (name, fmt) = match inner.split_once(':') {
            Some((name, fmt)) => (name.trim(), Some(fmt)),
            None => (inner.trim(), None),
        };
        let random = (name == "random")
            .then(|| Random::parse(fmt.unwrap_or("")))
            .flatten();
        match name {
            _ if random.is_some() => {
                out.push_str(&random.unwrap_or_default().generate(source));
            }
            "date" => out.push_str(&format(fmt.unwrap_or("yyyy-MM-dd"), now)),
            "time" => out.push_str(&format(fmt.unwrap_or("HH:mm"), now)),
            _ => {
                out.push('{');
                out.push_str(inner);
                out.push('}');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Text(String),
    Year(usize),
    Month(usize),
    /// Lowercase `m`/`mm`: minutes or month, decided by its neighbors.
    MinuteOrMonth(usize),
    Day(usize),
    Weekday(usize),
    WeekdayKo(usize),
    Hour24(usize),
    Hour12(usize),
    Second(usize),
    AmPm,
    AmPmKo,
}

fn tokenize(fmt: &str) -> Vec<Token> {
    let chars: Vec<char> = fmt.chars().collect();
    let mut tokens = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    let run = |i: usize, c: char| chars[i..].iter().take_while(|&&x| x == c).count();
    let starts = |i: usize, s: &str| {
        let s: Vec<char> = s.chars().collect();
        chars[i..].starts_with(&s)
    };
    while i < chars.len() {
        let c = chars[i];
        let token = if c == '\'' {
            let close = chars[i + 1..].iter().position(|&x| x == '\'');
            let end = close.map_or(chars.len(), |p| i + 1 + p);
            text.extend(&chars[i + 1..end]);
            i = (end + 1).min(chars.len());
            continue;
        } else if starts(i, "AM/PM") || starts(i, "am/pm") {
            i += 5;
            Token::AmPm
        } else if starts(i, "오전/오후") {
            i += 5;
            Token::AmPmKo
        } else {
            let n = run(i, c);
            let token = match c {
                'y' => Some(Token::Year(n)),
                'M' => Some(Token::Month(n)),
                'm' => Some(Token::MinuteOrMonth(n)),
                'd' if n >= 3 => Some(Token::Weekday(n)),
                'd' => Some(Token::Day(n)),
                'a' if n >= 3 => Some(Token::WeekdayKo(n)),
                'H' => Some(Token::Hour24(n)),
                'h' => Some(Token::Hour12(n)),
                's' => Some(Token::Second(n)),
                _ => None,
            };
            match token {
                Some(t) => {
                    i += n;
                    t
                }
                None => {
                    text.push(c);
                    i += 1;
                    continue;
                }
            }
        };
        if !text.is_empty() {
            tokens.push(Token::Text(std::mem::take(&mut text)));
        }
        tokens.push(token);
    }
    if !text.is_empty() {
        tokens.push(Token::Text(text));
    }
    tokens
}

/// Formats `now` with a spreadsheet-style pattern such as `yyyy-mm-dd HH:mm`.
pub fn format(fmt: &str, now: &LocalTime) -> String {
    let tokens = tokenize(fmt);
    let is_field = |t: &Token| !matches!(t, Token::Text(_));
    let mut out = String::new();
    for (i, token) in tokens.iter().enumerate() {
        let prev = tokens[..i].iter().rev().find(|t| is_field(t));
        let next = tokens[i + 1..].iter().find(|t| is_field(t));
        let pad = |value: u32, n: usize| {
            if n >= 2 {
                format!("{value:02}")
            } else {
                value.to_string()
            }
        };
        let hour12 = match now.hour % 12 {
            0 => 12,
            h => h,
        };
        match token {
            Token::Text(t) => out.push_str(t),
            Token::Year(n) if *n <= 2 => out.push_str(&format!("{:02}", now.year.rem_euclid(100))),
            Token::Year(_) => out.push_str(&now.year.to_string()),
            Token::Month(n) if *n >= 3 => {
                let name = MONTHS[(now.month as usize + 11) % 12];
                out.push_str(if *n == 3 { &name[..3] } else { name });
            }
            Token::Month(n) => out.push_str(&pad(now.month, *n)),
            Token::MinuteOrMonth(n) => {
                let minute = matches!(prev, Some(Token::Hour24(_) | Token::Hour12(_)))
                    || matches!(next, Some(Token::Second(_)));
                out.push_str(&pad(if minute { now.minute } else { now.month }, *n));
            }
            Token::Day(n) => out.push_str(&pad(now.day, *n)),
            Token::Weekday(n) => {
                let name = WEEKDAYS[now.weekday as usize % 7];
                out.push_str(if *n == 3 { &name[..3] } else { name });
            }
            Token::WeekdayKo(n) => {
                out.push_str(WEEKDAYS_KO[now.weekday as usize % 7]);
                if *n >= 4 {
                    out.push_str("요일");
                }
            }
            Token::Hour24(n) => out.push_str(&pad(now.hour, *n)),
            Token::Hour12(n) => out.push_str(&pad(hour12, *n)),
            Token::Second(n) => out.push_str(&pad(now.second, *n)),
            Token::AmPm => out.push_str(if now.hour < 12 { "AM" } else { "PM" }),
            Token::AmPmKo => out.push_str(if now.hour < 12 { "오전" } else { "오후" }),
        }
    }
    out
}

/// What becomes of what a command prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Printed {
    /// Typed at the cursor.
    #[default]
    Typed,
    /// Shown at the cursor for a moment.
    Shown,
    /// Dropped: the command only does something.
    Dropped,
}

/// A shell that runs commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    program: String,
    /// It takes its arguments as `$argv` and quotes in its own way.
    fish: bool,
}

impl Default for Shell {
    fn default() -> Self {
        Shell {
            program: "/bin/sh".into(),
            fish: false,
        }
    }
}

impl Shell {
    /// The shell at a path, when it is one whose quoting is known: a value
    /// must never run as code.
    pub fn new(program: &str) -> Option<Shell> {
        let name = program.rsplit('/').next().unwrap_or_default();
        let fish = name == "fish";
        let sh = ["sh", "bash", "zsh", "dash", "ash", "ksh", "mksh", "oksh"];
        (fish || sh.contains(&name)).then(|| Shell {
            program: program.into(),
            fish,
        })
    }

    /// Its name, such as `fish`.
    pub fn name(&self) -> &str {
        self.program.rsplit('/').next().unwrap_or_default()
    }

    /// Argument `n` as a word of its own.
    fn argument(&self, n: usize) -> String {
        if self.fish {
            format!("\"$argv[{n}]\"")
        } else {
            format!("\"${{{n}}}\"")
        }
    }

    /// Argument `n` between double quotes.
    fn quoted_argument(&self, n: usize) -> String {
        if self.fish {
            // Between the quotes, a `[` after it would pick characters.
            format!("\"{}\"", self.argument(n))
        } else {
            format!("${{{n}}}")
        }
    }
}

/// A snippet that runs a command instead of inserting text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Command {
    /// Run by `shell`. Placeholders and variables in it reach the shell as
    /// arguments, never as code (see `command_script`).
    pub command: String,
    pub shell: Shell,
    pub printed: Printed,
    /// Runs it as root through polkit (`pkexec`).
    pub root: bool,
    /// Seconds a command whose output is used may run; 0 is no limit.
    pub timeout: u32,
    /// A preset to run instead of the command. Not empty.
    pub preset: String,
}

impl Command {
    /// Whether it runs a shell command, which commands that may not run
    /// stop; a preset checks for itself.
    pub fn is_shell(&self) -> bool {
        self.preset.is_empty()
    }
}

/// A command ready to start: the script for the shell and its arguments, or
/// a preset with the values typed for the snippet's placeholders.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Run {
    pub script: String,
    pub shell: Shell,
    pub args: Vec<String>,
    pub printed: Printed,
    pub root: bool,
    /// Seconds before a command whose output is used is stopped; 0 never.
    pub timeout: u32,
    /// The preset to run instead, and the values for its placeholders.
    pub preset: Option<String>,
    pub values: Vec<(String, String)>,
}

impl Run {
    /// The program and arguments that run it.
    pub fn argv(&self) -> Vec<String> {
        let mut argv = Vec::with_capacity(self.args.len() + 5);
        if self.root {
            argv.push("pkexec".to_string());
        }
        // What comes before the arguments: `$0`, or in fish, which has none,
        // the end of its own options.
        let first = if self.shell.fish { "--" } else { "prism-type" };
        argv.extend([&self.shell.program, "-c", &self.script, first].map(String::from));
        argv.extend(self.args.iter().cloned());
        argv
    }
}

/// A word of a sentence snippet as typed: its keys read as Latin letters,
/// as Hangul, and as the field shows them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Word {
    pub latin: String,
    pub hangul: String,
    pub shown: String,
}

impl Word {
    /// What a placeholder takes from the word: as shown, unless Hangul mode
    /// left stray jamo (ㅛㅛㅛㅛ typed for yyyy), which were letters.
    pub fn value(&self) -> &str {
        let jamo = |c: char| ('\u{3131}'..='\u{318e}').contains(&c);
        if self.shown.chars().any(jamo) && self.latin.is_ascii() {
            &self.latin
        } else {
            &self.shown
        }
    }
}

/// What a placeholder takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Any word; in a command, not one that starts with `-`, which the
    /// command could read as an option.
    Plain,
    /// Digits, with one dot at most (`{n:number}`).
    Number,
    /// Letters, digits, `_`, `.`, and `-` after the start (`{x:word}`).
    Word,
    /// The rest of a sentence up to the word after it (`{x:text}`); in a
    /// command, not one that starts with `-`.
    Text,
}

/// A word of a name: literal, or a placeholder that takes one word
/// (`{name}`, `{name:kind}`) or the words up to the next literal
/// (`{name:text}`).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Literal(String),
    One(String, Kind),
    Rest(String, Kind),
}

fn parts(name: &str) -> Vec<Part> {
    // Punctuation right after a placeholder is the word that ends it
    // (`{prompt:text};` reads as `{prompt:text} ;`).
    let words = name.split_whitespace().flat_map(|word| {
        let split = word
            .starts_with('{')
            .then(|| word.rfind('}'))
            .flatten()
            .map(|at| word.split_at(at + 1))
            .filter(|(_, end)| !end.is_empty() && !end.chars().any(char::is_alphanumeric));
        match split {
            Some((placeholder, end)) => vec![placeholder, end],
            None => vec![word],
        }
    });
    words
        .map(|word| {
            let inner = word
                .strip_prefix('{')
                .and_then(|w| w.strip_suffix('}'))
                .filter(|w| !w.is_empty() && !w.contains(['{', '}']));
            let Some(inner) = inner else {
                return Part::Literal(word.to_string());
            };
            let (p, kind) = match inner.split_once(':') {
                Some((p, "number")) => (p, Kind::Number),
                Some((p, "word")) => (p, Kind::Word),
                Some((p, "text")) => (p, Kind::Text),
                Some(_) => return Part::Literal(word.to_string()),
                None => (inner, Kind::Plain),
            };
            match (p.is_empty(), kind) {
                (true, _) => Part::Literal(word.to_string()),
                (false, Kind::Text) => Part::Rest(p.to_string(), kind),
                (false, _) => Part::One(p.to_string(), kind),
            }
        })
        .collect()
}

/// The kinds a placeholder may name after a colon.
const KINDS: [&str; 3] = ["number", "word", "text"];

/// A placeholder in `name` with a kind that doesn't exist (`{x:any}`),
/// which then stays a literal word of the name.
pub fn unknown_kind(name: &str) -> Option<String> {
    name.split_whitespace().find_map(|word| {
        let inner = word.strip_prefix('{')?;
        let inner = &inner[..inner.find('}')?];
        let (p, kind) = inner.split_once(':')?;
        (!p.is_empty() && !KINDS.contains(&kind)).then(|| word[..inner.len() + 2].to_string())
    })
}

/// Whether `name` has placeholders, so it can only be typed as a sentence
/// snippet.
pub fn has_placeholders(name: &str) -> bool {
    parts(name).iter().any(|p| !matches!(p, Part::Literal(_)))
}

/// Why `value` can't go where a placeholder of `kind` sits.
fn refusal(name: &str, value: &str, kind: Kind, command: bool) -> Option<String> {
    let ok = match kind {
        Kind::Plain | Kind::Text => !(command && value.starts_with('-')),
        Kind::Number => {
            !value.is_empty()
                && value.chars().all(|c| c.is_ascii_digit() || c == '.')
                && value.matches('.').count() <= 1
        }
        Kind::Word => {
            !value.starts_with('-')
                && value
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-'))
        }
    };
    (!ok).then(|| match kind {
        Kind::Plain | Kind::Text => {
            format!("Prism: {{{name}}} can't start with - in a command, which could read it as an option")
        }
        Kind::Number => format!("Prism: {{{name}}} takes a number"),
        _ => format!("Prism: {{{name}}} takes one word of letters and digits"),
    })
}

/// Placeholder names and the values typed for them.
pub type Values = Vec<(String, String)>;

/// Whether a sentence placeholder (`{name:text}`) in `name` has nothing
/// after it, so the snippet never expands: the sentence would have no
/// end of its own (`AI {prompt:text} !` has one).
pub fn open_sentence(name: &str) -> bool {
    let parts = parts(name);
    parts
        .iter()
        .position(|p| matches!(p, Part::Rest(..)))
        .is_some_and(|i| {
            i + 1 == parts.len()
                || parts.iter().filter(|p| matches!(p, Part::Rest(..))).count() > 1
                || !parts[i + 1..].iter().all(|p| matches!(p, Part::Literal(_)))
        })
}

/// Whether `name` ends in a one-word placeholder and punctuation
/// (`claude {prompt};`), which looks like a sentence but takes one word.
pub fn one_word_sentence(name: &str) -> bool {
    let parts = parts(name);
    matches!(
        parts.as_slice(),
        [.., Part::One(..), Part::Literal(end)] if !end.chars().any(char::is_alphanumeric)
    )
}

fn literal_fits(lit: &str, w: &Word) -> bool {
    *lit == w.latin || *lit == w.hangul || *lit == w.shown
}

/// How `words` fit `name`: the placeholder values with how many literal
/// words matched (more is a closer match), or why a value doesn't fit.
/// `command` keeps values that start with `-` out of plain placeholders.
pub fn match_name(
    name: &str,
    words: &[Word],
    command: bool,
) -> Option<Result<(usize, Values), String>> {
    let parts = parts(name);
    if parts.is_empty() || open_sentence(name) {
        return None;
    }
    let mut words = words.to_vec();
    // The end of a sentence may be punctuation joined to its last word
    // (AI 날씨 알려줘!).
    if parts.iter().any(|p| matches!(p, Part::Rest(..)))
        && let Some(Part::Literal(end)) = parts.last()
        && !end.chars().any(char::is_alphanumeric)
        && let Some(last) = words.last()
        && last.shown.len() > end.len()
        && last.shown.ends_with(end.as_str())
    {
        let cut = |t: &str| t.strip_suffix(end.as_str()).unwrap_or(t).to_string();
        let last = words.pop().unwrap_or_default();
        words.push(Word {
            latin: cut(&last.latin),
            hangul: cut(&last.hangul),
            shown: cut(&last.shown),
        });
        words.push(Word {
            latin: end.clone(),
            hangul: end.clone(),
            shown: end.clone(),
        });
    }
    let rest = parts.iter().position(|p| matches!(p, Part::Rest(..)));
    // Words the sentence placeholder takes: all but those of the other parts.
    let taken = match rest {
        Some(_) => words
            .len()
            .checked_sub(parts.len() - 1)
            .filter(|&n| n > 0)?,
        None if words.len() == parts.len() => 1,
        None => return None,
    };
    let mut values = Vec::new();
    let mut literals = 0;
    let mut refused = None;
    let mut w = 0;
    for part in &parts {
        match part {
            Part::Literal(lit) => {
                if !literal_fits(lit, &words[w]) {
                    return None;
                }
                literals += 1;
                w += 1;
            }
            Part::One(p, kind) => {
                let value = words[w].value().to_string();
                refused = refused.or_else(|| refusal(p, &value, *kind, command));
                values.push((p.clone(), value));
                w += 1;
            }
            Part::Rest(p, kind) => {
                let sentence: Vec<&str> = words[w..w + taken]
                    .iter()
                    .map(|w| w.shown.as_str())
                    .collect();
                let value = sentence.join(" ");
                refused = refused.or_else(|| refusal(p, &value, *kind, command));
                values.push((p.clone(), value));
                w += taken;
            }
        }
    }
    Some(refused.map_or(Ok((literals, values)), Err))
}

/// Whether more words typed after `words` could still match `name`, so
/// Space must not expand a shorter name yet (`today date {format}` while
/// `today date {format} utc` exists). A sentence placeholder that already
/// has its end doesn't wait.
pub fn may_continue(name: &str, words: &[Word]) -> bool {
    let parts = parts(name);
    if parts.iter().any(|p| matches!(p, Part::Rest(..))) {
        if match_name(name, words, true).is_some() {
            return false;
        }
        // The words so far fit the literal words before the sentence.
        return parts
            .iter()
            .zip(words)
            .take_while(|(p, _)| !matches!(p, Part::Rest(..)))
            .all(|(p, w)| match p {
                Part::Literal(lit) => literal_fits(lit, w),
                _ => true,
            });
    }
    parts.len() > words.len()
        && parts.iter().zip(words).all(|(p, w)| match p {
            Part::Literal(lit) => literal_fits(lit, w),
            _ => true,
        })
}

/// Why `words` miss a name whose literal words they start with, for a
/// note when nothing matched (`ai {prompt};` with a whole sentence).
pub fn near_miss<'a>(names: impl Iterator<Item = &'a String>, words: &[Word]) -> Option<String> {
    let name = names
        .filter(|n| {
            let parts = parts(n);
            let literals: Vec<_> = parts
                .iter()
                .zip(words)
                .take_while(|(p, _)| matches!(p, Part::Literal(_)))
                .collect();
            !literals.is_empty()
                && literals.iter().all(|(p, w)| match p {
                    Part::Literal(lit) => literal_fits(lit, w),
                    _ => false,
                })
        })
        .max_by_key(|n| parts(n).len())?;
    Some(if one_word_sentence(name) {
        format!("Prism: \"{name}\" takes one word there; use {{name:text}} for a sentence")
    } else if open_sentence(name) {
        format!("Prism: \"{name}\" needs a word after its {{name:text}} to end the sentence")
    } else {
        format!("Prism: the words don't fit \"{name}\"")
    })
}

/// The best-matching name among `names` (each with whether it runs a
/// command) for `words`, or why the closest one refused a value.
pub fn best_match<'a>(
    names: impl Iterator<Item = (&'a String, bool)>,
    words: &[Word],
) -> Option<Result<(&'a String, Values), String>> {
    let mut best: Option<(&'a String, usize, Values)> = None;
    let mut refused: Option<(usize, String)> = None;
    for (name, command) in names {
        match match_name(name, words, command) {
            Some(Ok((score, values))) => {
                // More literal words first; among equals, the fewest placeholders.
                let better = best.as_ref().is_none_or(|(n, s, v)| {
                    (
                        score,
                        std::cmp::Reverse(values.len()),
                        std::cmp::Reverse(name),
                    ) > (*s, std::cmp::Reverse(v.len()), std::cmp::Reverse(*n))
                });
                if better {
                    best = Some((name, score, values));
                }
            }
            Some(Err(why)) => {
                let score = parts(name).len();
                if refused.as_ref().is_none_or(|(s, _)| score > *s) {
                    refused = Some((score, why));
                }
            }
            None => {}
        }
    }
    match (best, refused) {
        (Some((name, _, values)), _) => Some(Ok((name, values))),
        (None, Some((_, why))) => Some(Err(why)),
        (None, None) => None,
    }
}

/// Puts placeholder values in a snippet's text: `{format}` and
/// `{format:word}` both take the value of `format`.
pub fn fill(template: &str, values: &[(String, String)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        // Values are inserted as they are, never expanded again.
        let found = after.split_once('}').and_then(|(inner, next)| {
            let name = match inner.split_once(':') {
                Some((name, kind)) if KINDS.contains(&kind) => name,
                _ => inner,
            };
            let (_, value) = values.iter().find(|(n, _)| n == name)?;
            Some((value, next))
        });
        match found {
            Some((value, next)) => {
                out.push_str(value);
                rest = next;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Builds the script for `shell` from a command snippet. Each placeholder
/// and variable (`{date}`, `{random}`) becomes a positional argument, quoted
/// for where it sits, so a typed value never runs as shell code. Other
/// braces (`${HOME}`, awk's `{print}`) stay as written.
pub fn command_script(
    template: &str,
    shell: &Shell,
    values: &[(String, String)],
    now: &LocalTime,
    source: &mut dyn FnMut(&mut [u8]),
) -> (String, Vec<String>) {
    #[derive(PartialEq, Clone, Copy)]
    enum Quote {
        None,
        Single,
        Double,
    }
    /// What ends a nested command.
    enum End {
        /// The closing parenthesis of `$(`, with the number of parentheses
        /// open inside it.
        Paren(u32),
        Backtick,
    }
    let mut script = String::with_capacity(template.len());
    let mut args = Vec::new();
    let mut quote = Quote::None;
    // Commands inside `$(…)` and backticks have their own quoting, so each
    // entry saves the quote that was open around one.
    let mut outer: Vec<(End, Quote)> = Vec::new();
    let mut chars = template.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            // In fish it escapes a quote in single quotes too.
            '\\' if quote != Quote::Single || shell.fish => {
                script.push(c);
                if let Some((_, next)) = chars.next() {
                    script.push(next);
                }
                continue;
            }
            // Quotes inside a comment have no effect; it ends with the line.
            '#' if quote == Quote::None
                && !template[..i].ends_with(|c: char| {
                    !(c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')'))
                }) =>
            {
                script.push(c);
                while let Some((_, next)) = chars.next_if(|&(_, next)| next != '\n') {
                    script.push(next);
                }
                continue;
            }
            '(' if quote != Quote::Single && template[..i].ends_with('$') => {
                outer.push((End::Paren(0), quote));
                quote = Quote::None;
            }
            '(' if quote == Quote::None => {
                if let Some((End::Paren(open), _)) = outer.last_mut() {
                    *open += 1;
                }
            }
            ')' if quote == Quote::None => match outer.last_mut() {
                Some((End::Paren(0), around)) => {
                    quote = *around;
                    outer.pop();
                }
                Some((End::Paren(open), _)) => *open -= 1,
                _ => {}
            },
            '`' if quote != Quote::Single && !shell.fish => match outer.last() {
                Some((End::Backtick, around)) => {
                    quote = *around;
                    outer.pop();
                }
                _ => {
                    outer.push((End::Backtick, quote));
                    quote = Quote::None;
                }
            },
            '\'' if quote != Quote::Double => {
                quote = if quote == Quote::Single {
                    Quote::None
                } else {
                    Quote::Single
                };
            }
            '"' if quote != Quote::Single => {
                quote = if quote == Quote::Double {
                    Quote::None
                } else {
                    Quote::Double
                };
            }
            '{' if !template[..i].ends_with('$') => {
                if let Some(end) = closing(&template[i + 1..]) {
                    let inner = &template[i + 1..i + 1 + end];
                    if let Some(value) = argument(inner, values, now, source) {
                        args.push(value);
                        let n = args.len();
                        match quote {
                            Quote::None => script.push_str(&shell.argument(n)),
                            Quote::Double => script.push_str(&shell.quoted_argument(n)),
                            Quote::Single => {
                                script.push_str(&format!("'{}'", shell.argument(n)));
                            }
                        }
                        while chars.peek().is_some_and(|&(j, _)| j <= i + 1 + end) {
                            chars.next();
                        }
                        continue;
                    }
                }
            }
            _ => {}
        }
        script.push(c);
    }
    (script, args)
}

/// Where the `}` that closes a `{` sits in `rest`, the text after it,
/// counting braces inside (`date:{format}`).
fn closing(rest: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in rest.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return Some(i),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The value of `{inner}` in a command, when it is a placeholder or a
/// variable.
fn argument(
    inner: &str,
    values: &[(String, String)],
    now: &LocalTime,
    source: &mut dyn FnMut(&mut [u8]),
) -> Option<String> {
    let bare = inner.trim();
    let bare = match bare.split_once(':') {
        Some((n, kind)) if KINDS.contains(&kind) => n,
        _ => bare,
    };
    if let Some((_, v)) = values.iter().find(|(n, _)| n == bare) {
        return Some(v.clone());
    }
    let name = inner.split(':').next().unwrap_or("").trim();
    if !matches!(name, "date" | "time" | "random") {
        return None;
    }
    let variable = format!("{{{}}}", fill(inner, values));
    let value = render_with(&variable, now, source);
    (value != variable).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tuesday, March 5, 2024, 14:07:09.
    const NOW: LocalTime = LocalTime {
        year: 2024,
        month: 3,
        day: 5,
        hour: 14,
        minute: 7,
        second: 9,
        weekday: 2,
    };

    fn word(text: &str) -> Word {
        Word {
            latin: text.to_string(),
            hangul: String::new(),
            shown: text.to_string(),
        }
    }

    fn words(text: &str) -> Vec<Word> {
        text.split_whitespace().map(word).collect()
    }

    #[test]
    fn names_match_with_placeholders() {
        let ok = |name: &str, typed: &str, command: bool| {
            match_name(name, &words(typed), command).and_then(Result::ok)
        };
        let (score, values) = ok("today date {format}", "today date yyyymmdd", false).unwrap();
        assert_eq!(score, 2);
        assert_eq!(values, [("format".to_string(), "yyyymmdd".to_string())]);
        assert!(ok("today {format}", "today date yyyymmdd", false).is_none());
        assert!(ok("today date", "today date yyyymmdd", false).is_none());
        // The closest name wins.
        let names = [
            "today {a} {b}".to_string(),
            "today date {format}".to_string(),
        ];
        let w = words("today date yyyymmdd");
        let found = best_match(names.iter().map(|n| (n, false)), &w);
        assert_eq!(found.unwrap().unwrap().0, "today date {format}");
        // Typed in Hangul mode, a literal matches by its keys.
        let w = vec![Word {
            latin: "dhsmf".into(),
            hangul: "오늘".into(),
            shown: "오늘".into(),
        }];
        assert!(match_name("오늘", &w, false).is_some());
        // Stray jamo were letters.
        let w = Word {
            latin: "yyyy".into(),
            hangul: "ㅛㅛㅛㅛ".into(),
            shown: "ㅛㅛㅛㅛ".into(),
        };
        assert_eq!(
            match_name("x {f}", &[word("x"), w], false)
                .unwrap()
                .unwrap()
                .1[0]
                .1,
            "yyyy"
        );
        assert!(has_placeholders("today date {format}"));
        assert!(!has_placeholders("sig"));
    }

    #[test]
    fn sentence_placeholders_need_an_end() {
        assert!(open_sentence("ai {prompt:text}"));
        assert!(!open_sentence("ai {prompt:text} !"));
        assert!(open_sentence("ai {a:text} x {b:text} !"));
        assert!(!open_sentence("today {format}"));
        let ok =
            |name: &str, typed: &str| match_name(name, &words(typed), true).and_then(Result::ok);
        assert!(ok("ai {prompt:text}", "ai what is rust").is_none());
        let (_, values) = ok("ai {prompt:text} !", "ai what is rust !").unwrap();
        assert_eq!(values[0].1, "what is rust");
        // The end may join the last word.
        let (_, values) = ok("ai {prompt:text} !", "ai what is rust!").unwrap();
        assert_eq!(values[0].1, "what is rust");
        assert!(ok("ai {prompt:text} !", "ai !").is_none());
        assert!(ok("ai {prompt:text} !", "ai what is rust").is_none());
        // The end may follow the placeholder without a space.
        assert!(!open_sentence("claude {prompt:text};"));
        let (_, values) = ok("claude {prompt:text};", "claude 안녕 하세요;").unwrap();
        assert_eq!(values[0].1, "안녕 하세요");
    }

    #[test]
    fn longer_names_keep_space_from_expanding() {
        let w = words("today date yyyy");
        assert!(may_continue("today date {format} utc", &w));
        assert!(!may_continue("today date {format}", &w));
        assert!(!may_continue("today time {format} utc", &w));
        assert!(may_continue("ai {prompt:text} !", &words("ai what is")));
        assert!(!may_continue("ai {prompt:text} !", &words("ai what is!")));
        assert!(!may_continue("ai {prompt:text} !", &words("go what")));
    }

    #[test]
    fn near_misses_say_why() {
        let names = ["ai {prompt};".to_string(), "sig".to_string()];
        let why = near_miss(names.iter(), &words("ai 테스트 입니다;")).unwrap();
        assert!(why.contains("one word"), "{why}");
        assert!(near_miss(names.iter(), &words("go home")).is_none());
    }

    #[test]
    fn placeholder_kinds_refuse_what_doesnt_fit() {
        let refused = |name: &str, typed: &str, command: bool| {
            matches!(match_name(name, &words(typed), command), Some(Err(_)))
        };
        assert!(refused("rm {x}", "rm -rf", true));
        assert!(!refused("rm {x}", "rm -rf", false));
        assert!(refused("pw {n:number}", "pw 1a", false));
        assert!(!refused("pw {n:number}", "pw 16", false));
        assert!(refused("go {x:word}", "go a/b", false));
        assert!(!refused("go {x:word}", "go 안녕_1", false));
        assert!(refused("ai {p:text} !", "ai -rf x !", true));
        assert_eq!(unknown_kind("ai {p:any};").as_deref(), Some("{p:any}"));
        assert_eq!(unknown_kind("ai {p:text}; {n:number} {x}"), None);
        // Kinds don't show in the text.
        let values = [("n".to_string(), "16".to_string())];
        assert_eq!(fill("{n} {n:number}", &values), "16 16");
        let mut zero = |b: &mut [u8]| b.fill(0);
        let (script, args) = command_script(
            "head -c {n:number}",
            &Shell::default(),
            &values,
            &NOW,
            &mut zero,
        );
        assert_eq!(
            (script.as_str(), args.as_slice()),
            ("head -c \"${1}\"", &["16".to_string()][..])
        );
    }

    #[test]
    fn fills_placeholders_before_variables() {
        let values = [("format".to_string(), "yyyymmdd".to_string())];
        let text = fill("{date:{format}} ({format})", &values);
        assert_eq!(render(&text, &NOW), "20240305 (yyyymmdd)");
    }

    #[test]
    fn values_and_unrelated_braces_are_not_expanded() {
        assert_eq!(
            render("f() { return '{date}'; }", &NOW),
            "f() { return '2024-03-05'; }"
        );
        let values = [
            ("a".to_string(), "{b}".to_string()),
            ("b".to_string(), "x".to_string()),
        ];
        assert_eq!(fill("{a} {b} {c}", &values), "{b} x {c}");
    }

    #[test]
    fn nested_commands_have_their_own_quoting() {
        let values = [("x".to_string(), "a b".to_string())];
        let mut zero = |b: &mut [u8]| b.fill(0);
        for (template, script) in [
            (
                "echo \"$(cat '{x}')\" {x}",
                "echo \"$(cat ''\"${1}\"'')\" \"${2}\"",
            ),
            ("echo \"$(cat {x}) {x}\"", "echo \"$(cat \"${1}\") ${2}\""),
            (
                "echo $( (cat \"{x}\") ) '{x}'",
                "echo $( (cat \"${1}\") ) ''\"${2}\"''",
            ),
            ("echo \"`cat {x}` {x}\"", "echo \"`cat \"${1}\"` ${2}\""),
            ("# it's {x}\necho {x}", "# it's {x}\necho \"${1}\""),
            ("echo a#'{x}'", "echo a#''\"${1}\"''"),
        ] {
            let (got, _) = command_script(template, &Shell::default(), &values, &NOW, &mut zero);
            assert_eq!(got, script);
        }
    }

    #[test]
    fn commands_take_values_as_arguments() {
        let values = [("x".to_string(), "a; rm -rf ~".to_string())];
        let mut zero = |b: &mut [u8]| b.fill(0);
        let (script, args) =
            command_script("echo {x}", &Shell::default(), &values, &NOW, &mut zero);
        assert_eq!(script, "echo \"${1}\"");
        assert_eq!(args, ["a; rm -rf ~"]);
        let (script, _) = command_script(
            "echo \"[{x}]\" '{x}'",
            &Shell::default(),
            &values,
            &NOW,
            &mut zero,
        );
        assert_eq!(script, "echo \"[${1}]\" ''\"${2}\"''");
        let (script, args) = command_script(
            "date -d {date:yyyy-MM-dd} ${HOME} {other}",
            &Shell::default(),
            &[],
            &NOW,
            &mut zero,
        );
        assert_eq!(script, "date -d \"${1}\" ${HOME} {other}");
        assert_eq!(args, ["2024-03-05"]);
        let values = [("f".to_string(), "yyyy".to_string())];
        let (script, args) = command_script(
            "echo {date:{f}}",
            &Shell::default(),
            &values,
            &NOW,
            &mut zero,
        );
        assert_eq!(
            (script.as_str(), args[0].as_str()),
            ("echo \"${1}\"", "2024")
        );
        let run = Run {
            script: "id".into(),
            args: vec!["a".into()],
            printed: Printed::Dropped,
            root: true,
            timeout: 30,
            ..Default::default()
        };
        assert_eq!(
            run.argv(),
            ["pkexec", "/bin/sh", "-c", "id", "prism-type", "a"]
        );
    }

    #[test]
    fn every_shell_takes_values_as_arguments() {
        let value = "-h '\"$(echo no)`echo no`\\; $HOME [1]";
        let values = [("x".to_string(), value.to_string())];
        let mut zero = |b: &mut [u8]| b.fill(0);
        let template = "printf '%s\\n' {x} \"a {x}[1] b\" 'c {x} d' \"$(printf '%s' {x})\"";
        let expected = format!("{value}\na {value}[1] b\nc {value} d\n{value}\n");
        for (name, extra) in [
            ("sh", ""),
            ("bash", ""),
            ("zsh", ""),
            ("dash", ""),
            // Its own rules: an escaped quote in single quotes, and no
            // meaning for backticks.
            (
                "fish",
                r"; printf '%s\n' 'it\'s {x}' (printf '%s' {x}) a`{x}`",
            ),
        ] {
            let shell = Shell::new(name).unwrap();
            let (script, args) = command_script(
                &format!("{template}{extra}"),
                &shell,
                &values,
                &NOW,
                &mut zero,
            );
            let run = Run {
                script,
                shell,
                args,
                ..Default::default()
            };
            let argv = run.argv();
            // Not every shell is installed everywhere.
            let Ok(out) = std::process::Command::new(name).args(&argv[1..]).output() else {
                continue;
            };
            let mut expected = expected.clone();
            if !extra.is_empty() {
                expected.push_str(&format!("it's {value}\n{value}\na`{value}`\n"));
            }
            assert_eq!(String::from_utf8_lossy(&out.stdout), expected, "{name}");
        }
        assert_eq!(Shell::new("/usr/bin/nu"), None);
        assert_eq!(Shell::new("/usr/bin/fish").unwrap().name(), "fish");
    }

    #[test]
    fn formats_dates_and_times() {
        for (fmt, expected) in [
            ("yyyy-MM-dd", "2024-03-05"),
            ("yyyy mm dd", "2024 03 05"),
            ("yy.m.d", "24.3.5"),
            ("HH:mm", "14:07"),
            ("hh:mm AM/PM", "02:07 PM"),
            ("오전/오후 h시 m분", "오후 2시 7분"),
            ("yyyy-mm-dd hh:mm:ss", "2024-03-05 02:07:09"),
            ("dddd, MMM d", "Tuesday, Mar 5"),
            ("MMMM", "March"),
            ("ddd", "Tue"),
            ("M월 d일 (aaa)", "3월 5일 (화)"),
            ("aaaa", "화요일"),
            ("'at' HH'h'", "at 14h"),
        ] {
            assert_eq!(format(fmt, &NOW), expected, "{fmt}");
        }
    }

    #[test]
    fn renders_variables() {
        assert_eq!(render("Today is {date}.", &NOW), "Today is 2024-03-05.");
        assert_eq!(
            render("{time} / {date:yyyy mm dd}", &NOW),
            "14:07 / 2024 03 05"
        );
        assert_eq!(render("{name} and {", &NOW), "{name} and {");
        assert_eq!(render("no variables", &NOW), "no variables");
    }

    #[test]
    fn splits_unix_time() {
        assert_eq!(
            LocalTime::from_unix(1_709_647_629),
            LocalTime {
                year: 2024,
                month: 3,
                day: 5,
                hour: 14,
                minute: 7,
                second: 9,
                weekday: 2,
            }
        );
        assert_eq!(LocalTime::from_unix(0).weekday, 4);
    }

    /// A fixed stream of bytes, so tests repeat.
    fn stream() -> impl FnMut(&mut [u8]) {
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        move |bytes: &mut [u8]| {
            for b in bytes {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                *b = (state >> 24) as u8;
            }
        }
    }

    #[test]
    fn random_text_follows_its_options() {
        let count = |text: &str, set: &str| text.chars().filter(|c| set.contains(*c)).count();
        let mut source = stream();
        for _ in 0..200 {
            let text = render_with("{random}", &NOW, &mut source);
            assert_eq!(text.chars().count(), 32, "{text}");
            assert!(
                count(&text, DIGITS) >= 1 && count(&text, SYMBOLS) >= 1,
                "{text}"
            );
            let all = [UPPER, LOWER, DIGITS, SYMBOLS].concat();
            assert_eq!(count(&text, &all), 32, "{text}");

            let text = render_with("{random:12 lower digits=4 clear}", &NOW, &mut source);
            assert!(count(&text, LOWER) >= 1, "{text}");
            assert_eq!(text.chars().count(), 12, "{text}");
            assert!(count(&text, DIGITS) >= 4, "{text}");
            assert_eq!(count(&text, UPPER) + count(&text, SYMBOLS), 0, "{text}");
            assert_eq!(count(&text, AMBIGUOUS), 0, "{text}");

            // More required than fits: the length wins.
            let text = render_with("{random:3 digits=5 symbols=5}", &NOW, &mut source);
            assert_eq!(text.chars().count(), 3, "{text}");
        }
        // Each use is new, and every kind shows up over time.
        let a = render_with("pw: {random:20}", &NOW, &mut source);
        let b = render_with("pw: {random:20}", &NOW, &mut source);
        assert!(a.starts_with("pw: ") && a != b);
        let many: String = (0..50)
            .map(|_| render_with("{random}", &NOW, &mut source))
            .collect();
        for set in [UPPER, LOWER, DIGITS, SYMBOLS] {
            assert!(set.chars().all(|c| many.contains(c)), "{set}");
        }
        // Unknown options stay as written.
        assert_eq!(render("{random:big}", &NOW), "{random:big}");
        assert_eq!(render("{random:upper=2}", &NOW), "{random:upper=2}");
        assert_eq!(render("{random:8 digits}", &NOW).len(), 8);
    }

    #[test]
    fn random_options_round_trip() {
        assert_eq!(Random::default().variable(), "{random}");
        for text in [
            "{random:16}",
            "{random:upper lower}",
            "{random:20 digits=3 symbols=2 clear}",
            "{random:8 lower digits=0}",
            "{random:digits}",
            "{random:clear}",
        ] {
            let options = text.trim_matches(['{', '}']).trim_start_matches("random:");
            let r = Random::parse(options).unwrap();
            assert_eq!(r.variable(), text);
            assert_eq!(
                Random::parse(&r.variable()[8..r.variable().len() - 1]),
                Some(r)
            );
        }
        // A count alone keeps every kind.
        let r = Random::parse("digits=3").unwrap();
        assert!(r.upper && r.lower && r.symbols && r.min_digits == 3);
        // Every value the settings can make reads back the same.
        for bits in 0..64u32 {
            let on = |i: u32| bits & (1 << i) != 0;
            let r = Random {
                length: 10,
                upper: on(0),
                lower: on(1),
                digits: on(2),
                symbols: on(3),
                min_digits: if on(4) { 1 } else { 3 },
                min_symbols: if on(5) { 1 } else { 0 },
                clear: false,
            };
            if !(r.upper || r.lower || r.digits || r.symbols) {
                continue;
            }
            let text = r.variable();
            let back = Random::parse(&text[8..text.len() - 1]).unwrap();
            let same = (back.upper, back.lower, back.digits, back.symbols)
                == (r.upper, r.lower, r.digits, r.symbols)
                && (!r.digits || back.min_digits == r.min_digits)
                && (!r.symbols || back.min_symbols == r.min_symbols);
            assert!(same, "{text}: {r:?} {back:?}");
        }
    }
}
