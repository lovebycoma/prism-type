//! The programs and field kinds typed in lately, so rules can be written
//! from what fcitx5 really reports. Kept in the runtime folder: gone at
//! logout.

/// A program as fcitx5 names it and the kinds of one of its fields
/// (`FIELD_KINDS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentField {
    pub program: String,
    pub kinds: Vec<String>,
}

impl RecentField {
    /// Rule patterns that match exactly this program and field.
    pub fn patterns(&self) -> (String, String) {
        (escape(&self.program), self.kinds.join("|"))
    }
}

/// Newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recent {
    pub fields: Vec<RecentField>,
}

impl Recent {
    pub const MAX: usize = 8;

    pub fn parse(text: &str) -> Recent {
        let fields = text
            .lines()
            .filter_map(|line| {
                let (program, kinds) = line.split_once('\t')?;
                let kinds: Vec<String> = kinds.split_whitespace().map(str::to_string).collect();
                (!kinds.is_empty()).then(|| RecentField {
                    program: program.to_string(),
                    kinds,
                })
            })
            .take(Self::MAX)
            .collect();
        Recent { fields }
    }

    pub fn serialize(&self) -> String {
        self.fields
            .iter()
            .map(|f| format!("{}\t{}\n", f.program, f.kinds.join(" ")))
            .collect()
    }

    /// Puts a program's field first. False when it was first already.
    pub fn note(&mut self, program: &str, kinds: &[&str]) -> bool {
        let program = program.trim();
        if program.contains(['\t', '\n']) || kinds.is_empty() {
            return false;
        }
        let same = |f: &RecentField| f.program == program && f.kinds == kinds;
        if self.fields.first().is_some_and(same) {
            return false;
        }
        self.fields.retain(|f| !same(f));
        self.fields.insert(
            0,
            RecentField {
                program: program.to_string(),
                kinds: kinds.iter().map(|k| k.to_string()).collect(),
            },
        );
        self.fields.truncate(Self::MAX);
        true
    }
}

fn escape(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if r"\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_first_and_round_trips() {
        let mut recent = Recent::default();
        assert!(recent.note("firefox", &["text"]));
        assert!(recent.note("org.kde.konsole", &["terminal"]));
        assert!(!recent.note("org.kde.konsole", &["terminal"]));
        assert!(recent.note("firefox", &["text"]));
        assert!(recent.note("", &["email", "name"]));
        assert_eq!(recent.fields.len(), 3);
        assert_eq!(recent.fields[1].program, "firefox");
        assert_eq!(Recent::parse(&recent.serialize()), recent);
        let (program, field) = recent.fields[2].patterns();
        assert_eq!(
            (program.as_str(), field.as_str()),
            (r"org\.kde\.konsole", "terminal")
        );
        assert_eq!(recent.fields[0].patterns().1, "email|name");
        for i in 0..20 {
            recent.note(&format!("app{i}"), &["text"]);
        }
        assert_eq!(recent.fields.len(), Recent::MAX);
    }
}
