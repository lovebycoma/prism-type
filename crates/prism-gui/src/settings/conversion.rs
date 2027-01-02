//! A profile's pages for auto-conversion, word suggestions, the input
//! method, and what it learns.

use super::bind::{Keys, whole};
use super::{El, Msg, Part, Settings};
use nokmagi as ui;
use nokmagi::i18n::{t, tf};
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
                let why = tf("conversion_page.not_in_group", &name);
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
            t("common.not_set"),
            Keys::Shortcut,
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
                    self.row(
                        "conversion.toggle_hotkey",
                        t("conversion_page.toggle_hotkey"),
                    )
                    .description(t("conversion_page.toggle_hotkey_about").to_string())
                    .control(hotkey),
                ),
            )
            .push(
                ui::section()
                    .title(t("common.languages").to_string())
                    .description(t("conversion_page.languages_about").to_string())
                    .push(self.pair_switch(
                        "english_korean",
                        t("conversion_page.english_korean"),
                        [Lang::Latin, Lang::Hangul],
                        |c| c.english_korean,
                        |c, on| c.english_korean = on,
                    ))
                    .push(self.pair_switch(
                        "english_japanese",
                        t("conversion_page.english_japanese"),
                        [Lang::Latin, Lang::Kana],
                        |c| c.english_japanese,
                        |c, on| c.english_japanese = on,
                    ))
                    .push(self.pair_switch(
                        "korean_japanese",
                        t("conversion_page.korean_japanese"),
                        [Lang::Hangul, Lang::Kana],
                        |c| c.korean_japanese,
                        |c, on| c.korean_japanese = on,
                    )),
            )
            .push(
                ui::section()
                    .title(t("conversion_page.when_convert").to_string())
                    .push(self.conversion_switch(
                        "midword",
                        t("conversion_page.midword"),
                        t("conversion_page.midword_about"),
                        |c| c.midword,
                        |c, on| c.midword = on,
                    ))
                    .push(
                        self.row(
                            "conversion.midword_min_keys",
                            t("conversion_page.midword_min_keys"),
                        )
                        .when_on(c.midword)
                        .control(min_keys),
                    )
                    .push(self.conversion_switch(
                        "convert_on_enter",
                        t("conversion_page.convert_on_enter"),
                        "",
                        |c| c.convert_on_enter,
                        |c, on| c.convert_on_enter = on,
                    ))
                    .push(self.conversion_switch(
                        "convert_on_pause",
                        t("conversion_page.convert_on_pause"),
                        t("conversion_page.convert_on_pause_about"),
                        |c| c.convert_on_pause,
                        |c, on| c.convert_on_pause = on,
                    ))
                    .push(
                        self.row("conversion.pause_ms", t("conversion_page.pause_ms"))
                            .description(t("conversion_page.pause_ms_about").to_string())
                            .when_on(c.convert_on_pause)
                            .control(pause),
                    )
                    .push(self.conversion_switch(
                        "first_word_only",
                        t("conversion_page.first_word_only"),
                        t("conversion_page.first_word_only_about"),
                        |c| c.first_word_only,
                        |c, on| c.first_word_only = on,
                    ))
                    .push(self.conversion_switch(
                        "protect_code",
                        t("conversion_page.protect_code"),
                        t("conversion_page.protect_code_about"),
                        |c| c.protect_code,
                        |c, on| c.protect_code = on,
                    )),
            )
            .push(
                ui::section()
                    .title(t("common.undo").to_string())
                    .push(self.conversion_switch(
                        "undo_with_language_key",
                        t("conversion_page.undo_with_language_key"),
                        t("conversion_page.undo_with_language_key_about"),
                        |c| c.undo_with_language_key,
                        |c, on| c.undo_with_language_key = on,
                    ))
                    .push(
                        self.conversion_switch(
                            "show_undo_hint",
                            t("conversion_page.show_undo_hint"),
                            t("conversion_page.show_undo_hint_about"),
                            |c| c.show_undo_hint,
                            |c, on| c.show_undo_hint = on,
                        )
                        .when_on(c.undo_with_language_key),
                    )
                    .push(self.conversion_switch(
                        "lock_after_switch",
                        t("conversion_page.lock_after_switch"),
                        t("conversion_page.lock_after_switch_about"),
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
            t("common.not_set"),
            Keys::Shortcut,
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
                        self.row("prediction.count", t("prediction_page.count"))
                            .description(t("prediction_page.count_about").to_string())
                            .control(count),
                    )
                    .push(
                        self.row("prediction.accept_key", t("prediction_page.accept_key"))
                            .description(t("prediction_page.accept_key_about").to_string())
                            .control(accept),
                    )
                    .push(
                        self.row("prediction.delay_ms", t("prediction_page.delay_ms"))
                            .description(t("prediction_page.delay_ms_about").to_string())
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
                    self.row("input.show_mode", t("input_page.show_mode"))
                        .description(t("input_page.show_mode_about").to_string())
                        .control(self.switch(show, |s, on| {
                            s.config.profiles[s.profile].input.show_mode = on
                        }))
                        .below(ui::callout(
                            ui::Tone::Info,
                            t("input_page.fcitx5_shows_mode").to_string(),
                        )),
                ),
            )
            .into()
    }

    /// What this profile learns from typing, one card per feature that is
    /// on. What was learned is on the Learned data page.
    pub(super) fn learning_page(&self) -> El<'_> {
        let p = self.config.profiles[self.profile].clone();
        let mut page = self
            .profile_page(Part::Learning)
            .push(ui::callout(ui::Tone::Info, t("learning.about").to_string()));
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
                    .title(t("common.auto_conversion").to_string())
                    .push(self.conversion_switch(
                        "learn_typed_words",
                        t("learning.typed_words"),
                        t("learning.typed_words_about"),
                        |c| c.learn_typed_words,
                        |c, on| c.learn_typed_words = on,
                    ))
                    .push(
                        self.row("conversion.learn_typed_after", t("learning.typed_after"))
                            .when_on(p.conversion.learn_typed_words)
                            .control(typed_after),
                    )
                    .push(self.conversion_switch(
                        "learn_reverts",
                        t("learning.reverts"),
                        t("learning.reverts_about"),
                        |c| c.learn_reverts,
                        |c, on| c.learn_reverts = on,
                    ))
                    .push(
                        self.row(
                            "conversion.learn_after_reverts",
                            t("learning.after_reverts"),
                        )
                        .when_on(p.conversion.learn_reverts)
                        .control(after_reverts),
                    ),
            );
        }
        if p.assistant.enabled {
            page = page.push(
                ui::section()
                    .title(t("common.automation").to_string())
                    .push(
                        self.row("assistant.learn_instructions", t("learning.instructions"))
                            .description(t("learning.instructions_about").to_string())
                            .control(self.switch(p.assistant.learn_instructions, |s, on| {
                                s.config.profiles[s.profile].assistant.learn_instructions = on
                            })),
                    ),
            );
        }
        if p.prediction.enabled {
            page = page.push(
                ui::section()
                    .title(t("common.word_suggestions").to_string())
                    .push(
                        self.row("prediction.learn", t("learning.word_pairs"))
                            .description(t("learning.word_pairs_about").to_string())
                            .control(self.switch(p.prediction.learn, |s, on| {
                                s.config.profiles[s.profile].prediction.learn = on
                            })),
                    ),
            );
        }
        page.into()
    }
}
