//! A profile's own page: its name, the features it turns on, and what can
//! be done with the profile itself.

use super::{El, Page, Part, Settings, msg, msg_if};
use crate::i18n::t;
use crate::ui;

use super::bind::text;

impl Settings {
    /// Renames the profile on screen; the default profile's name and the
    /// rules that pick it follow.
    fn rename_profile(&mut self, new: String) {
        let old = std::mem::replace(&mut self.config.profiles[self.profile].name, new.clone());
        if self.config.profile.eq_ignore_ascii_case(&old) {
            self.config.profile = new.clone();
        }
        for r in &mut self.config.rules {
            if r.profile.eq_ignore_ascii_case(&old) {
                r.profile = new.clone();
            }
        }
    }

    fn remove_profile(&mut self) {
        let old = self.config.profiles.remove(self.profile).name;
        self.profile = self.profile.saturating_sub(1);
        if self.config.profile.eq_ignore_ascii_case(&old) {
            let first = self.config.profiles[0].name.clone();
            self.config.set_default_profile(&first);
        }
        // Rules that only picked this profile go; others keep the rest.
        for r in &mut self.config.rules {
            if r.profile.eq_ignore_ascii_case(&old) {
                r.profile.clear();
            }
        }
        self.config
            .rules
            .retain(|r| !(r.profile.is_empty() && r.input_method.is_empty()));
        self.page = Page::Profile(Part::Overview);
    }

    pub(super) fn overview_page(&self) -> El<'_> {
        let profile = &self.config.profiles[self.profile];
        let name = profile.name.clone();
        let is_default = name.eq_ignore_ascii_case(&self.config.profile);
        let count = self.config.profiles.len();
        // Automations are one feature here; the file keeps a switch for
        // typed triggers and one for the rest.
        let automation = profile.assistant.enabled || profile.snippets.enabled;
        let conversion = profile.conversion.enabled;
        let prediction = profile.prediction.enabled;

        let name_field = self
            .input("profile.name", &name, text(), |s, name| {
                s.rename_profile(name)
            })
            .width(220);
        let default_switch = self.switch(is_default, |s, on| {
            if on {
                let name = s.config.profiles[s.profile].name.clone();
                s.config.set_default_profile(&name);
            }
        });
        self.profile_page(Part::Overview)
            .push(
                ui::section()
                    .push(ui::row(t("Name").to_string()).control(name_field))
                    .push(
                        ui::row(t("Default profile").to_string())
                            .description(
                                t("Used where no rule picks another. The other profiles follow its settings.")
                                    .to_string(),
                            )
                            .control(if is_default {
                                self.fixed_switch(true)
                            } else {
                                default_switch
                            }),
                    ),
            )
            .push(
                ui::section()
                    .title(t("Features").to_string())
                    .description(
                        t("Each feature that is on gets a page of its own in the menu.").to_string(),
                    )
                    .push(
                        self.row("assistant.enabled", t("Automation"))
                            .description(
                                t("Typed text, a shortcut, or a program starts blocks that ask AI, run commands, or type text")
                                    .to_string(),
                            )
                            .control(self.switch(automation,
                                |s, on| {
                                    let p = &mut s.config.profiles[s.profile];
                                    p.assistant.enabled = on;
                                    p.snippets.enabled = on;
                                },
                            )),
                    )
                    .push(
                        self.row("conversion.enabled", t("Auto-conversion"))
                            .description(t("Fix words typed in the wrong input mode").to_string())
                            .control(self.switch(conversion,
                                |s, on| s.config.profiles[s.profile].conversion.enabled = on,
                            )),
                    )
                    .push(
                        self.row("prediction.enabled", t("Word suggestions"))
                            .description(
                                t("After a space and a pause, the words you often type next")
                                    .to_string(),
                            )
                            .control(self.switch(prediction,
                                |s, on| s.config.profiles[s.profile].prediction.enabled = on,
                            )),
                    ),
            )
            .push(
                ui::section()
                    .title(t("This profile").to_string())
                    .description(t("Rules decide where each profile is used.").to_string())
                    .push(
                        ui::row(t("Duplicate").to_string())
                            .description(
                                t("A new profile with this one's settings").to_string(),
                            )
                            .control(ui::button(t("Duplicate")).on_press(msg(|s| s.add_profile(Some(s.profile))))),
                    )
                    .push(
                        ui::row(t("Delete profile").to_string())
                            .description(
                                t("Rules that pick it go back to the default profile").to_string(),
                            )
                            .control(ui::danger_button(t("Delete profile"))
                                    .on_press_maybe(msg_if(count > 1, |s| s.remove_profile()))),
                    ),
            )
            .into()
    }
}
