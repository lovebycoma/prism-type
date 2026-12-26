//! What was learned from typing: the words added by hand, then one card
//! per file, all alike.

use std::path::PathBuf;

use iced::Length;

use prism_config::{Forget, Profile, lang_code, lang_from_code, paths};
use prism_core::{Lang, Learned, TypedWords};

use super::bind::{msg, msg_if, text, whole};
use super::{El, Msg, Pair, Settings, lang_label, recent_name};
use crate::i18n::{t, tf};
use crate::ui;

/// Learned word pairs from `pairs.tsv`, most used first.
fn read_pairs() -> Vec<Pair> {
    let text = std::fs::read_to_string(paths::word_pairs_file()).unwrap_or_default();
    let mut pairs: Vec<Pair> = text
        .lines()
        .filter_map(|line| {
            let mut f = line.splitn(4, '\t');
            Some((
                f.next()?.to_string(),
                f.next()?.to_string(),
                f.next()?.trim().parse().ok()?,
                f.next().map(|day| format!("\t{day}")).unwrap_or_default(),
            ))
        })
        .collect();
    pairs.sort_by_key(|p| std::cmp::Reverse(p.2));
    pairs
}

fn write_pairs(pairs: &[Pair]) {
    let text: String = pairs
        .iter()
        .map(|(p, n, c, day)| format!("{p}\t{n}\t{c}{day}\n"))
        .collect();
    let _ = prism_config::write_private(&paths::word_pairs_file(), text.as_bytes());
}

fn lang_choices() -> Vec<(Lang, String)> {
    Lang::ALL
        .into_iter()
        .map(|lang| (lang, lang_label(lang).into()))
        .collect()
}

/// A list with more entries than this can be searched.
const SEARCHED_FROM: usize = 12;

/// One learned entry, and the message that forgets it.
struct Entry {
    text: String,
    detail: String,
    remove: Option<Msg>,
}

/// A number of days in the settings.
type Days = fn(&mut Forget) -> &mut u32;

/// A file of learned data.
struct Learnt<'a> {
    id: &'static str,
    title: &'static str,
    /// What it is and who learns it.
    about: String,
    /// How much of it there is, in words.
    count: String,
    path: PathBuf,
    /// The days without use after which what is being learned, and what is
    /// learned, is forgotten.
    days: Option<[Days; 2]>,
    entries: usize,
    /// The entry at a place in the list.
    entry: Box<dyn Fn(usize) -> Entry + 'a>,
    /// Whether there is anything to forget.
    any: bool,
    forget_all: Msg,
    refresh: Option<Msg>,
}

impl Settings {
    /// The names of the profiles that learn something.
    fn learning_in(&self, learns: impl Fn(&Profile) -> bool) -> String {
        let names: Vec<&str> = self
            .config
            .profiles
            .iter()
            .filter(|p| learns(p))
            .map(|p| p.name.as_str())
            .collect();
        if names.is_empty() {
            t("Learning is off in every profile.").to_string()
        } else {
            tf("Learning is on in: {}", &names.join(", "))
        }
    }

    fn add_word(&mut self) {
        let word = self.new_word.0.trim().to_string();
        if !word.is_empty() {
            let lang = lang_code(self.new_word.1).to_string();
            self.config.words.insert(word, lang);
            self.new_word.0.clear();
        }
    }

    /// Words added by hand, shared by every profile.
    fn words_section(&self) -> ui::Section<'_, Msg> {
        let (new, new_lang) = &self.new_word;
        let form = ui::line(vec![
            self.input(
                "words.new",
                new,
                text().hint(t("Word")).on_enter(Self::add_word),
                |s, word| s.new_word.0 = word,
            )
            .width(200)
            .into(),
            self.select(
                lang_label(*new_lang),
                Some(*new_lang),
                lang_choices(),
                |s, lang| s.new_word.1 = lang,
            )
            .into(),
            ui::primary_button(t("Add"))
                .on_press_maybe(msg_if(!new.trim().is_empty(), Self::add_word))
                .into(),
        ]);

        let rows: Vec<El> = self
            .config
            .words
            .iter()
            .map(|(word, lang)| {
                let lang = lang_from_code(lang).unwrap_or(Lang::Latin);
                let (picked, removed) = (word.clone(), word.clone());
                ui::list_row(word)
                    .trailing(self.select(
                        lang_label(lang),
                        Some(lang),
                        lang_choices(),
                        move |s, lang| {
                            s.config
                                .words
                                .insert(picked.clone(), lang_code(lang).to_string());
                        },
                    ))
                    .trailing(ui::remove_button(msg(move |s| {
                        s.config.words.remove(&removed);
                    })))
                    .into()
            })
            .collect();

        let never = self.area(
            "words.never",
            &self.config.never_convert.join("\n"),
            text().hint(t("One per line")).rows(2, 8),
            |s, text| s.config.never_convert = text.split('\n').map(str::to_string).collect(),
        );

        ui::section()
            .title(t("Your words"))
            .description(t(
                "Words you add win when a word reads well in two languages, unless the words before or after it clearly say otherwise.",
            ))
            .push(ui::block().push(form).push(ui::note(t(
                "Write the word the way it should end up: 뜸, github, ありがとう.",
            ))))
            .push_maybe((!rows.is_empty()).then(|| ui::block().push(ui::list(tf("{} words", &rows.len().to_string()), rows))))
            .push(
                ui::block()
                    .push(ui::label(t("Never convert these words")))
                    .push(never),
            )
    }

    /// The card of one file: how much it holds, where it is, its entries,
    /// when they are forgotten, and a way to forget one or all of them.
    fn learnt_section<'a>(&'a self, data: Learnt<'a>) -> ui::Section<'a, Msg> {
        let id = data.id;
        // A removal keeps the file as it was, so that it can be taken back.
        let kept = |remove: Msg, path: std::path::PathBuf| match remove {
            Msg::Do(act) => msg(move |s| {
                s.keep_file(&path);
                act(s);
                s.confirm_delete = None;
                s.tell(t("Forgotten"), super::Back::Removal);
            }),
            other => other,
        };
        let asked = format!("forget:{id}");
        let mut buttons = Vec::new();
        if self.confirm_delete.as_ref() == Some(&asked) {
            buttons.push(
                ui::button(t("Keep"))
                    .on_press(msg(|s| s.confirm_delete = None))
                    .into(),
            );
            buttons.push(
                ui::danger_button(t("Forget all"))
                    .on_press(kept(data.forget_all, data.path.clone()))
                    .into(),
            );
        } else {
            if let Some(refresh) = data.refresh {
                buttons.push(ui::button(t("Refresh")).on_press(refresh).into());
            }
            buttons.push(
                ui::button(t("Forget all"))
                    .on_press_maybe(
                        (data.any).then(|| msg(move |s| s.confirm_delete = Some(asked.clone()))),
                    )
                    .into(),
            );
        }
        let path = data.path.clone();

        // A long list is searched instead of scrolled through.
        let entry = std::rc::Rc::new(data.entry);
        let sought = self.sought.get(id).map_or("", String::as_str);
        let wanted = sought.trim().to_lowercase();
        let found: Option<Vec<usize>> = (!wanted.is_empty()).then(|| {
            (0..data.entries)
                .filter(|i| {
                    let Entry { text, detail, .. } = entry(*i);
                    text.to_lowercase().contains(&wanted) || detail.to_lowercase().contains(&wanted)
                })
                .collect()
        });
        let shown = found.as_ref().map_or(data.entries, Vec::len);
        let search = (data.entries > SEARCHED_FROM).then(|| {
            let field = self.input(
                &format!("sought.{id}"),
                sought,
                text().hint(t("Search")),
                move |s, text| {
                    s.sought.insert(id, text);
                },
            );
            field.width(Length::Fill)
        });
        let mut section = ui::section()
            .title(t(data.title))
            .description(data.about)
            .push(
                ui::row(data.count.clone())
                    .control(ui::line(buttons))
                    .below(ui::path(&data.path, |path| {
                        msg(move |s| s.copy(path.clone()))
                    })),
            )
            .push_maybe((data.entries > 0).then(|| {
                let list = (shown > 0).then(|| {
                    let caption = match found.as_ref() {
                        Some(found) => format!("{} / {}", found.len(), data.entries),
                        None => data.count.clone(),
                    };
                    ui::long_list(caption, shown, move |n| {
                        let i = found.as_ref().map_or(n, |found| found[n]);
                        let Entry {
                            text,
                            detail,
                            remove,
                        } = entry(i);
                        let row = ui::list_row(text).detail(detail);
                        match remove {
                            Some(remove) => {
                                row.trailing(ui::remove_button(kept(remove, path.clone())))
                            }
                            None => row,
                        }
                        .into()
                    })
                });
                let parts = search.map(El::from).into_iter().chain(list);
                parts.fold(ui::block(), |block, part| block.push(part))
            }));
        if let Some([learning, learned]) = data.days {
            let row = |key: &str, days: Days, label: &str, about: &str| {
                let value = *days(&mut self.config.forget.clone());
                ui::row(label).description(about).control(self.number(
                    &format!("{id}.{key}"),
                    value as f64,
                    whole(0, 3650).unit("days"),
                    move |s, v| *days(&mut s.config.forget) = v as u32,
                ))
            };
            section = section
                .push(row(
                    "learning-days",
                    learning,
                    t("Forget what is still being learned"),
                    t("After this many days without use. 0 keeps it."),
                ))
                .push(row(
                    "learned-days",
                    learned,
                    t("Forget what is learned"),
                    t("After this many days without being typed or used. 0 keeps it."),
                ));
        }
        section
    }

    fn typed_words(&self) -> Learnt<'_> {
        let base = &self.config.profiles[self.config.base_index()].conversion;
        let after = base.learn_typed_after.max(1);
        let status = self.learning_in(|p| p.conversion.enabled && p.conversion.learn_typed_words);
        let mut words: Vec<(String, Lang, u32)> = self
            .typed
            .sorted()
            .into_iter()
            .map(|(w, l, n)| (w.to_string(), l, n))
            .collect();
        words.sort_by_key(|(w, _, n)| !(*n >= after || self.typed.is_chosen(w)));
        fn write(s: &Settings) {
            let _ = prism_config::write_private(
                &paths::typed_words_file(),
                s.typed.serialize().as_bytes(),
            );
        }
        Learnt {
            id: "typed",
            title: "Words you type",
            about: format!(
                "{} {status}",
                t(
                    "Words in no dictionary that you typed and kept; once known, they count as dictionary words."
                )
            ),
            count: tf("{} words", &words.len().to_string()),
            path: paths::typed_words_file(),
            days: Some([
                |f| &mut f.typed_learning_days,
                |f| &mut f.typed_learned_days,
            ]),
            entries: words.len(),
            any: !words.is_empty(),
            entry: Box::new(move |i| {
                let (word, lang, count) = &words[i];
                let state = if *count >= TypedWords::ADDED {
                    t("added").to_string()
                } else if self.typed.is_chosen(word) {
                    t("chosen").to_string()
                } else if *count >= after {
                    format!("{} ×{count}", t("known"))
                } else {
                    format!("{} ×{count}", t("learning"))
                };
                let gone = word.clone();
                Entry {
                    text: word.clone(),
                    detail: format!("{} · {state}", lang_label(*lang)),
                    remove: Some(msg(move |s| {
                        s.typed.remove(&gone);
                        write(s);
                    })),
                }
            }),
            forget_all: msg(|s| {
                s.typed.clear();
                write(s);
            }),
            refresh: None,
        }
    }

    fn undone_words(&self) -> Learnt<'_> {
        let base = &self.config.profiles[self.config.base_index()].conversion;
        let after = base.learn_after_reverts;
        let status = self.learning_in(|p| p.conversion.enabled && p.conversion.learn_reverts);
        let mut undone: Vec<(String, u32)> = self
            .learned
            .iter()
            .map(|(k, n)| (k.to_string(), n))
            .collect();
        undone.sort();
        let korean = prism_config::fcitx_hangul_layout();
        fn write(s: &Settings) {
            let _ = prism_config::write_private(
                &paths::learned_file(),
                s.learned.serialize().as_bytes(),
            );
        }
        Learnt {
            id: "undone",
            title: "Conversions you undid",
            about: format!(
                "{} {status}",
                t(
                    "How often you undid the conversion of a word; undone often enough, it is left alone."
                )
            ),
            count: tf("{} words", &undone.len().to_string()),
            path: paths::learned_file(),
            days: Some([
                |f| &mut f.reverts_learning_days,
                |f| &mut f.reverts_learned_days,
            ]),
            entries: undone.len(),
            any: !undone.is_empty(),
            entry: Box::new(move |i| {
                let (keys, count) = &undone[i];
                let hangul = korean.compose(keys).text;
                let state = if *count >= after {
                    t("left alone")
                } else {
                    t("counting")
                };
                let gone = keys.clone();
                Entry {
                    text: keys.clone(),
                    detail: format!("{hangul} · {state} ×{count}"),
                    remove: Some(msg(move |s| {
                        s.learned.remove(&gone);
                        write(s);
                    })),
                }
            }),
            forget_all: msg(|s| {
                s.learned = Learned::default();
                write(s);
            }),
            refresh: None,
        }
    }

    fn word_pairs(&self) -> Learnt<'_> {
        let status = self.learning_in(|p| p.prediction.enabled && p.prediction.learn);
        let pairs = self.pairs.as_deref().unwrap_or_default();
        let count = pairs.len();
        Learnt {
            id: "pairs",
            title: "Word pairs",
            about: format!(
                "{} {status}",
                t("Which word you typed after which, for word suggestions.")
            ),
            count: tf("{} pairs", &count.to_string()),
            path: paths::word_pairs_file(),
            days: Some([
                |f| &mut f.pairs_learning_days,
                |f| &mut f.pairs_learned_days,
            ]),
            entries: count,
            any: count > 0,
            entry: Box::new(|i| {
                let (prev, next, count, _) = &pairs[i];
                let shown = if prev == "^" {
                    t("(sentence start)")
                } else {
                    prev.as_str()
                };
                let gone = (prev.clone(), next.clone());
                Entry {
                    text: format!("{shown} → {next}"),
                    detail: format!("×{count}"),
                    remove: Some(msg(move |s| {
                        if let Some(pairs) = &mut s.pairs {
                            pairs.retain(|(prev, next, ..)| (prev, next) != (&gone.0, &gone.1));
                            write_pairs(pairs);
                        }
                    })),
                }
            }),
            forget_all: msg(|s| {
                let _ = std::fs::remove_file(paths::word_pairs_file());
                s.pairs = Some(Vec::new());
            }),
            refresh: Some(msg(|s| s.pairs = Some(read_pairs()))),
        }
    }

    fn typed_instructions(&self) -> Learnt<'_> {
        let status = self.learning_in(|p| p.assistant.enabled && p.assistant.learn_instructions);
        let instructions = self.instructions();
        // An empty file, not a missing one: the addon sees it change.
        fn write(s: &mut Settings, list: &[String]) {
            let _ = prism_config::write_private(
                &paths::instructions_file(),
                prism_config::instructions::serialize(list).as_bytes(),
            );
            s.instructions = None;
        }
        Learnt {
            id: "instructions",
            title: "Instructions",
            about: format!(
                "{} {status}",
                t(
                    "What you told automations such as Instruction to do, for ↑. Gone when you log out."
                )
            ),
            count: tf("{} instructions", &instructions.len().to_string()),
            path: paths::instructions_file(),
            days: None,
            entries: instructions.len(),
            any: !instructions.is_empty(),
            entry: Box::new(|i| {
                let gone = instructions[i].clone();
                Entry {
                    text: gone.clone(),
                    detail: String::new(),
                    remove: Some(msg(move |s| {
                        let mut list = s.instructions().to_vec();
                        list.retain(|instruction| *instruction != gone);
                        write(s, &list);
                    })),
                }
            }),
            forget_all: msg(|s| write(s, &[])),
            refresh: None,
        }
    }

    fn recent_programs(&self) -> Learnt<'_> {
        let fields = self.recent().fields;
        Learnt {
            id: "recent",
            title: "Programs you used",
            about: if self.config.recent_fields {
                t("Where you typed last, to pick a program from when you write an automation. Names only, never text, and gone when you log out.")
            } else {
                t("Not recorded.")
            }
            .to_string(),
            count: tf("{} programs and fields", &fields.len().to_string()),
            path: paths::recent_fields_file(),
            days: None,
            entries: fields.len(),
            any: !fields.is_empty(),
            entry: Box::new(move |i| {
                let field = &fields[i];
                Entry {
                    text: recent_name(field),
                    detail: field.kinds.join(", "),
                    remove: None,
                }
            }),
            forget_all: msg(|s| {
                // An empty file, not a missing one: the addon sees it change.
                let _ = prism_config::write_private(&paths::recent_fields_file(), b"");
                s.recent = None;
            }),
            refresh: None,
        }
    }

    /// The debug log holds typed text too, while it is on.
    fn logged(&self) -> Learnt<'_> {
        let (path, size) = super::about::debug_log();
        let state = if self.config.debug_log {
            t("Recording is on; turn it off in About when done.")
        } else {
            t("Recording is off; it is turned on in About.")
        };
        Learnt {
            id: "log",
            title: "Debug log",
            about: format!(
                "{} {state}",
                t(
                    "Keys and actions recorded to find a bug. It contains what you typed and is removed when you log out."
                )
            ),
            count: tf("{} KB", &size.div_ceil(1024).to_string()),
            path,
            days: None,
            entries: 0,
            any: size > 0,
            entry: Box::new(|_| unreachable!("the log has no entries")),
            forget_all: msg(Settings::clear_debug_log),
            refresh: None,
        }
    }

    pub(super) fn data_refresh(&mut self) {
        self.pairs.get_or_insert_with(read_pairs);
    }

    pub(super) fn data_page(&self) -> El<'_> {
        let mut page = ui::page(t("Learned data"))
            .subtitle(t(
                "What Prism Type learned from your typing. It stays in files on this computer and is never sent anywhere.",
            ))
            .push(self.words_section());
        for kind in [
            self.typed_words(),
            self.undone_words(),
            self.word_pairs(),
            self.typed_instructions(),
            self.recent_programs(),
            self.logged(),
        ] {
            let recent = kind.id == "recent";
            let mut section = self.learnt_section(kind);
            if recent {
                let on = self.switch(self.config.recent_fields, |s, on| {
                    s.config.recent_fields = on
                });
                section = section.push(
                    ui::row(t("Remember where you typed last"))
                        .description(t(
                            "The last 8 programs and fields, as fcitx5 reports them. Turning this off clears the list.",
                        ))
                        .control(on),
                );
            }
            page = page.push(section);
        }
        page.into()
    }
}
