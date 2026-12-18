//! Instructions typed for presets (`{{instruction}}`), the last first, so ↑
//! brings them back. Kept in the runtime folder: gone at logout.

/// How many instructions are kept.
pub const MAX: usize = 20;

/// One instruction a line, with backslashes and line breaks escaped.
pub fn parse(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(unescape)
        .take(MAX)
        .collect()
}

pub fn serialize(list: &[String]) -> String {
    list.iter()
        .map(|i| format!("{}\n", i.replace('\\', "\\\\").replace('\n', "\\n")))
        .collect()
}

/// Puts an instruction first. False when it was first already.
pub fn note(list: &mut Vec<String>, instruction: &str) -> bool {
    let instruction = instruction.trim();
    if instruction.is_empty() || list.first().is_some_and(|i| i == instruction) {
        return false;
    }
    list.retain(|i| i != instruction);
    list.insert(0, instruction.to_string());
    list.truncate(MAX);
    true
}

fn unescape(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_first() {
        let mut list = Vec::new();
        assert!(note(&mut list, "fix the spelling"));
        assert!(note(&mut list, " a \\ b\nc "));
        assert!(!note(&mut list, "a \\ b\nc"));
        assert!(note(&mut list, "fix the spelling"));
        assert_eq!(list, ["fix the spelling", "a \\ b\nc"]);
        assert_eq!(parse(&serialize(&list)), list);
        for i in 0..30 {
            note(&mut list, &i.to_string());
        }
        assert_eq!(list.len(), MAX);
        assert_eq!(list[0], "29");
    }
}
