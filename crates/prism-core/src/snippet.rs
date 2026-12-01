//! Snippet text with variables: `{date}`, `{time}`, and `{date:yyyy-mm-dd}`.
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

/// Fills the variables in a snippet. Unknown `{...}` stays as written.
pub fn render(template: &str, now: &LocalTime) -> String {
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
        match name {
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
}
