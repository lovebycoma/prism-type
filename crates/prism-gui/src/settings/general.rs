//! What holds for all of Prism Type: the master switch, the languages the
//! fcitx5 group gives it, and this window's language.

use prism_core::Lang;

use super::{El, Settings, lang_label};
use crate::i18n::t;
use crate::ui;

impl Settings {
    /// The input method a language is typed with and its keyboard, or
    /// the one it would need.
    fn input_method(&self, lang: Lang) -> String {
        match lang {
            Lang::Latin => {
                let keyboard = self
                    .input_methods
                    .iter()
                    .find(|n| n.starts_with("keyboard-"));
                let Some(name) = keyboard else {
                    return t("a keyboard layout").to_string();
                };
                match prism_core::LatinLayout::from_input_method(name) {
                    Some(layout) => format!("{name} · {}", layout.label()),
                    None => name.clone(),
                }
            }
            Lang::Hangul if self.langs().contains(&Lang::Hangul) => {
                format!("fcitx5-hangul · {}", self.hangul_layout)
            }
            Lang::Hangul => "fcitx5-hangul".into(),
            Lang::Kana => "fcitx5-mozc".into(),
        }
    }

    pub(super) fn general_page(&self) -> El<'_> {
        let mut languages = ui::section()
            .title(t("Languages").to_string())
            .description(t(
                "Auto-conversion works between the input methods in your fcitx5 group. One shown in gray is not in the group, so its language is off and never loaded.",
            ).to_string());
        for (lang, on, _) in self.active_langs() {
            languages = languages
                .push(ui::row(lang_label(lang)).control(ui::state(self.input_method(lang), on)));
        }
        let choices: Vec<(String, String)> = vec![
            ("auto".into(), t("Automatic").into()),
            ("en".into(), "English".into()),
            ("ko".into(), "한국어".into()),
        ];
        let shown = choices
            .iter()
            .find(|(id, _)| *id == self.config.ui_language)
            .map_or(t("Automatic").to_string(), |(_, l)| l.clone());
        ui::page(t("General").to_string())
            .subtitle(
                t("Prism Type fixes text typed in the wrong input mode and runs automations.")
                    .to_string(),
            )
            .push(
                ui::section().push(
                    ui::row(t("Enable Prism Type").to_string())
                        .description(
                            t("Turns everything off inside fcitx5. Also in fcitx5's addon settings.")
                                .to_string(),
                        )
                        .control(self.switch(self.config.enabled,
                            |s, on| s.config.enabled = on,
                        )),
                ),
            )
            .push(languages)
            .push(
                ui::section().title(t("Appearance").to_string()).push(
                    ui::row(t("Language of this window").to_string())
                        .description(t("Applies after reopening the window").to_string())
                        .control(self.select(shown,
                            Some(self.config.ui_language.clone()),
                            choices,
                            |s, id| s.config.ui_language = id,
                        )),
                ),
            )
            .into()
    }
}
