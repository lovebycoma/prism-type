//! Shortcut fields: click, then press the keys to bind them. Bindings use
//! fcitx5 key syntax, such as `Control+Alt+g`.

use eframe::egui::{self, Event, Key, Modifiers, RichText};

use crate::i18n::t;

/// fcitx5's name for a key, or `None` for keys that can't be bound.
fn key_name(key: Key) -> Option<String> {
    let name = match key {
        Key::Space => "space",
        Key::Enter => "Return",
        Key::Tab => "Tab",
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "Page_Up",
        Key::PageDown => "Page_Down",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Minus => "minus",
        Key::Equals => "equal",
        Key::Comma => "comma",
        Key::Period => "period",
        Key::Slash => "slash",
        Key::Backslash => "backslash",
        Key::Semicolon => "semicolon",
        Key::Quote => "apostrophe",
        Key::OpenBracket => "bracketleft",
        Key::CloseBracket => "bracketright",
        Key::Backtick => "grave",
        Key::Escape | Key::Backspace => return None,
        other => {
            let name = other.name();
            return if name.len() == 1 {
                Some(name.to_ascii_lowercase())
            } else if name.starts_with('F') && name[1..].chars().all(|c| c.is_ascii_digit()) {
                Some(name.to_string())
            } else {
                None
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

/// The binding for text a key typed when it is one punctuation character
/// (`:`, `@`): egui has no key for most characters typed with Shift, and
/// the character is the same on any layout. fcitx5 matches it with or
/// without Shift.
pub fn punctuation_binding(text: &str) -> Option<String> {
    PUNCTUATION
        .iter()
        .find(|&&(p, _)| p == text)
        .map(|&(_, name)| name.to_string())
}

/// Builds an fcitx5 binding from a key press.
pub fn binding(key: Key, modifiers: Modifiers) -> Option<String> {
    let name = key_name(key)?;
    let mut out = String::new();
    if modifiers.ctrl || modifiers.command {
        out.push_str("Control+");
    }
    if modifiers.alt {
        out.push_str("Alt+");
    }
    if modifiers.shift {
        out.push_str("Shift+");
    }
    out.push_str(&name);
    Some(out)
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

/// A shortcut field. Returns true when the binding changed.
pub fn field(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
) -> bool {
    field_named(ui, id, value, t("Not set"), false)
}

/// A shortcut field that shows `empty` while it holds no binding.
/// Esc ends recording, or is recorded like any key with `escape`.
pub fn field_named(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    empty: &str,
    escape: bool,
) -> bool {
    let id = ui.make_persistent_id(id);
    let capturing = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    let mut changed = false;
    ui.horizontal(|ui| {
        if !value.is_empty()
            && crate::theme::icon_button(ui, "✕")
                .on_hover_text(t("Remove"))
                .clicked()
        {
            value.clear();
            changed = true;
        }
        let text = if capturing {
            RichText::new(t("Press keys…")).italics()
        } else if value.is_empty() {
            RichText::new(empty).weak()
        } else {
            RichText::new(value.as_str()).monospace()
        };
        let button = egui::Button::new(text)
            .min_size(egui::vec2(170.0, 0.0))
            .selected(capturing);
        let response = ui.add(button);
        if response.clicked() {
            ui.data_mut(|d| d.insert_temp(id, !capturing));
        }
        if capturing {
            let (pressed, typed) = ui.input(|i| {
                let pressed = i.events.iter().find_map(|e| match e {
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                });
                let typed = i.events.iter().find_map(|e| match e {
                    Event::Text(text) => punctuation_binding(text),
                    _ => None,
                });
                (pressed, typed)
            });
            // Punctuation typed without Ctrl or Alt is named by its
            // character (Shift+; is `:`).
            if let Some(b) = typed
                && pressed.is_none_or(|(_, m)| !(m.ctrl || m.command || m.alt))
            {
                *value = b;
                changed = true;
                ui.data_mut(|d| d.insert_temp(id, false));
                return;
            }
            match pressed {
                Some((Key::Escape, _)) if !escape => {
                    ui.data_mut(|d| d.insert_temp(id, false));
                }
                Some((Key::Backspace, m)) if m.is_none() => {
                    value.clear();
                    changed = true;
                    ui.data_mut(|d| d.insert_temp(id, false));
                }
                Some((key, modifiers)) => {
                    if let Some(b) = binding(key, modifiers) {
                        *value = b;
                        changed = true;
                        ui.data_mut(|d| d.insert_temp(id, false));
                    }
                }
                None => {}
            }
            if response.clicked_elsewhere() {
                ui.data_mut(|d| d.insert_temp(id, false));
            }
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_fcitx_bindings() {
        let ctrl_alt = Modifiers {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        assert_eq!(binding(Key::G, ctrl_alt).as_deref(), Some("Control+Alt+g"));
        assert_eq!(
            binding(Key::Space, ctrl_alt).as_deref(),
            Some("Control+Alt+space")
        );
        assert_eq!(binding(Key::F5, Modifiers::NONE).as_deref(), Some("F5"));
        assert_eq!(binding(Key::Escape, ctrl_alt), None);
    }

    #[test]
    fn names_punctuation_by_its_character() {
        assert_eq!(punctuation_binding(":").as_deref(), Some("colon"));
        assert_eq!(punctuation_binding("@").as_deref(), Some("at"));
        assert_eq!(punctuation_binding("a"), None);
        assert_eq!(punctuation_binding("::"), None);
        assert_eq!(label("colon"), ":");
        assert_eq!(label("Control+question"), "Ctrl+?");
    }
}
