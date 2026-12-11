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
