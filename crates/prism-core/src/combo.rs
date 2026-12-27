//! Combos: keys pressed together that start an automation (ㄱ and ㅅ at once
//! for 감사합니다).
//!
//! A key that a combo uses is held back until the rest of the combo comes,
//! another key does, it is let go, or the delay is over. Unless the combo is
//! whole by then, the held keys are typed as they came. Keys are physical
//! (US QWERTY, without Shift), so a combo is the same in every input mode.

/// What becomes of a key press or release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// It goes on as if there were no combos.
    Pass,
    /// It waits for the rest of a combo.
    Hold,
    /// It belongs to a combo that already started: nobody gets it.
    Swallow,
    /// The keys held are combo `n`.
    Fire(usize),
}

/// The combo keys down in one field.
#[derive(Debug, Default)]
pub struct Keys {
    /// Held back, in the order pressed.
    held: Vec<char>,
    /// The combo the held keys already are, while a longer one may follow.
    ready: Option<usize>,
    /// The last key typed, while it is down: only it repeats, and repeats
    /// start no combo.
    typed: Option<char>,
    /// Down since the combo they were pressed for, until another key is
    /// pressed: a program may not report every release.
    spent: Vec<char>,
}

impl Keys {
    /// A key went down: `key` is `None` for one no combo can use (Enter, or
    /// any with Shift or Ctrl). `combos` gives each combo that may start here
    /// with its number, the first of two alike first. True beside the step
    /// means the keys held so far are typed before this one.
    pub fn press<'a>(
        &mut self,
        key: Option<char>,
        combos: impl Iterator<Item = (usize, &'a [char])> + Clone,
    ) -> (bool, Step) {
        if key.is_none_or(|key| !self.spent.contains(&key)) {
            self.spent.clear();
        }
        let Some(key) = key else {
            return (self.let_go(), Step::Pass);
        };
        if self.spent.contains(&key) || self.held.contains(&key) {
            return (false, Step::Swallow);
        }
        if self.typed == Some(key) {
            return (self.let_go(), Step::Pass);
        }
        let mut flushed = false;
        loop {
            let len = self.held.len() + 1;
            let mut fits = combos.clone().filter(|(_, keys)| {
                keys.contains(&key) && self.held.iter().all(|k| keys.contains(k))
            });
            let whole = fits.clone().find(|(_, keys)| keys.len() == len);
            if fits.any(|(_, keys)| keys.len() > len) {
                self.held.push(key);
                self.ready = whole.map(|(n, _)| n);
                return (flushed, Step::Hold);
            }
            if let Some((n, _)) = whole {
                self.held.push(key);
                self.spend();
                return (flushed, Step::Fire(n));
            }
            if !self.let_go() {
                self.typed = Some(key);
                return (flushed, Step::Pass);
            }
            // It may start a combo of its own.
            flushed = true;
        }
    }

    /// A key went up. `Pass` with true means the held keys are typed first.
    pub fn release(&mut self, key: char) -> (bool, Step) {
        if let Some(at) = self.spent.iter().position(|&k| k == key) {
            self.spent.swap_remove(at);
            return (false, Step::Swallow);
        }
        let step = if self.held.contains(&key) {
            self.end()
        } else {
            (false, Step::Pass)
        };
        self.typed.take_if(|k| *k == key);
        self.spent.retain(|&k| k != key);
        step
    }

    /// The delay is over: the combo held, or true to type the keys.
    pub fn end(&mut self) -> (bool, Step) {
        match self.ready {
            Some(n) => {
                self.spend();
                (false, Step::Fire(n))
            }
            None => (self.let_go(), Step::Pass),
        }
    }

    /// Forgets every key, for a field that lost focus: their releases go
    /// elsewhere. True when some were held back.
    pub fn clear(&mut self) -> bool {
        let held = !self.held.is_empty();
        *self = Keys::default();
        held
    }

    /// The held keys are typed after all.
    fn let_go(&mut self) -> bool {
        self.ready = None;
        let last = self.held.pop();
        self.held.clear();
        self.typed = last.or(self.typed);
        last.is_some()
    }

    fn spend(&mut self) {
        self.ready = None;
        self.spent.append(&mut self.held);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RT: &[char] = &['r', 't'];
    const RTY: &[char] = &['r', 't', 'y'];
    const JK: &[char] = &['j', 'k'];

    fn press(keys: &mut Keys, key: char, combos: &[&'static [char]]) -> (bool, Step) {
        keys.press(Some(key), combos.iter().copied().enumerate())
    }

    #[test]
    fn keys_pressed_together_start_it_in_any_order() {
        for (a, b) in [('r', 't'), ('t', 'r')] {
            let mut keys = Keys::default();
            assert_eq!(press(&mut keys, a, &[JK, RT]), (false, Step::Hold));
            assert_eq!(press(&mut keys, b, &[JK, RT]), (false, Step::Fire(1)));
            // Held on, they repeat for nobody.
            assert_eq!(press(&mut keys, b, &[JK, RT]), (false, Step::Swallow));
            assert_eq!(keys.release(a), (false, Step::Swallow));
            assert_eq!(keys.release(b), (false, Step::Swallow));
            // And again.
            assert_eq!(press(&mut keys, a, &[JK, RT]), (false, Step::Hold));
        }
    }

    #[test]
    fn another_key_types_what_was_held_first() {
        let mut keys = Keys::default();
        assert_eq!(press(&mut keys, 'a', &[RT, JK]), (false, Step::Pass));
        assert_eq!(press(&mut keys, 'r', &[RT, JK]), (false, Step::Hold));
        assert_eq!(press(&mut keys, 'a', &[RT, JK]), (true, Step::Pass));
        // r is down and typed: only t starts anew.
        assert_eq!(press(&mut keys, 't', &[RT, JK]), (false, Step::Hold));
        // One of another combo waits in turn.
        assert_eq!(press(&mut keys, 'j', &[RT, JK]), (true, Step::Hold));
        assert_eq!(keys.press(None, std::iter::empty()), (true, Step::Pass));
        assert_eq!(keys.press(None, std::iter::empty()), (false, Step::Pass));
    }

    #[test]
    fn letting_go_or_waiting_types_the_key() {
        let mut keys = Keys::default();
        press(&mut keys, 'r', &[RT]);
        assert_eq!(keys.release('r'), (true, Step::Pass));
        assert_eq!(press(&mut keys, 't', &[RT]), (false, Step::Hold));
        assert_eq!(keys.end(), (true, Step::Pass));
        // Held down it repeats as usual, and pressing r now is no combo.
        assert_eq!(press(&mut keys, 't', &[RT]), (false, Step::Pass));
        assert_eq!(press(&mut keys, 'r', &[RT]), (false, Step::Hold));
        assert_eq!(keys.release('t'), (false, Step::Pass));
        assert!(keys.clear());
        assert!(!keys.clear());
    }

    #[test]
    fn a_longer_combo_gets_its_chance() {
        let all = [RT, RTY];
        let mut keys = Keys::default();
        press(&mut keys, 'r', &all);
        assert_eq!(press(&mut keys, 't', &all), (false, Step::Hold));
        assert_eq!(press(&mut keys, 'y', &all), (false, Step::Fire(1)));
        keys.clear();
        press(&mut keys, 'r', &all);
        press(&mut keys, 't', &all);
        assert_eq!(keys.end(), (false, Step::Fire(0)));
        keys.clear();
        press(&mut keys, 'r', &all);
        press(&mut keys, 't', &all);
        assert_eq!(keys.release('r'), (false, Step::Fire(0)));
        assert_eq!(keys.release('t'), (false, Step::Swallow));
    }

    #[test]
    fn the_first_of_two_alike_wins() {
        let mut keys = Keys::default();
        press(&mut keys, 'r', &[RT, RT]);
        assert_eq!(press(&mut keys, 't', &[RT, RT]), (false, Step::Fire(0)));
    }
}
