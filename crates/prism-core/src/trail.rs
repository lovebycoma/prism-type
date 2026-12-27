//! What keys pressed one by one left on screen on a chord keyboard.
//!
//! fcitx5-semoe reads the keys of a syllable pressed together, so keys that
//! went down one after another are letters more often than Korean. English
//! words show that on their own (they are broken Hangul), but the marks,
//! numbers, and capitals around them don't: `1.` is `1/`, `NOTE:` is
//! `―〉◎♡:`, and a capital may open the engine's symbol extension. The trail
//! keeps those keys with the text they became until a word tells which mode
//! they were meant in: a chord means Korean, and forgets them.

/// The most keys to take back at once.
const MAX_KEYS: usize = 60;

/// Keys typed between two spaces, and the text they are on screen.
#[derive(Debug, Clone, Default)]
pub(crate) struct Token {
    /// Physical keys, and whether each joined the chord before it.
    pub keys: Vec<(char, bool)>,
    /// What the engine committed for them so far.
    pub shown: String,
    /// The token was turned into letters, and is what it shows.
    pub read: bool,
}

impl Token {
    /// True when no two keys were pressed together.
    pub fn lone(&self) -> bool {
        self.keys.iter().all(|&(_, joined)| !joined)
    }

    pub fn text(&self) -> String {
        self.keys.iter().map(|&(k, _)| k).collect()
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Trail {
    /// The tokens before the current one, each ended by a space.
    pub before: Vec<Token>,
    pub token: Token,
    /// How many keys of `token`, from its first, a pause already turned into
    /// letters (the KT of KTX).
    pub name: usize,
    /// A space ended the token, once the engine has committed the rest.
    spaced: bool,
    /// Korean came before on the line, so marks typed after it, and before
    /// a word, are what they show.
    pub korean: bool,
    /// Text on screen that the keys don't tell: the token is left alone.
    pub lost: bool,
    /// Typing has begun, so `korean` is known.
    begun: bool,
}

impl Trail {
    /// The state after text this trail didn't see: `korean` text, up to a
    /// space or, with `lost`, the start of the current token.
    pub fn after(korean: bool, lost: bool) -> Trail {
        Trail {
            korean,
            lost,
            begun: true,
            ..Trail::default()
        }
    }

    /// The state after `keys` were replayed into the engine (`semoe::JOIN`
    /// before one that joins a chord), whose commits are still to come.
    pub fn replayed(keys: &str) -> Trail {
        let mut trail = Trail::after(true, keys.contains(char::is_whitespace));
        let mut joined = false;
        for key in keys.chars() {
            if key == crate::semoe::JOIN {
                joined = true;
            } else {
                trail.token.keys.push((key, std::mem::take(&mut joined)));
            }
        }
        trail
    }

    /// The state after a space that ended a word some other way.
    pub fn ended(korean: bool) -> Trail {
        Trail {
            spaced: true,
            ..Trail::after(korean, true)
        }
    }

    /// A key press, before the engine sees it. `korean` tells whether the
    /// text before the cursor is, when the trail starts here; `english`
    /// whether a finished token may have been letters.
    pub fn press(
        &mut self,
        key: char,
        joined: bool,
        korean: impl FnOnce() -> bool,
        english: impl FnOnce(&Token) -> bool,
    ) {
        if !std::mem::replace(&mut self.begun, true) {
            self.korean = korean();
        }
        if std::mem::take(&mut self.spaced) {
            let token = std::mem::take(&mut self.token);
            self.name = 0;
            let lost = std::mem::take(&mut self.lost);
            let keys: usize = self.before.iter().map(|t| t.keys.len() + 1).sum();
            if !token.lone() {
                self.korean = true;
            }
            if lost
                || self.korean
                || !token.lone()
                || keys + token.keys.len() > MAX_KEYS
                || !english(&token)
            {
                self.before.clear();
            } else {
                self.before.push(token);
            }
        }
        if key.is_whitespace() {
            self.spaced = true;
        } else {
            self.token.keys.push((key, joined));
        }
    }

    /// True when the last keys went down one by one.
    pub fn lone(&self) -> bool {
        let joined = |&(_, joined): &(char, bool)| joined;
        self.begun
            && !self.lost
            && self.token.keys.len() > 1
            && !self.token.keys.iter().rev().take(2).any(joined)
    }

    /// Text the engine committed.
    pub fn commit(&mut self, text: &str) {
        // Some frontends deliver a space nobody used as a late commit.
        if self.begun && !text.trim().is_empty() {
            self.token.shown.push_str(text);
        }
    }

    /// BackSpace: the last key goes, with the character it left on screen.
    pub fn erase(&mut self, preedit_empty: bool) {
        if self.spaced || self.token.keys.is_empty() || !self.token.lone() {
            *self = Trail::after(self.korean, true);
            return;
        }
        self.token.keys.pop();
        self.name = self.name.min(self.token.keys.len());
        if preedit_empty {
            self.token.shown.pop();
        }
    }
}
