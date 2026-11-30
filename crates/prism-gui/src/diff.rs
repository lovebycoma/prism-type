//! Word-level diff between the original and the model's revision. Each
//! change is a hunk the user can accept or reject.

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
}
