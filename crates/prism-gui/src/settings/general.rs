//! What holds for all of Prism Type: the master switch, the languages the
//! fcitx5 group gives it, and this window's language.

use prism_core::Lang;

use super::{El, Msg, Page, Part, Settings, lang_label, msg};
use crate::i18n::t;
use crate::ui;

impl Settings {
    /// The input method a language is typed with, or the one it would
    /// need, and its keyboard.
    pub(super) fn input_method(&self, lang: Lang) -> (String, Option<String>) {
        match lang {
            Lang::Latin => {
                let keyboard = self
                    .input_methods
                    .iter()
                    .find(|n| n.starts_with("keyboard-"));
                let Some(name) = keyboard else {
                    return (t("a keyboard layout").to_string(), None);
                };
                let layout = prism_core::LatinLayout::from_input_method(name);
                (name.clone(), layout.map(|l| l.label().to_string()))
            }
            Lang::Hangul => {
                let on = self.langs().contains(&Lang::Hangul);
                let first = (self.input_methods.iter()).find(|n| *n == "hangul" || *n == "semoe");
                let name = match first {
                    Some(name) if name == "semoe" => "fcitx5-semoe",
                    _ => "fcitx5-hangul",
                };
                let keyboard = self.hangul_layout.clone().filter(|_| on);
                (name.into(), keyboard)
            }
            Lang::Kana => ("fcitx5-mozc".into(), None),
        }
    }

    /// Where to go while the profile in use has every feature off: the
    /// switch above says on, and nothing would happen.
    fn nothing_on(&self) -> Option<ui::Section<'_, Msg>> {
        let profile = &self.config.profiles[self.config.base_index()];
        let on = profile.conversion.enabled
            || profile.assistant.enabled
            || profile.snippets.enabled
            || profile.prediction.enabled;
        let base = self.config.base_index();
        (!on && self.config.enabled).then(|| {
            ui::section().push(
                ui::row(t("No feature is on yet"))
                    .description(t(
                        "Turn on auto-conversion, automations, or word suggestions in the profile.",
                    ))
                    .control(
                        ui::primary_button(t("Choose features")).on_press(msg(move |s| {
                            s.profile = base;
                            s.open(Page::Profile(Part::Overview));
                        })),
                    ),
            )
        })
    }

    pub(super) fn general_page(&self) -> El<'_> {
        let mut languages = ui::section()
            .title(t("Languages").to_string())
            .description(t(
                "Auto-conversion works between the input methods in your fcitx5 group. One shown in gray is not in the group, so its language is off and never loaded.",
            ).to_string());
        for (lang, on, _) in self.active_langs() {
            let (name, keyboard) = self.input_method(lang);
            languages =
                languages.push(ui::row(lang_label(lang)).control(ui::state(name, keyboard, on)));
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
            .push_maybe(self.nothing_on())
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
