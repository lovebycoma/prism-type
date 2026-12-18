//! The Actions page: presets (a shortcut or the palette) and snippets (a
//! typed name) in one list. Each is told by how it starts, what it takes,
//! what it runs, and what happens with the result, so a webhook, a
//! translator, or a model all read the same way.

use super::*;
use prism_config::SnippetCommand;
use prism_config::exec;

/// The entry open in the editor.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Selected {
    Preset(usize),
    Snippet(String),
}

/// Which entries the list shows.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Filter {
    #[default]
    All,
    Shortcut,
    Typed,
    Ai,
    Command,
    Text,
}

const FILTERS: [(Filter, &str); 6] = [
    (Filter::All, "All"),
    (Filter::Shortcut, "Shortcut"),
    (Filter::Typed, "Typed"),
    (Filter::Ai, "AI"),
    (Filter::Command, "Command"),
    (Filter::Text, "Text"),
];

/// What an entry runs.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Runs {
    Ai,
    Command,
    Text,
    Preset,
}

impl Runs {
    fn label(self) -> &'static str {
        match self {
            Runs::Ai => "AI model",
            Runs::Command => "Command",
            Runs::Text => "Text",
            Runs::Preset => "Preset",
        }
    }
}

/// How an entry starts.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Starts {
    Shortcut,
    Typed,
}

/// The form that adds an entry.
pub(super) struct NewAction {
    pub name: String,
    pub starts: Starts,
    pub runs: Runs,
}

impl Default for NewAction {
    fn default() -> Self {
        NewAction {
            name: String::new(),
            starts: Starts::Shortcut,
            runs: Runs::Ai,
        }
    }
}

struct Entry {
    selected: Selected,
    name: String,
    detail: String,
    starts: Starts,
    runs: Runs,
}

/// Ready-made actions for things people do with a selection or a typed
/// name. They are plain presets and snippets, so nothing here is special.
struct Recipe {
    title: &'static str,
    about: &'static str,
    /// Secrets it reads from `secrets.env`.
    secrets: &'static [&'static str],
    presets: fn() -> Vec<Preset>,
    snippets: fn() -> Vec<(&'static str, SnippetCommand)>,
}

fn command_preset(name: &str, command: &str, output: Output) -> Preset {
    Preset {
        name: name.into(),
        command: command.into(),
        output,
        ..Preset::default()
    }
}

fn runs_preset(preset: &str) -> SnippetCommand {
    SnippetCommand {
        preset: preset.into(),
        ..SnippetCommand::default()
    }
}

const RECIPES: &[Recipe] = &[
    Recipe {
        title: "Ask AI anywhere",
        about: "Type {p}ai, what you want, and ! to have the Instruction preset write it at the cursor.",
        secrets: &[],
        presets: Vec::new,
        snippets: || vec![("ai {instruction:text} !", runs_preset("Instruction"))],
    },
    Recipe {
        title: "Send to a webhook",
        about: "Posts the selected text or the current line to the address in WEBHOOK_URL (Slack, Discord, ntfy, n8n).",
        secrets: &["WEBHOOK_URL"],
        presets: || {
            vec![command_preset(
                "Webhook",
                "curl -fsS --data-urlencode text@- \"$WEBHOOK_URL\"",
                Output::None,
            )]
        },
        snippets: Vec::new,
    },
    Recipe {
        title: "Home Assistant script",
        about: "Type {p}ha and a script's name to run it, such as {p}ha lights_off. Needs HA_URL and a long-lived HA_TOKEN.",
        secrets: &["HA_URL", "HA_TOKEN"],
        presets: Vec::new,
        snippets: || {
            vec![(
                "ha {script:word}",
                SnippetCommand {
                    command: "curl -fsS -X POST -H \"Authorization: Bearer $HA_TOKEN\" -H \"Content-Type: application/json\" -d \"{\\\"entity_id\\\": \\\"script.{script}\\\"}\" \"$HA_URL/api/services/script/turn_on\"".into(),
                    run_only: true,
                    ..SnippetCommand::default()
                },
            )]
        },
    },
    Recipe {
        title: "Translate offline",
        about: "Translates Korean into English on this computer with argos-translate and its ko→en package; change -f and -t for other languages.",
        secrets: &[],
        presets: || {
            vec![command_preset(
                "Translate offline",
                "argos-translate -f ko -t en",
                Output::Replace,
            )]
        },
        snippets: Vec::new,
    },
    Recipe {
        title: "Look up a word",
        about: "Shows the dictionary entry of the selected word next to the cursor, with sdcv and a StarDict dictionary.",
        secrets: &[],
        presets: || {
            vec![command_preset(
                "Dictionary",
                "sdcv -n --utf8-output {text}",
                Output::Answer,
            )]
        },
        snippets: Vec::new,
    },
    Recipe {
        title: "Calculate",
        about: "Type {p}calc and a sum or a conversion ending in ? to type its result, such as {p}calc 12*7.5? or {p}calc 1 GiB to MB?. Needs qalc (libqalculate).",
        secrets: &[],
        presets: Vec::new,
        snippets: || {
            vec![(
                "calc {sum:text}?",
                SnippetCommand {
                    command: "qalc -t '{sum}'".into(),
                    ..SnippetCommand::default()
                },
            )]
        },
    },
    Recipe {
        title: "Save to notes",
        about: "Adds the selected text or the current line to ~/notes.md.",
        secrets: &[],
        presets: || {
            vec![command_preset(
                "Save to notes",
                "{ cat; echo; } >> \"$HOME/notes.md\"",
                Output::None,
            )]
        },
        snippets: Vec::new,
    },
];

/// The placeholders a snippet's name takes, as typed in braces.
fn name_placeholders(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = name;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        out.push(rest[open..open + close + 1].to_string());
        rest = &rest[open + close + 1..];
    }
    out
}

/// A small heading for one of the four questions.
fn question(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).strong());
    ui.add_space(2.0);
}

/// A row of buttons that pick one value.
fn picker<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, choices: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for (choice, label) in choices {
            if ui
                .add(egui::Button::selectable(*value == *choice, t(label)))
                .clicked()
                && *value != *choice
            {
                *value = *choice;
                changed = true;
            }
        }
    });
    changed
}

fn command_editor(ui: &mut egui::Ui, command: &mut String) {
    ui.add(
        egui::TextEdit::multiline(command)
            .font(egui::TextStyle::Monospace)
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    );
}

impl Settings {
    fn entries(&self) -> Vec<Entry> {
        let p = &self.config.profiles[self.profile];
        let prefix = p.snippets.prefix.trim();
        let mut out: Vec<Entry> = p
            .presets
            .iter()
            .enumerate()
            .map(|(i, preset)| Entry {
                selected: Selected::Preset(i),
                name: preset.name.clone(),
                detail: if preset.hotkey.is_empty() {
                    t("Palette").to_string()
                } else {
                    preset.hotkey.clone()
                },
                starts: Starts::Shortcut,
                runs: if preset.runs_command() || self.command_draft.as_ref() == Some(&preset.name)
                {
                    Runs::Command
                } else {
                    Runs::Ai
                },
            })
            .collect();
        let mut typed: Vec<Entry> = p
            .snippets
            .items
            .keys()
            .map(|name| (name, Runs::Text))
            .chain(p.snippets.commands.iter().map(|(name, c)| {
                let runs = if c.preset.is_empty() {
                    Runs::Command
                } else {
                    Runs::Preset
                };
                (name, runs)
            }))
            .map(|(name, runs)| Entry {
                selected: Selected::Snippet(name.clone()),
                name: format!("{prefix}{name}"),
                detail: match runs {
                    Runs::Preset => format!("→ {}", p.snippets.commands[name].preset),
                    _ => t(runs.label()).to_string(),
                },
                starts: Starts::Typed,
                runs,
            })
            .collect();
        typed.sort_by(|a, b| a.name.cmp(&b.name));
        out.extend(typed);
        out
    }

    pub(super) fn actions_page(&mut self, ui: &mut egui::Ui) {
        self.actions_main_card(ui);
        self.actions_list_card(ui);
        self.add_action_card(ui);
        self.recipes_card(ui);
        self.secrets_card(ui);
        self.ai_cards(ui);
        self.snippet_help_cards(ui);
    }

    fn actions_main_card(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.config.profiles[self.profile];
        let a = &mut p.assistant;
        let s = &mut p.snippets;
        card(ui, None, |ui| {
            row_for(
                ui,
                "assistant.palette_hotkey",
                t("Palette shortcut"),
                Some(t("Lists the actions that start with a shortcut")),
                |ui| keys::field(ui, "palette", &mut a.palette_hotkey),
            );
            row_for(
                ui,
                "assistant.popup",
                t("Show results"),
                Some(t(
                    "Next to the cursor uses the input method's candidate window",
                )),
                |ui| {
                    ui.radio_value(&mut a.popup, Popup::Window, t("In a window"));
                    ui.radio_value(&mut a.popup, Popup::Panel, t("Next to the cursor"));
                },
            );
            row_for(
                ui,
                "snippets.prefix",
                t("Typed names start with"),
                Some(
                    &t("Before a name, such as {}sig or {}today date yyyymmdd, then Space or Enter")
                        .replace("{}", &s.prefix),
                ),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.prefix)
                            .font(egui::TextStyle::Monospace)
                            .char_limit(1)
                            .desired_width(60.0),
                    );
                },
            );
            let on = !s.prefix.trim().is_empty();
            theme::row_when(
                ui,
                on,
                "snippets.pause_conversion",
                t("Pause auto-conversion in typed names"),
                Some(t(
                    "Words after a name's first word stay as typed until it ends",
                )),
                |ui| toggle(ui, &mut s.pause_conversion),
            );
        });
    }

    fn actions_list_card(&mut self, ui: &mut egui::Ui) {
        let entries = self.entries();
        if self
            .selected_action
            .as_ref()
            .is_none_or(|s| !entries.iter().any(|e| &e.selected == s))
        {
            self.selected_action = entries.first().map(|e| e.selected.clone());
        }
        let mut filter = self.action_filter;
        let shown: Vec<&Entry> = entries
            .iter()
            .filter(|e| match filter {
                Filter::All => true,
                Filter::Shortcut => e.starts == Starts::Shortcut,
                Filter::Typed => e.starts == Starts::Typed,
                Filter::Ai => e.runs == Runs::Ai || e.runs == Runs::Preset,
                Filter::Command => e.runs == Runs::Command,
                Filter::Text => e.runs == Runs::Text,
            })
            .collect();
        let mut pick = None;
        let mut swap = None;
        let mut restore = false;
        card(ui, Some(t("Your actions")), |ui| {
            theme::own_mark(ui, "presets");
            theme::own_mark(ui, "snippets.items");
            theme::own_mark(ui, "snippets.commands");
            picker(ui, &mut filter, &FILTERS);
            ui.add_space(6.0);
            let side = theme::split_side(ui, 620.0);
            ui.with_layout(theme::split_layout(ui, 620.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(side);
                    if shown.is_empty() {
                        ui.label(RichText::new(t("Nothing here yet.")).weak());
                    }
                    let presets = entries
                        .iter()
                        .filter(|e| matches!(e.selected, Selected::Preset(_)))
                        .count();
                    if presets == 0 {
                        restore = theme::button(ui, t("Restore the default presets")).clicked();
                    }
                    for e in &shown {
                        let selected = self.selected_action.as_ref() == Some(&e.selected);
                        let label = format!("{}   {}", e.name, e.detail);
                        match e.selected {
                            // Presets keep their order, which the palette shows.
                            Selected::Preset(i) => {
                                let (item, moved) = theme::ordered_item(ui, selected, &label);
                                if item.clicked() {
                                    pick = Some(e.selected.clone());
                                }
                                match moved {
                                    Some(true) if i + 1 < presets => swap = Some((i, i + 1)),
                                    Some(false) if i > 0 => swap = Some((i, i - 1)),
                                    _ => {}
                                }
                            }
                            Selected::Snippet(_) => {
                                let item =
                                    ui.add(egui::Button::selectable(selected, &label).truncate());
                                if item.clicked() {
                                    pick = Some(e.selected.clone());
                                }
                            }
                        }
                    }
                });
                ui.add_space(16.0);
                ui.vertical(|ui| match self.selected_action.clone() {
                    Some(Selected::Preset(i)) => self.preset_editor(ui, i),
                    Some(Selected::Snippet(name)) => self.snippet_editor(ui, &name),
                    None => {
                        ui.label(RichText::new(t("No actions")).weak());
                    }
                });
            });
        });
        self.action_filter = filter;
        if let Some(s) = pick {
            self.selected_action = Some(s);
        }
        if restore {
            self.config.profiles[self.profile].presets = prism_config::default_presets();
        }
        if let Some((a, b)) = swap {
            self.config.profiles[self.profile].presets.swap(a, b);
            if self.selected_action == Some(Selected::Preset(a)) {
                self.selected_action = Some(Selected::Preset(b));
            }
        }
    }

    fn preset_editor(&mut self, ui: &mut egui::Ui, i: usize) {
        let names = model_names(&self.config);
        let p = &mut self.config.profiles[self.profile];
        let prefix = p.snippets.prefix.trim().to_string();
        let presets = &mut p.presets;
        let snippets = &mut p.snippets;
        let Some(preset) = presets.get_mut(i) else {
            return;
        };
        let old_name = preset.name.clone();
        let mut remove = false;
        let mut duplicate = false;
        let mut add_typed = None;
        let mut remove_typed = None;
        ui.horizontal(|ui| {
            ui.label(t("Name"));
            ui.text_edit_singleline(&mut preset.name);
        });

        question(ui, t("How it starts"));
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Shortcut"));
            keys::field(ui, ("preset", i), &mut preset.hotkey);
        });
        theme::note(ui, t("It is always in the palette too."));
        let typed: Vec<String> = snippets
            .commands
            .iter()
            .filter(|(_, c)| c.preset.eq_ignore_ascii_case(&old_name))
            .map(|(n, _)| n.clone())
            .collect();
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Typed names"));
            for name in &typed {
                if theme::chip(ui, &format!("{prefix}{name}")).clicked() {
                    remove_typed = Some(name.clone());
                }
            }
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.typed_name)
                    .hint_text(t("name, such as fix"))
                    .font(egui::TextStyle::Monospace)
                    .desired_width(160.0),
            );
            let wanted = snippet_name(&self.typed_name, &prefix);
            let taken =
                snippets.items.contains_key(&wanted) || snippets.commands.contains_key(&wanted);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (theme::button_enabled(ui, !wanted.is_empty() && !taken, t("Add")).clicked()
                || (enter && !wanted.is_empty() && !taken))
                && !wanted.is_empty()
            {
                add_typed = Some(wanted);
            }
        });

        let mut runs = if preset.runs_command() || self.command_draft.as_ref() == Some(&old_name) {
            Runs::Command
        } else {
            Runs::Ai
        };
        question(ui, t("What it takes"));
        theme::note(
            ui,
            if preset.asks_instruction() {
                t(
                    "The selected text or the current line, and an instruction you type when it starts. On an empty line, the instruction alone.",
                )
            } else if runs == Runs::Command {
                t(
                    "The selected text or the current line, on the command's input and as {text}. It may take none.",
                )
            } else {
                t("The selected text, or the current line.")
            },
        );

        question(ui, t("What it runs"));
        if picker(
            ui,
            &mut runs,
            &[
                (Runs::Ai, Runs::Ai.label()),
                (Runs::Command, Runs::Command.label()),
            ],
        ) {
            match runs {
                Runs::Command => preset.command = "cat".into(),
                _ => {
                    preset.command.clear();
                    self.command_draft = None;
                    if preset.output == Output::None {
                        preset.output = Output::Replace;
                    }
                    if preset.prompt.trim().is_empty() {
                        preset.prompt =
                            "Improve the text below.\n\n<text>\n{{text}}\n</text>".into();
                    }
                }
            }
        }
        if runs == Runs::Command {
            command_editor(ui, &mut preset.command);
            self.command_draft = preset
                .command
                .trim()
                .is_empty()
                .then(|| preset.name.clone());
            theme::note(
                ui,
                t(
                    "Runs with /bin/sh. The text arrives on its input; {text}, {instruction}, {date}, and {random} reach it as arguments, never as shell code. Secrets are its environment variables, such as $WEBHOOK_URL.",
                ),
            );
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(
                    &mut preset.root,
                    t("Run as administrator (asks with polkit)"),
                );
                ui.label(t("Stop after"));
                ui.add(
                    egui::DragValue::new(&mut preset.timeout)
                        .range(0..=3600)
                        .suffix(" s"),
                );
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Model"));
                model_picker(ui, "preset-route", &mut preset.route, true, &names);
            });
            ui.add(
                egui::TextEdit::multiline(&mut preset.prompt)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(6),
            );
            theme::note(
                ui,
                t(
                    "Placeholders: {{text}}, {{instruction}} (asked for when the preset runs), {{your_language}} (your system's language, for answers such as Explain)",
                ),
            );
        }

        question(ui, t("What happens with the result"));
        let choices: &[Output] = if runs == Runs::Command {
            &Output::FOR_COMMANDS
        } else {
            &Output::ALL
        };
        theme::combo(ui, "output", t(preset.output.label()), theme::COMBO, |ui| {
            for o in choices {
                ui.selectable_value(&mut preset.output, *o, t(o.label()));
            }
        });

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            duplicate = theme::button(ui, t("Duplicate")).clicked();
            remove = theme::button(ui, t("Remove")).clicked();
        });

        let new_name = preset.name.clone();
        // Typed names that start the preset follow it.
        if new_name != old_name {
            for c in snippets.commands.values_mut() {
                if c.preset.eq_ignore_ascii_case(&old_name) {
                    c.preset = new_name.clone();
                }
            }
        }
        if let Some(name) = add_typed {
            snippets.commands.insert(name, runs_preset(&new_name));
            snippets.enabled = true;
            self.typed_name.clear();
        }
        if let Some(name) = remove_typed {
            snippets.commands.remove(&name);
        }
        if duplicate {
            let mut copy = presets[i].clone();
            copy.name = tf("{} copy", &copy.name);
            copy.hotkey.clear();
            presets.insert(i + 1, copy);
            self.selected_action = Some(Selected::Preset(i + 1));
        }
        if remove {
            presets.remove(i);
            snippets
                .commands
                .retain(|_, c| !c.preset.eq_ignore_ascii_case(&old_name));
            self.selected_action = None;
        }
    }

    fn snippet_editor(&mut self, ui: &mut egui::Ui, name: &str) {
        let now = prism_config::local_time();
        let p = &mut self.config.profiles[self.profile];
        let presets: Vec<String> = p.presets.iter().map(|x| x.name.clone()).collect();
        let s = &mut p.snippets;
        let prefix = s
            .prefix
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default();
        let mut names: Vec<String> = s.items.keys().chain(s.commands.keys()).cloned().collect();
        names.sort();
        let mut remove = None;
        let mut rename = None;
        snippet_name_row(
            ui,
            name,
            &prefix,
            &names,
            &mut self.snippet_rename,
            &mut remove,
            &mut rename,
        );
        open_sentence_warning(ui, name);

        question(ui, t("How it starts"));
        theme::note(
            ui,
            &tf(
                "Typed as {}, then Space or Enter.",
                &format!("{prefix}{name}"),
            ),
        );

        question(ui, t("What it takes"));
        let placeholders = name_placeholders(name);
        theme::note(
            ui,
            &if placeholders.is_empty() {
                t("Nothing: the name alone.").to_string()
            } else {
                tf(
                    "What is typed for {} in the name.",
                    &placeholders.join(", "),
                )
            },
        );

        question(ui, t("What it runs"));
        let mut runs = match s.commands.get(name) {
            Some(c) if !c.preset.is_empty() => Runs::Preset,
            Some(_) => Runs::Command,
            None => Runs::Text,
        };
        if picker(
            ui,
            &mut runs,
            &[
                (Runs::Text, Runs::Text.label()),
                (Runs::Command, Runs::Command.label()),
                (Runs::Preset, Runs::Preset.label()),
            ],
        ) {
            let text = s.items.remove(name);
            let command = s.commands.remove(name);
            match runs {
                Runs::Text => {
                    s.items.insert(name.to_string(), text.unwrap_or_default());
                }
                Runs::Command => {
                    let mut c = command.unwrap_or_default();
                    c.preset.clear();
                    s.commands.insert(name.to_string(), c);
                }
                _ => {
                    let preset = presets.first().cloned().unwrap_or_default();
                    s.commands.insert(name.to_string(), runs_preset(&preset));
                }
            }
        }
        if let Some(text) = s.items.get_mut(name) {
            ui.add(
                egui::TextEdit::multiline(text)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            if text.contains('{') && !prism_core::snippet::has_placeholders(name) {
                let filled = snippet_example(text, &now);
                ui.label(RichText::new(format!("→ {filled}")).weak().small());
            }
            question(ui, t("What happens with the result"));
            theme::note(ui, t("The text is typed in place of the name."));
        } else if let Some(c) = s.commands.get_mut(name) {
            if c.preset.is_empty() {
                command_editor(ui, &mut c.command);
                theme::note(
                    ui,
                    t(
                        "Runs with /bin/sh as you, or as root when asked. What you type for a placeholder reaches the command as an argument, never as shell code, and a value that starts with - is refused, since the command could read it as an option. Secrets are its environment variables.",
                    ),
                );
                question(ui, t("What happens with the result"));
                command_options(ui, c);
            } else {
                let shown = c.preset.clone();
                theme::combo(ui, "snippet-preset", shown, 220.0, |ui| {
                    for n in &presets {
                        ui.selectable_value(&mut c.preset, n.clone(), n);
                    }
                });
                theme::note(
                    ui,
                    t(
                        "Starts the preset as its shortcut would. What is typed for {instruction:text} is its instruction, and other placeholders fill the preset's of the same names.",
                    ),
                );
                question(ui, t("What happens with the result"));
                theme::note(ui, t("What the preset says."));
            }
        }
        if let Some(name) = remove {
            s.items.remove(&name);
            s.commands.remove(&name);
            self.selected_action = None;
        }
        if let Some((old, new)) = rename {
            if let Some(text) = s.items.remove(&old) {
                s.items.insert(new.clone(), text);
            } else if let Some(c) = s.commands.remove(&old) {
                s.commands.insert(new.clone(), c);
            }
            self.selected_action = Some(Selected::Snippet(new));
        }
    }

    fn add_action_card(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.config.profiles[self.profile];
        let prefix = p.snippets.prefix.trim().to_string();
        let new = &mut self.new_action;
        let mut added = None;
        card(ui, Some(t("Add an action")), |ui| {
            ui.label(RichText::new(t("How it starts")).strong());
            {
                if picker(
                    ui,
                    &mut new.starts,
                    &[
                        (Starts::Shortcut, "Shortcut or palette"),
                        (Starts::Typed, "Typed name"),
                    ],
                ) && new.starts == Starts::Shortcut
                    && matches!(new.runs, Runs::Text | Runs::Preset)
                {
                    new.runs = Runs::Ai;
                }
            }
            ui.label(RichText::new(t("What it runs")).strong());
            {
                let choices: &[(Runs, &str)] = match new.starts {
                    Starts::Shortcut => &[(Runs::Ai, "AI model"), (Runs::Command, "Command")],
                    Starts::Typed => &[
                        (Runs::Text, "Text"),
                        (Runs::Command, "Command"),
                        (Runs::Preset, "Preset"),
                    ],
                };
                picker(ui, &mut new.runs, choices);
            }
            ui.add(
                egui::TextEdit::singleline(&mut new.name)
                    .hint_text(match new.starts {
                        Starts::Shortcut => t("Name, such as Summarize"),
                        Starts::Typed => t("name, such as sig or today date {format}"),
                    })
                    .desired_width(f32::INFINITY),
            );
            let name = match new.starts {
                Starts::Shortcut => new.name.trim().to_string(),
                Starts::Typed => snippet_name(&new.name, &prefix),
            };
            if new.starts == Starts::Typed {
                open_sentence_warning(ui, &name);
            }
            let taken = match new.starts {
                Starts::Shortcut => p.presets.iter().any(|x| x.name.eq_ignore_ascii_case(&name)),
                Starts::Typed => {
                    p.snippets.items.contains_key(&name) || p.snippets.commands.contains_key(&name)
                }
            };
            if taken {
                ui.label(
                    RichText::new(t("This name is taken."))
                        .color(theme::error(ui))
                        .small(),
                );
            }
            if theme::button_enabled(ui, !name.is_empty() && !taken, t("Add")).clicked() {
                added = Some(name);
            }
        });
        let Some(name) = added else { return };
        let new = std::mem::take(&mut self.new_action);
        let selected = match (new.starts, new.runs) {
            (Starts::Shortcut, runs) => {
                p.presets.push(Preset {
                    name,
                    prompt: "Improve the text below.\n\n<text>\n{{text}}\n</text>".into(),
                    command: if runs == Runs::Command {
                        "cat".into()
                    } else {
                        String::new()
                    },
                    output: Output::Replace,
                    ..Preset::default()
                });
                p.assistant.enabled = true;
                Selected::Preset(p.presets.len() - 1)
            }
            (Starts::Typed, runs) => {
                match runs {
                    Runs::Text => {
                        p.snippets.items.insert(name.clone(), String::new());
                    }
                    Runs::Preset => {
                        let preset = p
                            .presets
                            .first()
                            .map(|x| x.name.clone())
                            .unwrap_or_default();
                        p.snippets
                            .commands
                            .insert(name.clone(), runs_preset(&preset));
                    }
                    _ => {
                        p.snippets
                            .commands
                            .insert(name.clone(), SnippetCommand::default());
                    }
                }
                p.snippets.enabled = true;
                Selected::Snippet(name)
            }
        };
        self.new_action.starts = new.starts;
        self.new_action.runs = new.runs;
        self.action_filter = Filter::All;
        self.selected_action = Some(selected);
    }

    fn recipes_card(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.config.profiles[self.profile];
        let prefix = p.snippets.prefix.trim().to_string();
        let mut added = None;
        card(ui, Some(t("Recipes")), |ui| {
            theme::note(
                ui,
                t(
                    "Starting points made of the same presets and typed names as yours; change them as you like. Tools they run must be installed.",
                ),
            );
            for (i, r) in RECIPES.iter().enumerate() {
                let presets = (r.presets)();
                let snippets = (r.snippets)();
                let have = presets.iter().all(|x| {
                    p.presets
                        .iter()
                        .any(|y| y.name.eq_ignore_ascii_case(&x.name))
                }) && snippets.iter().all(|(n, _)| {
                    p.snippets.commands.contains_key(*n) || p.snippets.items.contains_key(*n)
                });
                let about = t(r.about).replace("{p}", &prefix);
                row(ui, t(r.title), Some(&about), |ui| {
                    if theme::button_enabled(ui, !have, if have { t("Added") } else { t("Add") })
                        .clicked()
                    {
                        added = Some(i);
                    }
                });
                if !r.secrets.is_empty() {
                    ui.label(
                        RichText::new(tf("Needs the secrets {}", &r.secrets.join(", ")))
                            .weak()
                            .small(),
                    );
                }
            }
        });
        let Some(i) = added else { return };
        let r = &RECIPES[i];
        let mut selected = None;
        for preset in (r.presets)() {
            if !p
                .presets
                .iter()
                .any(|y| y.name.eq_ignore_ascii_case(&preset.name))
            {
                p.presets.push(preset);
                p.assistant.enabled = true;
                selected = Some(Selected::Preset(p.presets.len() - 1));
            }
        }
        for (name, command) in (r.snippets)() {
            if !p.snippets.commands.contains_key(name) && !p.snippets.items.contains_key(name) {
                p.snippets.commands.insert(name.to_string(), command);
                p.snippets.enabled = true;
                selected = Some(Selected::Snippet(name.to_string()));
            }
        }
        // Names the recipe reads wait for their values under Secrets.
        let secrets = self.secrets.get_or_insert_with(read_secrets);
        for name in r.secrets {
            if !secrets.iter().any(|(n, _)| n == name) {
                secrets.push((name.to_string(), String::new()));
            }
        }
        self.action_filter = Filter::All;
        if selected.is_some() {
            self.selected_action = selected;
        }
    }

    fn secrets_card(&mut self, ui: &mut egui::Ui) {
        let path = paths::secrets_file();
        let secrets = self.secrets.get_or_insert_with(read_secrets);
        let mut save = false;
        let mut remove = None;
        card(ui, Some(t("Secrets")), |ui| {
            theme::note(
                ui,
                t(
                    "Values such as tokens and webhook addresses, kept apart from the settings in a file only you can read. Commands get them as environment variables ($NAME). Every profile shares them.",
                ),
            );
            if let Some(why) = exec::secrets_refused(&path) {
                ui.label(RichText::new(why.trim_start_matches("Prism: ")).color(theme::error(ui)));
            }
            for (i, (name, value)) in secrets.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name.as_str()).monospace().strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::remove_button(ui) {
                            remove = Some(i);
                        }
                        let field = ui.add(
                            egui::TextEdit::singleline(value)
                                .password(true)
                                .hint_text(t("value"))
                                .desired_width(f32::INFINITY),
                        );
                        save |= field.lost_focus();
                    });
                });
            }
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.new_secret)
                        .font(egui::TextStyle::Monospace)
                        .hint_text(t("NAME"))
                        .desired_width(200.0),
                );
                let name = self.new_secret.trim().to_string();
                let valid = exec::valid_name(&name) && !secrets.iter().any(|(n, _)| *n == name);
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (theme::button_enabled(ui, valid, t("Add")).clicked() || enter) && valid {
                    secrets.push((name, String::new()));
                    self.new_secret.clear();
                }
            });
            theme::path(ui, &path);
        });
        if let Some(i) = remove {
            secrets.remove(i);
            save = true;
        }
        if save {
            let filled: Vec<(String, String)> = secrets
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .cloned()
                .collect();
            let text = exec::serialize_secrets(&filled);
            if text.is_empty() && !path.exists() {
                return;
            }
            self.status = match prism_config::write_private(&path, text.as_bytes()) {
                Ok(()) => t("Secrets saved").to_string(),
                Err(e) => tf("Cannot save the secrets: {}", &e.to_string()),
            };
        }
    }

    fn ai_cards(&mut self, ui: &mut egui::Ui) {
        let names = model_names(&self.config);
        let a = &mut self.config.profiles[self.profile].assistant;
        card(ui, Some(t("AI")), |ui| {
            row_for(
                ui,
                "assistant.default_route",
                t("Default model"),
                Some(t("An action can pick its own model")),
                |ui| model_picker(ui, "default-route", &mut a.default_route, false, &names),
            );
            divider(ui);
            ui.label(RichText::new(t("Common prompt")).strong());
            theme::note(
                ui,
                t("Sent with every preset, before the preset's own prompt."),
            );
            theme::own_mark(ui, "assistant.system_prompt");
            ui.add(
                egui::TextEdit::multiline(&mut a.system_prompt)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3),
            );
            if a.system_prompt != Assistant::default().system_prompt
                && theme::button(ui, t("Restore default")).clicked()
            {
                a.system_prompt = Assistant::default().system_prompt;
            }
        });
        card(ui, Some(t("Never change these terms")), |ui| {
            theme::own_mark(ui, "assistant.dictionary");
            lines_editor(
                ui,
                &mut a.dictionary,
                3,
                t("One per line, such as product names"),
            );
        });
        card(ui, Some(t("Generation")), |ui| {
            row_for(
                ui,
                "assistant.structured_output",
                t("Strict reply format"),
                Some(t(
                    "Models must answer as JSON, so a confused model can't add chatter. Turn off for models that reject it.",
                )),
                |ui| toggle(ui, &mut a.structured_output),
            );
            row_for(ui, "assistant.temperature", t("Temperature"), None, |ui| {
                ui.add(egui::Slider::new(&mut a.temperature, 0.0..=1.5));
            });
            row_for(
                ui,
                "assistant.max_output_tokens",
                t("Max output tokens"),
                None,
                |ui| {
                    ui.add(egui::DragValue::new(&mut a.max_output_tokens).range(64..=32768));
                },
            );
            row_for(
                ui,
                "assistant.max_input_chars",
                t("Max input characters"),
                None,
                |ui| {
                    ui.add(egui::DragValue::new(&mut a.max_input_chars).range(100..=200_000));
                },
            );
        });
        card(ui, Some(t("Explain changes")), |ui| {
            theme::note(ui, t("{{original}} is the text before the change."));
            theme::own_mark(ui, "assistant.explain_changes_prompt");
            ui.add(
                egui::TextEdit::multiline(&mut a.explain_changes_prompt)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
        });
    }

    fn snippet_help_cards(&mut self, ui: &mut egui::Ui) {
        let now = prism_config::local_time();
        let prefix = self.config.profiles[self.profile]
            .snippets
            .prefix
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default();
        card(ui, Some(t("Placeholders")), |ui| {
            theme::note(
                ui,
                t(
                    "A word in braces in a name takes the word typed there, and the same braces in the text or command put it in. {name:number} takes only a number, {name:word} only letters and digits, and {name:text} a whole sentence, which needs a word after it that ends the sentence.",
                ),
            );
            for (name, text, typed) in [
                (
                    "today date {format}",
                    "{date:{format}}",
                    "today date yyyymmdd + Enter",
                ),
                (
                    "pw {length:number}",
                    "{random:{length} clear}",
                    "pw 16 + Enter",
                ),
                (
                    "ai {instruction:text} !",
                    "→ Instruction",
                    "ai 이 문장 다듬어 줘! + Enter",
                ),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(name).monospace().strong());
                    ui.label("→");
                    ui.label(RichText::new(text).monospace());
                });
                ui.label(
                    RichText::new(format!("{}: {prefix}{typed}", t("You type")))
                        .weak()
                        .small(),
                );
            }
        });
        card(ui, Some(t("Date and time")), |ui| {
            ui.label(RichText::new(t("Put these in a snippet's text:")).weak());
            for example in [
                "{date}",
                "{time}",
                "{date:yyyy mm dd}",
                "{date:yyyy.m.d (aaa)}",
                "{time:오전/오후 h:mm}",
                "{date:dddd, MMMM d}",
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(example).monospace());
                    ui.label(format!("→ {}", snippet_example(example, &now)));
                });
            }
            ui.add_space(4.0);
            theme::note(
                ui,
                t(
                    "yyyy year · M or MM month · d or dd day · H or HH hour · h or hh 12-hour \
                     hour · m or mm minutes after an hour, otherwise the month · s or ss \
                     seconds · AM/PM · 오전/오후 · ddd or dddd weekday · aaa or aaaa 요일. \
                     Text in 'single quotes' stays as written.",
                ),
            );
        });
        let r = &mut self.random;
        card(ui, Some(t("Random text")), |ui| {
            theme::note(
                ui,
                t(
                    "New at every use, such as a password. Pick the options, then put the variable in a snippet's text.",
                ),
            );
            row(ui, t("Length"), None, |ui| {
                ui.add(egui::Slider::new(&mut r.length, 4..=64));
            });
            row(ui, t("Characters"), None, |ui| {
                ui.checkbox(&mut r.symbols, t("Symbols"));
                ui.checkbox(&mut r.digits, t("Digits"));
                ui.checkbox(&mut r.lower, t("Small letters"));
                ui.checkbox(&mut r.upper, t("Capitals"));
            });
            if r.digits {
                row(ui, t("Digits at least"), None, |ui| {
                    ui.add(egui::DragValue::new(&mut r.min_digits).range(0..=16));
                });
            }
            if r.symbols {
                row(ui, t("Symbols at least"), None, |ui| {
                    ui.add(egui::DragValue::new(&mut r.min_symbols).range(0..=16));
                });
            }
            row(
                ui,
                t("Leave out look-alike characters"),
                Some("0 O o 1 l I"),
                |ui| toggle(ui, &mut r.clear),
            );
            // Something must be left to draw from.
            if !(r.upper || r.lower || r.digits || r.symbols) {
                r.lower = true;
            }
            divider(ui);
            let variable = r.variable();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&variable).monospace().strong());
                if theme::button(ui, t("Copy")).clicked() {
                    ui.ctx().copy_text(variable.clone());
                }
            });
            ui.label(
                RichText::new(format!("→ {}", snippet_example(&variable, &now)))
                    .monospace()
                    .weak(),
            );
        });
    }
}

/// The secrets file's entries, as the Secrets card edits them.
fn read_secrets() -> Vec<(String, String)> {
    std::fs::read_to_string(paths::secrets_file())
        .map(|text| exec::parse_secrets(&text))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipes_parse_as_actions() {
        for r in RECIPES {
            for name in (r.snippets)().iter().map(|(n, _)| *n) {
                assert!(prism_core::snippet::unknown_kind(name).is_none(), "{name}");
                assert!(!prism_core::snippet::open_sentence(name), "{name}");
            }
        }
        assert_eq!(
            name_placeholders("calc {sum:text} = {x}"),
            ["{sum:text}", "{x}"]
        );
    }
}
