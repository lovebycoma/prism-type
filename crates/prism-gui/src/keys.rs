//! Shortcuts in fcitx5 key syntax, such as `Control+Alt+g`, from the keys
//! a shortcut field records.

/// fcitx5's name for a key as GPUI names it, or `None` for keys that can't
/// be bound.
fn key_name(key: &str) -> Option<String> {
    let name = match key {
        "space" => "space",
        "enter" => "Return",
        "tab" => "Tab",
        "escape" => "Escape",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "home" => "Home",
        "end" => "End",
        "pageup" => "Page_Up",
        "pagedown" => "Page_Down",
        "insert" => "Insert",
        "delete" => "Delete",
        "backspace" => return None,
        other => {
            let mut chars = other.chars();
            return match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_alphanumeric() => {
                    Some(c.to_ascii_lowercase().to_string())
                }
                (Some(_), None) => punctuation_binding(other),
                (Some('f'), Some(d))
                    if d.is_ascii_digit() && other[1..].chars().all(|c| c.is_ascii_digit()) =>
                {
                    Some(format!("F{}", &other[1..]))
                }
                _ => None,
            };
        }
    };
    Some(name.to_string())
}

/// fcitx5's names for punctuation, by the character a key typed.
const PUNCTUATION: [(&str, &str); 32] = [
    ("!", "exclam"),
    ("\"", "quotedbl"),
    ("#", "numbersign"),
    ("$", "dollar"),
    ("%", "percent"),
    ("&", "ampersand"),
    ("'", "apostrophe"),
    ("(", "parenleft"),
    (")", "parenright"),
    ("*", "asterisk"),
    ("+", "plus"),
    (",", "comma"),
    ("-", "minus"),
    (".", "period"),
    ("/", "slash"),
    (":", "colon"),
    (";", "semicolon"),
    ("<", "less"),
    ("=", "equal"),
    (">", "greater"),
    ("?", "question"),
    ("@", "at"),
    ("[", "bracketleft"),
    ("\\", "backslash"),
    ("]", "bracketright"),
    ("^", "asciicircum"),
    ("_", "underscore"),
    ("`", "grave"),
    ("{", "braceleft"),
    ("|", "bar"),
    ("}", "braceright"),
    ("~", "asciitilde"),
];

/// The binding for one punctuation character (`:`, `@`).
pub fn punctuation_binding(text: &str) -> Option<String> {
    PUNCTUATION
        .iter()
        .find(|&&(p, _)| p == text)
        .map(|&(_, name)| name.to_string())
}

/// A binding as people read it: `Control+bracketleft` is Ctrl+[.
pub fn label(binding: &str) -> String {
    binding
        .split('+')
        .map(|part| match part {
            "Control" => "Ctrl",
            "Escape" => "Esc",
            "Return" => "Enter",
            "KP_Enter" => "Num Enter",
            "space" => "Space",
            "Page_Up" => "PgUp",
            "Page_Down" => "PgDn",
            other => PUNCTUATION
                .iter()
                .find(|&&(_, name)| name == other)
                .map_or(other, |&(p, _)| p),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// A key press as a shortcut field sees it.
#[derive(Clone, Copy, Default)]
pub struct Press<'a> {
    /// GPUI's name of the key: `a`, `enter`, `f5`, `;`.
    pub key: &'a str,
    /// The character the key typed, if any.
    pub typed: Option<&'a str>,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Builds an fcitx5 binding from a key press. Punctuation typed without
/// Ctrl or Alt is named by its character (Shift+; is `:`), which is the
/// same on any layout; fcitx5 matches it with or without Shift.
pub fn binding(press: Press) -> Option<String> {
    if !(press.control || press.alt)
        && let Some(name) = press.typed.and_then(punctuation_binding)
    {
        return Some(name);
    }
    let name = key_name(press.key)?;
    let mut out = String::new();
    if press.control {
        out.push_str("Control+");
    }
    if press.alt {
        out.push_str("Alt+");
    }
    if press.shift {
        out.push_str("Shift+");
    }
    out.push_str(&name);
    Some(out)
}

/// A recorded key as key rules name it: Shift with a letter is the capital.
pub fn plain_key(recorded: &str) -> String {
    match recorded.strip_prefix("Shift+") {
        Some(letter) if letter.len() == 1 && letter.as_bytes()[0].is_ascii_lowercase() => {
            letter.to_ascii_uppercase()
        }
        _ => recorded.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: &str) -> Press<'_> {
        Press {
            key,
            ..Default::default()
        }
    }

    #[test]
    fn builds_fcitx_bindings() {
        let ctrl_alt = |key| Press {
            control: true,
            alt: true,
            ..press(key)
        };
        assert_eq!(binding(ctrl_alt("g")).as_deref(), Some("Control+Alt+g"));
        assert_eq!(
            binding(ctrl_alt("space")).as_deref(),
            Some("Control+Alt+space")
        );
        assert_eq!(binding(press("f5")).as_deref(), Some("F5"));
        assert_eq!(binding(press("escape")).as_deref(), Some("Escape"));
        assert_eq!(binding(ctrl_alt("backspace")), None);
        assert_eq!(
            binding(Press {
                control: true,
                ..press("[")
            })
            .as_deref(),
            Some("Control+bracketleft")
        );
        assert_eq!(
            binding(Press {
                shift: true,
                typed: Some("G"),
                ..press("g")
            })
            .as_deref(),
            Some("Shift+g")
        );
    }

    #[test]
    fn names_punctuation_by_its_character() {
        assert_eq!(punctuation_binding(":").as_deref(), Some("colon"));
        assert_eq!(punctuation_binding("@").as_deref(), Some("at"));
        assert_eq!(punctuation_binding("a"), None);
        assert_eq!(punctuation_binding("::"), None);
        assert_eq!(label("colon"), ":");
        assert_eq!(label("Control+question"), "Ctrl+?");
        let colon = Press {
            shift: true,
            typed: Some(":"),
            ..press(";")
        };
        assert_eq!(binding(colon).as_deref(), Some("colon"));
        assert_eq!(plain_key("Shift+g"), "G");
        assert_eq!(plain_key("Shift+F5"), "Shift+F5");
    }
}
