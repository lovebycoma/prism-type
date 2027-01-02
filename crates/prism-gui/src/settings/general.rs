//! What holds for all of Prism Type: the master switch, the languages the
//! fcitx5 group gives it, and this window's language.

use prism_core::Lang;

use super::{El, Msg, Page, Part, Settings, lang_label, msg};
use crate::i18n::LANGUAGES;
use nokmagi as ui;
use nokmagi::i18n::t;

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
                    return (t("common.keyboard_layout").to_string(), None);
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
                ui::row(t("general.no_feature"))
                    .description(t("general.no_feature_about"))
                    .control(
                        ui::primary_button(t("common.choose_features")).on_press(msg(move |s| {
                            s.profile = base;
                            s.open(Page::Profile(Part::Overview));
                        })),
                    ),
            )
        })
    }

    pub(super) fn general_page(&self) -> El<'_> {
        let mut languages = ui::section()
            .title(t("common.languages").to_string())
            .description(t("general.languages_about").to_string());
        for (lang, on, _) in self.active_langs() {
            let (name, keyboard) = self.input_method(lang);
            languages =
                languages.push(ui::row(lang_label(lang)).control(ui::state(name, keyboard, on)));
        }
        let mut choices: Vec<(String, String)> =
            vec![("auto".into(), t("general.automatic").into())];
        choices.extend(LANGUAGES.iter().map(|l| (l.id.into(), l.name.into())));
        let shown = choices
            .iter()
            .find(|(id, _)| *id == self.config.ui_language)
            .map_or(t("general.automatic").to_string(), |(_, l)| l.clone());
        ui::page(t("common.general").to_string())
            .subtitle(t("general.about").to_string())
            .push(
                ui::section().push(
                    ui::row(t("general.enable_prism_type").to_string())
                        .description(t("general.enable_prism_type_about").to_string())
                        .control(self.switch(self.config.enabled, |s, on| s.config.enabled = on)),
                ),
            )
            .push_maybe(self.nothing_on())
            .push(languages)
            .push(
                ui::section()
                    .title(t("general.appearance").to_string())
                    .push(
                        ui::row(t("general.language_window").to_string())
                            .description(t("general.language_window_about").to_string())
                            .control(self.select(
                                shown,
                                Some(self.config.ui_language.clone()),
                                choices,
                                |s, id| s.config.ui_language = id,
                            )),
                    ),
            )
            .into()
    }
}
