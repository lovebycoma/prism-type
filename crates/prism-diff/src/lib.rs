//! Word-level diff between the original and the model's revision. Each
//! change is a hunk the user can accept or reject. Also lays text out in
//! short lines for the input method's candidate window.

use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Same(String),
    Change {
        old: String,
        new: String,
        accepted: bool,
    },
}

pub fn pieces(old: &str, new: &str) -> Vec<Piece> {
    let diff = TextDiff::configure().diff_unicode_words(old, new);
    let mut out: Vec<Piece> = Vec::new();
    for change in diff.iter_all_changes() {
        let value = change.value();
        match change.tag() {
            ChangeTag::Equal => match out.last_mut() {
                Some(Piece::Same(s)) => s.push_str(value),
                _ => out.push(Piece::Same(value.to_string())),
            },
            tag => {
                if !matches!(out.last(), Some(Piece::Change { .. })) {
                    out.push(Piece::Change {
                        old: String::new(),
                        new: String::new(),
                        accepted: true,
                    });
                }
                if let Some(Piece::Change { old, new, .. }) = out.last_mut() {
                    if tag == ChangeTag::Delete {
                        old.push_str(value);
                    } else {
                        new.push_str(value);
                    }
                }
            }
        }
    }
    merge_whitespace_only(out)
}

/// Folds a lone space between two changes into one hunk, so "a b" -> "c d"
/// is one change instead of two.
fn merge_whitespace_only(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    let mut iter = pieces.into_iter().peekable();
    while let Some(piece) = iter.next() {
        if let Piece::Same(s) = &piece {
            let between = matches!(out.last(), Some(Piece::Change { .. }))
                && matches!(iter.peek(), Some(Piece::Change { .. }));
            if between && s.trim().is_empty() && !s.contains('\n') {
                let s = s.clone();
                if let (
                    Some(Piece::Change { old, new, .. }),
                    Some(Piece::Change {
                        old: o2, new: n2, ..
                    }),
                ) = (out.last_mut(), iter.next())
                {
                    old.push_str(&s);
                    old.push_str(&o2);
                    new.push_str(&s);
                    new.push_str(&n2);
                }
                continue;
            }
        }
        out.push(piece);
    }
    out
}

pub fn changes(pieces: &[Piece]) -> usize {
    pieces
        .iter()
        .filter(|p| matches!(p, Piece::Change { .. }))
        .count()
}

/// Builds the text with accepted changes applied.
pub fn result(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Same(s) => s.as_str(),
            Piece::Change { old, new, accepted } => {
                if *accepted {
                    new
                } else {
                    old
                }
            }
        })
        .collect()
}

/// How a run of text in a display line should look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Plain,
    Removed,
    Added,
}

/// Terminal-style width: wide (CJK) characters take two columns.
fn width(c: char) -> usize {
    let wide = matches!(c as u32,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x20000..=0x3FFFD);
    if wide { 2 } else { 1 }
}

/// Wraps styled runs into lines of at most `columns`, breaking after spaces
/// when possible. Keeps at most `max_lines` lines and marks a cut with `…`.
pub fn lines(
    runs: &[(Style, String)],
    columns: usize,
    max_lines: usize,
) -> Vec<Vec<(Style, String)>> {
    let mut out: Vec<Vec<(Style, String)>> = vec![Vec::new()];
    let mut used = 0;
    let push = |out: &mut Vec<Vec<(Style, String)>>, style: Style, c: char| {
        let line = out.last_mut().expect("at least one line");
        match line.last_mut() {
            Some((s, text)) if *s == style => text.push(c),
            _ => line.push((style, c.to_string())),
        }
    };
    for (style, text) in runs {
        for word in text.split_inclusive([' ', '\n']) {
            let w: usize = word.trim_end_matches('\n').chars().map(width).sum();
            if used > 0 && used + w > columns {
                out.push(Vec::new());
                used = 0;
            }
            for c in word.chars() {
                if c == '\n' {
                    out.push(Vec::new());
                    used = 0;
                    continue;
                }
                if used + width(c) > columns {
                    out.push(Vec::new());
                    used = 0;
                }
                push(&mut out, *style, c);
                used += width(c);
            }
        }
    }
    if out.last().is_some_and(|l| l.is_empty()) && out.len() > 1 {
        out.pop();
    }
    if out.len() > max_lines {
        out.truncate(max_lines);
        if let Some(line) = out.last_mut() {
            line.push((Style::Plain, "…".into()));
        }
    }
    out
}

/// Styled runs showing every change: removed text, then added text.
pub fn runs(pieces: &[Piece]) -> Vec<(Style, String)> {
    let mut out = Vec::new();
    for p in pieces {
        match p {
            Piece::Same(s) => out.push((Style::Plain, s.clone())),
            Piece::Change { old, new, .. } => {
                if !old.is_empty() {
                    out.push((Style::Removed, old.clone()));
                }
                if !new.is_empty() {
                    out.push((Style::Added, new.clone()));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_selected_changes() {
        let mut p = pieces("I has a apple today.", "I have an apple today.");
        assert_eq!(result(&p), "I have an apple today.");
        assert!(changes(&p) >= 1);
        for piece in &mut p {
            if let Piece::Change { accepted, .. } = piece {
                *accepted = false;
            }
        }
        assert_eq!(result(&p), "I has a apple today.");
    }

    #[test]
    fn wraps_lines_by_width() {
        let text = vec![(Style::Plain, "one two three four".to_string())];
        let l = lines(&text, 9, 10);
        let joined: Vec<String> = l
            .iter()
            .map(|line| line.iter().map(|(_, t)| t.as_str()).collect())
            .collect();
        assert_eq!(joined, ["one two ", "three ", "four"]);
        let korean = vec![(Style::Plain, "가나다라마".to_string())];
        assert_eq!(lines(&korean, 4, 10).len(), 3);
        assert_eq!(lines(&text, 9, 2).len(), 2);
    }
}
