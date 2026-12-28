//! Reads a Latin layout from XKB symbols, so any keyboard fcitx5 offers
//! (a user's own map in `~/.config/xkb` too) maps physical keys to letters.
//! Only text is parsed here; the caller reads the files.

/// XKB key names with the characters US QWERTY types on them, unshifted and
/// shifted: the physical keys' names in the rest of the crate.
const KEYS: &[(&str, char, char)] = &[
    ("TLDE", '`', '~'),
    ("AE01", '1', '!'),
    ("AE02", '2', '@'),
    ("AE03", '3', '#'),
    ("AE04", '4', '$'),
    ("AE05", '5', '%'),
    ("AE06", '6', '^'),
    ("AE07", '7', '&'),
    ("AE08", '8', '*'),
    ("AE09", '9', '('),
    ("AE10", '0', ')'),
    ("AE11", '-', '_'),
    ("AE12", '=', '+'),
    ("AD01", 'q', 'Q'),
    ("AD02", 'w', 'W'),
    ("AD03", 'e', 'E'),
    ("AD04", 'r', 'R'),
    ("AD05", 't', 'T'),
    ("AD06", 'y', 'Y'),
    ("AD07", 'u', 'U'),
    ("AD08", 'i', 'I'),
    ("AD09", 'o', 'O'),
    ("AD10", 'p', 'P'),
    ("AD11", '[', '{'),
    ("AD12", ']', '}'),
    ("AC01", 'a', 'A'),
    ("AC02", 's', 'S'),
    ("AC03", 'd', 'D'),
    ("AC04", 'f', 'F'),
    ("AC05", 'g', 'G'),
    ("AC06", 'h', 'H'),
    ("AC07", 'j', 'J'),
    ("AC08", 'k', 'K'),
    ("AC09", 'l', 'L'),
    ("AC10", ';', ':'),
    ("AC11", '\'', '"'),
    ("BKSL", '\\', '|'),
    ("AB01", 'z', 'Z'),
    ("AB02", 'x', 'X'),
    ("AB03", 'c', 'C'),
    ("AB04", 'v', 'V'),
    ("AB05", 'b', 'B'),
    ("AB06", 'n', 'N'),
    ("AB07", 'm', 'M'),
    ("AB08", ',', '<'),
    ("AB09", '.', '>'),
    ("AB10", '/', '?'),
];

const KEYSYMS: &[(&str, char)] = &[
    ("space", ' '),
    ("grave", '`'),
    ("asciitilde", '~'),
    ("exclam", '!'),
    ("at", '@'),
    ("numbersign", '#'),
    ("dollar", '$'),
    ("percent", '%'),
    ("asciicircum", '^'),
    ("ampersand", '&'),
    ("asterisk", '*'),
    ("parenleft", '('),
    ("parenright", ')'),
    ("minus", '-'),
    ("underscore", '_'),
    ("equal", '='),
    ("plus", '+'),
    ("bracketleft", '['),
    ("braceleft", '{'),
    ("bracketright", ']'),
    ("braceright", '}'),
    ("backslash", '\\'),
    ("bar", '|'),
    ("semicolon", ';'),
    ("colon", ':'),
    ("apostrophe", '\''),
    ("quoteright", '\''),
    ("quotedbl", '"'),
    ("comma", ','),
    ("less", '<'),
    ("period", '.'),
    ("greater", '>'),
    ("slash", '/'),
    ("question", '?'),
];

/// What a key types that no table entry can stand for (a dead key, a
/// letter outside ASCII): it reads as no letter in any language.
const OTHER: char = '\u{FFFD}';

fn keysym(name: &str) -> Option<char> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(c);
    }
    if let Some(hex) = name.strip_prefix("U").filter(|h| h.len() >= 4) {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    }
    if matches!(name, "" | "NoSymbol" | "any") {
        return None;
    }
    Some(
        KEYSYMS
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(OTHER, |(_, c)| *c),
    )
}

/// The body of a section: the named one, else the `default` one, else the
/// first.
fn section<'a>(text: &'a str, name: Option<&str>) -> Option<&'a str> {
    let mut first = None;
    let mut default = None;
    let mut rest = text;
    while let Some(at) = rest.find("xkb_symbols") {
        let head = &rest[..at];
        let is_default = head
            .rsplit(['\n', ';', '}'])
            .next()
            .is_some_and(|h| h.split_whitespace().any(|w| w == "default"));
        let after = &rest[at + "xkb_symbols".len()..];
        let open = after.find('{')?;
        let title = after[..open].trim().trim_matches('"');
        let mut depth = 0;
        let mut end = None;
        for (i, c) in after[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(open + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end?;
        let body = &after[open + 1..end];
        if name == Some(title) {
            return Some(body);
        }
        first.get_or_insert(body);
        if is_default {
            default.get_or_insert(body);
        }
        rest = &after[end..];
    }
    if name.is_some() {
        return None;
    }
    default.or(first)
}

/// Strips `//` and `#` comments.
fn without_comments(text: &str) -> String {
    text.lines()
        .map(|l| {
            let l = l.split("//").next().unwrap_or("");
            l.split('#').next().unwrap_or("")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn apply(
    spec: &str,
    file: &dyn Fn(&str) -> Option<String>,
    keys: &mut Vec<(String, [Option<char>; 2])>,
    depth: usize,
) -> Option<()> {
    if depth > 16 {
        return None;
    }
    for part in spec.split(['+', '|']).filter(|p| !p.is_empty()) {
        // A group index such as `:2` places the symbols in another group.
        if part.contains(':') {
            continue;
        }
        let (name, variant) = match part.split_once('(') {
            Some((n, v)) => (n, Some(v.trim_end_matches(')'))),
            None => (part, None),
        };
        let text = without_comments(&file(name)?);
        let body = section(&text, variant)?;
        read_body(body, file, keys, depth)?;
    }
    Some(())
}

/// Finds the first standalone `word` in `text` followed by `next`, with any
/// whitespace in between. Returns where the match starts and ends.
fn find_word(text: &str, word: &str, next: char) -> Option<(usize, usize)> {
    text.match_indices(word).find_map(|(i, _)| {
        let after = &text[i + word.len()..];
        let at = after.find(|c: char| !c.is_whitespace())?;
        let alone = !text[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        (alone && after[at..].starts_with(next)).then_some((i, i + word.len() + at))
    })
}

fn read_body(
    body: &str,
    file: &dyn Fn(&str) -> Option<String>,
    keys: &mut Vec<(String, [Option<char>; 2])>,
    depth: usize,
) -> Option<()> {
    let mut rest = body;
    loop {
        let include = find_word(rest, "include", '"');
        let key = find_word(rest, "key", '<');
        match (include, key) {
            (Some((i, quote)), k) if k.is_none_or(|(k, _)| i < k) => {
                let after = &rest[quote + 1..];
                let end = after.find('"')?;
                apply(&after[..end], file, keys, depth + 1)?;
                rest = &after[end + 1..];
            }
            (_, Some((k, lt))) => {
                let replaces = rest[..k].trim_end().ends_with("replace");
                let after = &rest[lt + 1..];
                let gt = after.find('>')?;
                // Japanese layouts name the backslash key by its position in
                // the row.
                let name = match after[..gt].trim() {
                    "AC12" => "BKSL".to_string(),
                    name => name.to_string(),
                };
                let close = gt + after[gt..].find('}')?;
                let inner = &after[gt..close];
                rest = &after[close..];
                // The symbols' list, not a group index such as `type[Group1]`.
                let Some(open) = inner.char_indices().find_map(|(i, c)| {
                    let before = inner[..i].trim_end();
                    (c == '[' && before.ends_with(['{', '=', ','])).then_some(i)
                }) else {
                    continue;
                };
                let Some(end) = inner[open..].find(']') else {
                    continue;
                };
                let syms: Vec<Option<char>> = inner[open + 1..open + end]
                    .split(',')
                    .map(|s| keysym(s.trim()))
                    .collect();
                let lo = syms.first().copied().flatten();
                let hi = syms.get(1).copied().flatten();
                let at = keys.iter().position(|(n, _)| *n == name);
                // An omitted level keeps its value from the included layout.
                let old = at
                    .filter(|_| !replaces)
                    .map_or([None, None], |at| keys[at].1);
                let upper = || lo.map(|c| c.to_uppercase().next().unwrap_or(c));
                let hi = hi
                    .or_else(|| old[1].filter(|_| syms.len() > 1 || lo.is_none()))
                    .or_else(upper);
                let levels = [lo.or(old[0]), hi];
                match at {
                    Some(at) => keys[at].1 = levels,
                    None => keys.push((name, levels)),
                }
            }
            _ => return Some(()),
        }
    }
}

/// The table of a layout such as `us(dvorak)` or `gallium`, `file` giving
/// the text of a symbols file by name. `None` when a file or section is
/// missing or the layout types no Latin letter at all.
pub fn read(layout: &str, file: &dyn Fn(&str) -> Option<String>) -> Option<[char; 95]> {
    let mut keys = Vec::new();
    apply(layout, file, &mut keys, 0)?;
    let mut table: [char; 95] = std::array::from_fn(|i| char::from(b' ' + i as u8));
    for (name, lo, hi) in KEYS {
        let levels = keys.iter().find(|(n, _)| n == name).map(|(_, l)| *l);
        let [l, h] = levels.unwrap_or([None, None]);
        table[(*lo as u8 - b' ') as usize] = l.unwrap_or(OTHER);
        table[(*hi as u8 - b' ') as usize] = h.unwrap_or(OTHER);
    }
    table
        .iter()
        .any(|c| c.is_ascii_lowercase())
        .then_some(table)
}

/// The XKB layout of an fcitx5 keyboard input method: `keyboard-us-dvorak`
/// is `us(dvorak)`, `keyboard-gallium` is `gallium`.
pub fn input_method_layout(name: &str) -> Option<String> {
    let rest = name.strip_prefix("keyboard-")?;
    Some(match rest.split_once('-') {
        Some((layout, variant)) => format!("{layout}({variant})"),
        None => rest.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LatinLayout;

    const GALLIUM: &str = r#"
default partial alphanumeric_keys
xkb_symbols "basic" {
    name[Group1] = "English (Gallium)";
    key <AD01> { [ b, B ] };
    key <AD02> { [ l, L ] };
    key <AC01> { [ n, N ] };
    key <AC11> { [ slash, question ] };
    key <AB08> { [ apostrophe, quotedbl ] };
};
"#;

    const US: &str = r#"
default partial alphanumeric_keys modifier_keys
xkb_symbols "basic" {
    name[Group1]= "English (US)";
    key <AD01> {	[	  q,	Q		]	};
    key <AD02> {	[	  w,	W		]	};
    key <AC01> {	[	  a,	A		]	};
    // key <AC02> { [ x ] };
    key <AC02> {	[	  s,	S		]	};
};

partial alphanumeric_keys
xkb_symbols "swap" {
    include "us(basic)"
    name[Group1]= "Swap";
    key <AD01> { [ w, W ] };
    key <AD02> { type[Group1] = "TWO_LEVEL", symbols[Group1] = [ q, Q ] };
};
"#;

    fn files(name: &str) -> Option<String> {
        match name {
            "gallium" => Some(GALLIUM.into()),
            "us" => Some(US.into()),
            _ => None,
        }
    }

    #[test]
    fn reads_common_syntax_variants() {
        let odd = r#"
xkb_symbols "odd" {
	include  "us(basic)"
	name[Group1] = "includes key";
	key	<AD01>	{ [ NoSymbol, at ] };
	key  <AD02> { [ any, any, lstroke, Lstroke ] };
	replace key <AC01> { [ x, NoSymbol ] };
	key <AC12> { [ backslash, bar ] };
};
"#;
        let table = read("odd", &|name| match name {
            "odd" => Some(odd.into()),
            _ => files(name),
        })
        .unwrap();
        let of = |c: char| table[(c as u8 - b' ') as usize];
        assert_eq!((of('q'), of('Q')), ('q', '@'));
        assert_eq!((of('w'), of('W')), ('w', 'W'));
        assert_eq!((of('a'), of('A')), ('x', 'X'));
        assert_eq!((of('\\'), of('|')), ('\\', '|'));
        // A truncated file yields no layout and doesn't panic.
        for cut in ["key <AD01 } }", "key <AD01> }", "key <AD01> { [ a }"] {
            let text = format!("xkb_symbols \"a\" {{ {cut} }}");
            read("cut", &|_| Some(text.clone()));
        }
    }

    #[test]
    fn reads_a_standalone_layout() {
        let t = read("gallium", &files).unwrap();
        let l = LatinLayout::from_table(t);
        assert_eq!(l.text("qwaA;'\"?,"), "blnN\u{FFFD}/?\u{FFFD}'");
    }

    #[test]
    fn follows_includes_and_variants() {
        let l = LatinLayout::from_table(read("us(swap)", &files).unwrap());
        assert_eq!(l.text("qwaS"), "wqaS");
        assert!(read("us(none)", &files).is_none());
        assert!(read("missing", &files).is_none());
    }

    #[test]
    fn names_of_input_methods() {
        assert_eq!(
            input_method_layout("keyboard-gallium").as_deref(),
            Some("gallium")
        );
        assert_eq!(
            input_method_layout("keyboard-us-dvorak-alt-intl").as_deref(),
            Some("us(dvorak-alt-intl)")
        );
        assert_eq!(input_method_layout("hangul"), None);
    }

    #[test]
    fn system_layouts_match_the_built_in_tables() {
        let dir = std::path::Path::new("/usr/share/X11/xkb/symbols");
        if !dir.is_dir() {
            return;
        }
        let file = |n: &str| std::fs::read_to_string(dir.join(n)).ok();
        for (layout, want) in [
            ("us", LatinLayout::Qwerty),
            ("us(dvorak)", LatinLayout::Dvorak),
            ("us(colemak)", LatinLayout::Colemak),
            ("us(colemak_dh)", LatinLayout::ColemakDh),
            ("us(workman)", LatinLayout::Workman),
        ] {
            let t = read(layout, &file).unwrap_or_else(|| panic!("{layout}"));
            assert_eq!(LatinLayout::from_table(t), want, "{layout}");
        }
        // German swaps y and z.
        let de = LatinLayout::from_table(read("de", &file).unwrap());
        assert_eq!(de.text("zy"), "yz");
    }
}
