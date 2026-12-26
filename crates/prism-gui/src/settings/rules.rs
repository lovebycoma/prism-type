//! Which profile and input method each program and field starts with, and
//! the keys that change them from then on.

use iced::widget::{Column, Row};
use iced::{Alignment, Length};
use prism_config::{Config, KeyRule, PROFILE_OFF, Rule, RuleMatcher, lang_code, lang_from_code};
use prism_core::Lang;

use super::bind::text;
use super::{El, Msg, Settings, lang_label, msg, msg_if, recent_name};
use crate::i18n::{t, tf};
use crate::keys;
use crate::ui;

/// The program name a new game's rules hold until the user puts theirs.
const GAME: &str = "game-name";

impl Settings {
    pub(super) fn rules_page(&self) -> El<'_> {
        let default = self.profile_picker(&self.config.profile, None, false, |s, name| {
            if !name.eq_ignore_ascii_case(&s.config.profile) {
                s.config.set_default_profile(&name);
            }
        });
        ui::page(t("Rules"))
            .subtitle(t(
                "Which profile and input method each program and field starts with, and the keys that change them.",
            ))
            .push(
                ui::section().push(
                    ui::row(t("Default profile"))
                        .description(t(
                            "Used where no rule picks another. The other profiles follow its settings.",
                        ))
                        .control(default),
                ),
            )
            .push(self.field_rules())
            .push(self.key_rules())
            .push(self.recent_fields())
            .into()
    }

    fn field_rules<'a>(&self) -> ui::Section<'a, Msg> {
        let mut section = ui::section()
            .title(t("Programs and fields"))
            .description(t(
                "The first matching rule that sets a profile decides the profile, and likewise for the input method, which is selected when focus arrives from another program or field kind.",
            ));
        let rules = &self.config.rules;
        for (i, rule) in rules.iter().enumerate() {
            let program = self.pattern_field(
                &format!("rule-{i}-program"),
                t("Program"),
                &rule.program,
                t("any program"),
                move |s, text| {
                    if let Some(rule) = s.config.rules.get_mut(i) {
                        rule.program = text;
                    }
                },
            );
            let field = self.pattern_field(
                &format!("rule-{i}-field"),
                t("Field"),
                &rule.field,
                t("any field"),
                move |s, text| {
                    if let Some(rule) = s.config.rules.get_mut(i) {
                        rule.field = text;
                    }
                },
            );
            let profile =
                self.profile_picker(&rule.profile, Some(t("No change")), true, move |s, name| {
                    if let Some(rule) = s.config.rules.get_mut(i) {
                        rule.profile = name;
                    }
                });
            let lang = self.lang_picker(&rule.input_method, move |s, code| {
                if let Some(rule) = s.config.rules.get_mut(i) {
                    rule.input_method = code;
                }
            });
            section = section.push(
                ui::block()
                    .push(rule_header(i, rules.len(), |c| &mut c.rules))
                    .push(columns([
                        program,
                        field,
                        ui::field(t("Profile"), profile),
                        ui::field(t("Starts in"), lang),
                    ])),
            );
        }
        if rules.is_empty() {
            section = section.push(ui::empty(t("No rules yet.")));
        }
        let add = ui::button(t("Add rule")).on_press(msg(|s| s.config.rules.push(Rule::default())));
        section.push(ui::block().push(add)).push(
            ui::block()
                .spacing(14)
                .push(explained(
                    t("Program and field patterns"),
                    t("A rule applies where its program and field both match; an empty one matches all. Both are regular expressions over the whole name, ignoring case. Programs go by the name fcitx5 reports: firefox, org\\.gnome\\..*, code|codium. Some Wayland apps report none.").to_string(),
                ))
                .push(explained(
                    t("Kinds of fields"),
                    tf(
                        "Fields go by what the app says they are for: {}. number also covers phone numbers, dates, and times; text is any other field.",
                        &prism_config::FIELD_KINDS.join(", "),
                    ),
                ))
                .push(explained(
                    t("Programs in a terminal"),
                    t("A terminal reports its own name, not the program running in it. To give one program rules of its own, start it in a window with its own name: foot --app-id=nvim nvim, kitty --class yazi yazi. That name is then the program here and under Keys.").to_string(),
                )),
        )
    }

    /// Keys that change the profile of a program's fields from then on.
    fn key_rules<'a>(&self) -> ui::Section<'a, Msg> {
        let mut section = ui::section().title(t("Keys")).description(t(
            "Keys that change the profile and input method of the field you are typing in.",
        ));
        let rules = &self.config.key_rules;
        for (i, rule) in rules.iter().enumerate() {
            let program = self.pattern_field(
                &format!("key-rule-{i}-program"),
                t("Program"),
                &rule.program,
                t("any program"),
                move |s, text| {
                    if let Some(rule) = s.config.key_rules.get_mut(i) {
                        rule.program = text;
                    }
                },
            );
            let field = self.pattern_field(
                &format!("key-rule-{i}-field"),
                t("Field"),
                &rule.field,
                t("any field"),
                move |s, text| {
                    if let Some(rule) = s.config.key_rules.get_mut(i) {
                        rule.field = text;
                    }
                },
            );
            let profile = self.profile_picker(
                &rule.profile,
                Some(t("The usual one")),
                true,
                move |s, name| {
                    if let Some(rule) = s.config.key_rules.get_mut(i) {
                        rule.profile = name;
                    }
                },
            );
            let lang = self.lang_picker(&rule.input_method, move |s, code| {
                if let Some(rule) = s.config.key_rules.get_mut(i) {
                    rule.input_method = code;
                }
            });
            let mut chips: Vec<El<'a>> = Vec::new();
            for (k, key) in rule.keys.iter().enumerate() {
                let remove = msg(move |s| {
                    if let Some(rule) = s.config.key_rules.get_mut(i)
                        && k < rule.keys.len()
                    {
                        rule.keys.remove(k);
                    }
                });
                chips.push(ui::chip(keys::label(key), remove));
            }
            chips.push(self.shortcut(
                &format!("key-rule-{i}-add"),
                "",
                t("Add a key"),
                self.record_esc,
                move |s, binding| {
                    let key = keys::plain_key(&binding);
                    if let Some(rule) = s.config.key_rules.get_mut(i)
                        && !key.is_empty()
                        && !rule.keys.contains(&key)
                    {
                        rule.keys.push(key);
                    }
                },
            ));
            let mut block = ui::block().push(rule_header(i, rules.len(), |c| &mut c.key_rules));
            if rule.program == GAME {
                block = block.push(ui::callout(
                    ui::Tone::Info,
                    t("Put the game's program name in both rules."),
                ));
            }
            section = section.push(
                block
                    .push(columns([
                        program,
                        field,
                        ui::field(t("Profile"), profile),
                        ui::field(t("Input method"), lang),
                    ]))
                    .push(ui::field(t("Keys"), ui::line(chips))),
            );
        }
        if rules.is_empty() {
            section = section.push(ui::empty(t("No rules yet.")));
        }
        let add = ui::button(t("Add key rule"))
            .on_press(msg(|s| s.config.key_rules.push(KeyRule::default())));
        let vim = ui::button(t("Add vim in a terminal"))
            .on_press(msg(|s| s.config.key_rules.extend(KeyRule::vim())));
        let game = ui::tip(
            ui::button(t("Add a game's chat")).on_press(msg(|s| {
                s.config.key_rules.extend(KeyRule::game_chat(GAME, ""));
            })),
            t("Put the game's program name in both rules."),
        );
        section
            .push(ui::block().push(ui::line(vec![add.into(), vim.into(), game])))
            .push(
                ui::row(t("Record Esc too"))
                    .description(t(
                        "While this is on, Esc pressed in \"Add a key\" is added as a key instead of ending the recording. Click elsewhere to end it.",
                    ))
                    .control(self.switch(self.record_esc, |s, on| s.record_esc = on)),
            )
            .push(
                ui::block()
                    .spacing(14)
                    .push(explained(
                        t("What a key does"),
                        t("A key here changes the profile of the matching programs and fields from then on, until another key changes it, and selects an input method if you pick one. The key still does its job. A key whose profile is already in use does nothing, not even to the input method, so one key in two rules switches back and forth.").to_string(),
                    ))
                    .push(explained(
                        t("Examples"),
                        t("vim in a terminal: Esc turns Prism Type off and selects English for its commands; i, a, o turn it back on. A game: Enter turns it off and selects English; Enter again, or T, brings the usual profile back.").to_string(),
                    ))
                    .push(explained(
                        t("When it gets out of step"),
                        t("fcitx5 sees the keys, not the program's mode, so the two can get out of step: a game's chat closed with the mouse, i inside a vim command. The next key of a rule sets it right.").to_string(),
                    )),
            )
    }

    fn recent_fields<'a>(&self) -> ui::Section<'a, Msg> {
        let on = self.config.recent_fields;
        let section = ui::section().title(t("Recently used")).push(
            ui::row(t("Remember where you typed last"))
                .description(t(
                    "The last 8 programs and fields, as fcitx5 reports them, with the profile each gets now. Names only, gone when you log out; turning this off clears the list.",
                ))
                .control(self.switch(on, |s, on| s.config.recent_fields = on)),
        );
        if !on {
            return section;
        }
        let recent = self.recent();
        if recent.fields.is_empty() {
            return section.push(ui::empty(t("Nothing yet. Type somewhere and come back.")));
        }
        let matcher = RuleMatcher::new(&self.config.rules);
        let rows = recent.fields.iter().map(|f| -> El<'a> {
            let kinds: Vec<&str> = f.kinds.iter().map(String::as_str).collect();
            let profile = match self
                .config
                .profile_for(&matcher.matched(&f.program, &kinds))
            {
                Some(i) => self.config.profiles[i].name.clone(),
                None => t("Off").to_string(),
            };
            let (program, field) = f.patterns();
            let add = ui::button(t("Add rule")).on_press(msg(move |s| {
                s.config.rules.push(Rule {
                    program: program.clone(),
                    field: field.clone(),
                    profile: s.config.profile.clone(),
                    ..Rule::default()
                });
            }));
            ui::list_row(recent_name(f))
                .detail(format!("{} → {profile}", kinds.join(", ")))
                .trailing(add)
                .into()
        });
        section.push(Column::with_children(rows).width(Length::Fill))
    }

    /// A rule's pattern over program names or field kinds.
    pub(super) fn pattern_field<'a>(
        &self,
        key: &str,
        name: &'static str,
        value: &str,
        hint: &str,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> El<'a> {
        let field = ui::field(name, self.input(key, value, text().hint(hint), set));
        match prism_config::rule_pattern_error(value) {
            Some(why) => Column::new()
                .spacing(6)
                .push(field)
                .push(ui::tip(
                    ui::error(t("Not a valid pattern; matching the exact name")),
                    why,
                ))
                .into(),
            None => field,
        }
    }

    /// Picks a profile. `unset` names the empty choice, when there is one,
    /// and `off` adds the one that turns Prism Type off.
    fn profile_picker<'a>(
        &self,
        value: &str,
        unset: Option<&str>,
        off: bool,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> ui::Select<'a, String, Msg> {
        let names = self.profile_names();
        let value = value.trim();
        let known = names.iter().find(|n| n.eq_ignore_ascii_case(value));
        let (shown, current) = if value.eq_ignore_ascii_case(PROFILE_OFF) {
            (t("Off").to_string(), PROFILE_OFF.to_string())
        } else if value.is_empty() {
            (unset.unwrap_or(t("No change")).to_string(), String::new())
        } else if let Some(name) = known {
            (name.clone(), name.clone())
        } else {
            (tf("{} (missing)", value), value.to_string())
        };
        let mut choices: Vec<(String, String)> = Vec::new();
        if let Some(unset) = unset {
            choices.push((String::new(), unset.to_string()));
        }
        if off {
            choices.push((PROFILE_OFF.to_string(), t("Off").to_string()));
        }
        choices.extend(names.into_iter().map(|n| (n.clone(), n)));
        self.select(shown, Some(current), choices, set)
    }

    /// Picks the language a rule selects, among the group's; empty leaves
    /// the input method alone.
    fn lang_picker<'a>(
        &self,
        value: &str,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> ui::Select<'a, Option<Lang>, Msg> {
        let langs = self.langs();
        let current = lang_from_code(value);
        let mut choices: Vec<(Option<Lang>, String)> = vec![(None, t("No change").to_string())];
        // A language no longer in the group stays listed while picked.
        choices.extend(
            Lang::ALL
                .into_iter()
                .filter(|lang| langs.contains(lang) || current == Some(*lang))
                .map(|lang| (Some(lang), lang_label(lang).to_string())),
        );
        self.select(
            current.map_or(t("No change"), lang_label),
            Some(current),
            choices,
            move |s, lang| set(s, lang.map_or(String::new(), |l| lang_code(l).to_string())),
        )
    }
}

/// A rule's place in its list, with the buttons that move and remove it.
fn rule_header<'a, T: 'static>(
    i: usize,
    count: usize,
    list: fn(&mut Config) -> &mut Vec<T>,
) -> Row<'a, Msg> {
    let up = msg_if(i > 0, move |s| {
        let list = list(&mut s.config);
        if i < list.len() {
            list.swap(i, i - 1);
        }
    });
    let down = msg_if(i + 1 < count, move |s| {
        let list = list(&mut s.config);
        if i + 1 < list.len() {
            list.swap(i, i + 1);
        }
    });
    let remove = msg(move |s| {
        let list = list(&mut s.config);
        if i < list.len() {
            list.remove(i);
        }
    });
    Row::new()
        .spacing(2)
        .align_y(Alignment::Center)
        .push(ui::label(tf("Rule {}", &(i + 1).to_string())).width(Length::Fill))
        .push(ui::icon_button(ui::Icon::ArrowUp, t("Move up"), up))
        .push(ui::icon_button(ui::Icon::ArrowDown, t("Move down"), down))
        .push(ui::remove_button(remove))
}

/// A rule's fields next to each other: four in a line, or two on a narrow
/// window.
fn columns<'a>(fields: [El<'a>; 4]) -> El<'a> {
    let [a, b, c, d] = fields;
    let pair = |a, b| Row::with_children([a, b]).spacing(12).width(Length::Fill);
    if ui::stacked() {
        Column::new()
            .spacing(12)
            .push(pair(a, b))
            .push(pair(c, d))
            .into()
    } else {
        Row::new()
            .spacing(12)
            .push(pair(a, b))
            .push(pair(c, d))
            .into()
    }
}

/// A paragraph of help with what it is about above it.
fn explained<'a>(title: &'static str, text: String) -> Column<'a, Msg> {
    Column::new()
        .width(Length::Fill)
        .spacing(3)
        .push(ui::label(title).size(ui::SMALL))
        .push(ui::note(text))
}
