//! A profile's pages for auto-conversion, word suggestions, the input
//! method, and what it learns.

use super::bind::whole;
use super::{El, Msg, Part, Settings};
use crate::i18n::{t, tf};
use crate::ui;
use prism_core::Lang;

/// The conversion settings of the profile on screen.
macro_rules! conversion {
    ($s:ident) => {
        $s.config.profiles[$s.profile].conversion
    };
}

impl Settings {
    /// A switch row for one of the profile's conversion settings.
    /// A language pair's switch: locked, with what is missing, while one
    /// of its input methods is not in the fcitx5 group.
    fn pair_switch<'a>(
        &self,
        key: &'static str,
        label: &str,
        pair: [Lang; 2],
        get: fn(&prism_config::Conversion) -> bool,
        set: fn(&mut prism_config::Conversion, bool),
    ) -> ui::Row<'a, Msg> {
        let langs = self.langs();
        match pair.into_iter().find(|lang| !langs.contains(lang)) {
            Some(missing) => {
                let name = self.input_method(missing).0;
                let why = tf("{} is not in your fcitx5 group.", &name);
                self.conversion_switch(key, label, "", get, set)
                    .description(why)
                    .when_on(false)
            }
            None => self.conversion_switch(key, label, "", get, set),
        }
    }

    fn conversion_switch<'a>(
        &self,
        key: &'static str,
        label: &str,
        description: &str,
        get: fn(&prism_config::Conversion) -> bool,
        set: fn(&mut prism_config::Conversion, bool),
    ) -> ui::Row<'a, Msg> {
        let on = get(&conversion!(self));
        self.row(&format!("conversion.{key}"), label)
            .description(description.to_string())
            .control(self.switch(on, move |s, on| set(&mut conversion!(s), on)))
    }

    pub(super) fn conversion_page(&self) -> El<'_> {
        let c = conversion!(self).clone();
        let hotkey = self.shortcut(
            "conversion.toggle_hotkey",
            &c.toggle_hotkey,
            t("Not set"),
            false,
            |s, key| conversion!(s).toggle_hotkey = key,
        );
        let min_keys = self.number(
            "conversion.midword_min_keys",
            c.midword_min_keys as f64,
            whole(2, 6),
            |s, v| conversion!(s).midword_min_keys = v as _,
        );
        let pause = self.number(
            "conversion.pause_ms",
            c.pause_ms as f64,
            whole(200, 3000).step(100.0).unit("ms"),
            |s, v| conversion!(s).pause_ms = v as _,
        );
        self.profile_page(Part::Conversion)
            .push(
                ui::section().push(
                    self.row("conversion.toggle_hotkey", t("Pause/resume shortcut"))
                        .description(t("Turns auto-conversion off and on again while you type").to_string())
                        .control(hotkey),
                ),
            )
            .push(
                ui::section()
                    .title(t("Languages").to_string())
                    .description(
                        t("Pairs conversion switches between, in both directions. A pair needs both input methods in your fcitx5 group.")
                            .to_string(),
                    )
                    .push(self.pair_switch(
                        "english_korean",
                        t("English ↔ Korean"),
                        [Lang::Latin, Lang::Hangul],
                        |c| c.english_korean,
                        |c, on| c.english_korean = on,
                    ))
                    .push(self.pair_switch(
                        "english_japanese",
                        t("English ↔ Japanese"),
                        [Lang::Latin, Lang::Kana],
                        |c| c.english_japanese,
                        |c, on| c.english_japanese = on,
                    ))
                    .push(self.pair_switch(
                        "korean_japanese",
                        t("Korean ↔ Japanese"),
                        [Lang::Hangul, Lang::Kana],
                        |c| c.korean_japanese,
                        |c, on| c.korean_japanese = on,
                    )),
            )
            .push(
                ui::section()
                    .title(t("When to convert").to_string())
                    .push(self.conversion_switch(
                        "midword",
                        t("Convert while typing"),
                        t("Before the word ends, once the other language is clear"),
                        |c| c.midword,
                        |c, on| c.midword = on,
                    ))
                    .push(
                        self.row(
                            "conversion.midword_min_keys",
                            t("Keys before converting mid-word"),
                        )
                        .when_on(c.midword)
                        .control(min_keys),
                    )
                    .push(self.conversion_switch(
                        "convert_on_enter",
                        t("Convert when pressing Enter"),
                        "",
                        |c| c.convert_on_enter,
                        |c, on| c.convert_on_enter = on,
                    ))
                    .push(self.conversion_switch(
                        "convert_on_pause",
                        t("Convert when you pause"),
                        t("A pause in typing counts like Space or a period"),
                        |c| c.convert_on_pause,
                        |c, on| c.convert_on_pause = on,
                    ))
                    .push(
                        self.row("conversion.pause_ms", t("Pause length"))
                            .description(
                                t("How long a pause counts as the end of a word").to_string(),
                            )
                            .when_on(c.convert_on_pause)
                            .control(pause),
                    )
                    .push(self.conversion_switch(
                        "first_word_only",
                        t("First word only"),
                        t("Only the first word after you come into a field converts, where the mode is unknown; after that 한/영 is up to you"),
                        |c| c.first_word_only,
                        |c, on| c.first_word_only = on,
                    ))
                    .push(self.conversion_switch(
                        "protect_code",
                        t("Leave code alone"),
                        t("build.sh, v2, URLs"),
                        |c| c.protect_code,
                        |c, on| c.protect_code = on,
                    )),
            )
            .push(
                ui::section()
                    .title(t("Undo").to_string())
                    .push(self.conversion_switch(
                        "undo_with_language_key",
                        t("Undo with the language key"),
                        t("한/영 or your fcitx5 trigger key right after a conversion"),
                        |c| c.undo_with_language_key,
                        |c, on| c.undo_with_language_key = on,
                    ))
                    .push(
                        self.conversion_switch(
                            "show_undo_hint",
                            t("Show what changed"),
                            t("A brief note at the cursor after each conversion"),
                            |c| c.show_undo_hint,
                            |c, on| c.show_undo_hint = on,
                        )
                        .when_on(c.undo_with_language_key),
                    )
                    .push(self.conversion_switch(
                        "lock_after_switch",
                        t("Keep the mode you switch to"),
                        t("The first letter typed after 한/영 or another switch key is taken as meant, so that word stays in its mode; a Korean particle after it still converts (Code를)"),
                        |c| c.lock_after_switch,
                        |c, on| c.lock_after_switch = on,
                    )),
            )
            .into()
    }

    pub(super) fn prediction_page(&self) -> El<'_> {
        let w = self.config.profiles[self.profile].prediction.clone();
        let count = self.number("prediction.count", w.count as f64, whole(1, 5), |s, v| {
            s.config.profiles[s.profile].prediction.count = v as _
        });
        let accept = self.shortcut(
            "prediction.accept_key",
            &w.accept_key,
            t("Not set"),
            false,
            |s, key| s.config.profiles[s.profile].prediction.accept_key = key,
        );
        let delay = self.number(
            "prediction.delay_ms",
            w.delay_ms as f64,
            whole(200, 3000).step(100.0).unit("ms"),
            |s, v| s.config.profiles[s.profile].prediction.delay_ms = v as _,
        );
        self.profile_page(Part::Prediction)
            .push(
                ui::section()
                    .push(
                        self.row("prediction.count", t("Suggestions"))
                            .description(t("How many words are offered at once").to_string())
                            .control(count),
                    )
                    .push(
                        self.row("prediction.accept_key", t("Insert the first suggestion"))
                            .description(t("Alt+1 to Alt+9 pick any suggestion").to_string())
                            .control(accept),
                    )
                    .push(
                        self.row("prediction.delay_ms", t("Wait before suggesting"))
                            .description(
                                t("How long after a space the suggestions appear").to_string(),
                            )
                            .control(delay),
                    ),
            )
            .into()
    }

    /// What follows the input method itself, with any feature on or off.
    pub(super) fn input_page(&self) -> El<'_> {
        let show = self.config.profiles[self.profile].input.show_mode;
        self.profile_page(Part::Input)
            .push(
                ui::section().push(
                    self.row("input.show_mode", t("Show the input mode"))
                        .description(
                            t("A, 한, or あ at the cursor when you come into a field and when you type again after a long pause")
                                .to_string(),
                        )
                        .control(self.switch(show,
                            |s, on| s.config.profiles[s.profile].input.show_mode = on,
                        ))
                        .below(ui::callout(
                            ui::Tone::Info,
                            t("fcitx5 can show the mode itself when you switch or come into a field (fcitx5 settings, Global options, Behavior), for every program alike. This one also shows after a long pause and follows the profile. Use only one of the two: with both on, fcitx5's own label (en) shows instead of A.")
                                .to_string(),
                        )),
                ),
            )
            .into()
    }

    /// What this profile learns from typing, one card per feature that is
    /// on. What was learned is on the Learned data page.
    pub(super) fn learning_page(&self) -> El<'_> {
        let p = self.config.profiles[self.profile].clone();
        let mut page = self.profile_page(Part::Learning).push(ui::callout(
            ui::Tone::Info,
            t("What is learned from your typing stays in files on this computer. See and remove it under Learned data.")
                .to_string(),
        ));
        if p.conversion.enabled {
            let typed_after = self.number(
                "conversion.learn_typed_after",
                p.conversion.learn_typed_after as f64,
                whole(1, 5),
                |s, v| conversion!(s).learn_typed_after = v as _,
            );
            let after_reverts = self.number(
                "conversion.learn_after_reverts",
                p.conversion.learn_after_reverts as f64,
                whole(1, 10),
                |s, v| conversion!(s).learn_after_reverts = v as _,
            );
            page = page.push(
                ui::section()
                    .title(t("Auto-conversion").to_string())
                    .push(self.conversion_switch(
                        "learn_typed_words",
                        t("Learn words I type"),
                        t("Names and terms in no dictionary that you keep typing, and the reading you choose with the switch key for keys that are a word in two languages."),
                        |c| c.learn_typed_words,
                        |c, on| c.learn_typed_words = on,
                    ))
                    .push(
                        self.row(
                            "conversion.learn_typed_after",
                            t("Learn after this many uses"),
                        )
                        .when_on(p.conversion.learn_typed_words)
                        .control(typed_after),
                    )
                    .push(self.conversion_switch(
                        "learn_reverts",
                        t("Learn from conversions I undo"),
                        t("A word you undo several times is left alone from then on."),
                        |c| c.learn_reverts,
                        |c, on| c.learn_reverts = on,
                    ))
                    .push(
                        self.row(
                            "conversion.learn_after_reverts",
                            t("Undos before a word is left alone"),
                        )
                        .when_on(p.conversion.learn_reverts)
                        .control(after_reverts),
                    ),
            );
        }
        if p.assistant.enabled {
            page = page.push(
                ui::section().title(t("Automation").to_string()).push(
                    self.row(
                        "assistant.learn_instructions",
                        t("Remember instructions I type"),
                    )
                    .description(
                        t("↑ brings back instructions typed for automations such as Instruction. Kept until you log out.")
                            .to_string(),
                    )
                    .control(self.switch(p.assistant.learn_instructions,
                        |s, on| s.config.profiles[s.profile].assistant.learn_instructions = on,
                    )),
                ),
            );
        }
        if p.prediction.enabled {
            page = page.push(
                ui::section().title(t("Word suggestions").to_string()).push(
                    self.row("prediction.learn", t("Learn word pairs I type"))
                        .description(
                            t("Which word you type after which. With this off, suggestions come only from pairs learned before.")
                                .to_string(),
                        )
                        .control(self.switch(p.prediction.learn,
                            |s, on| s.config.profiles[s.profile].prediction.learn = on,
                        )),
                ),
            );
        }
        page.into()
    }
}
