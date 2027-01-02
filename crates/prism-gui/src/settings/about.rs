//! The version, where the files are, the debug log, and starting over.

use std::path::{Path, PathBuf};
use std::process::Command;

use prism_config::{Config, paths};
use prism_core::{Learned, TypedWords};

use super::bind::{msg, msg_if};
use super::{El, Msg, Settings};
use nokmagi as ui;
use nokmagi::i18n::{t, tf};

const REPOSITORY: &str = "https://github.com/lovebycoma/prism-type";

/// Lines of the debug log a copy takes, from the end; enough for one bug and
/// small enough to paste into an issue.
const REPORT_LINES: usize = 3000;

/// The debug log's path and its size in bytes.
pub(super) fn debug_log() -> (PathBuf, u64) {
    let log = paths::runtime_dir().join("debug.log");
    let size = std::fs::metadata(&log).map_or(0, |m| m.len());
    (log, size)
}

/// The end of the debug log with the version and desktop on top, for an
/// issue report.
fn debug_report(log: &Path) -> Result<String, String> {
    let text =
        std::fs::read_to_string(log).map_err(|e| tf("about.log_unreadable", &e.to_string()))?;
    let lines: Vec<&str> = text.lines().collect();
    let tail = &lines[lines.len().saturating_sub(REPORT_LINES)..];
    let env = |name| std::env::var(name).unwrap_or_else(|_| "?".into());
    Ok(format!(
        "Prism Type {} · {} · {}\n{}\n",
        env!("CARGO_PKG_VERSION"),
        env("XDG_CURRENT_DESKTOP"),
        env("XDG_SESSION_TYPE"),
        tail.join("\n")
    ))
}

impl Settings {
    pub(super) fn clear_debug_log(&mut self) {
        self.status = match std::fs::write(debug_log().0, "") {
            Ok(()) => t("about.log_cleared").into(),
            Err(e) => tf("about.log_not_cleared", &e.to_string()),
        };
    }

    /// Closes what was open for editing, since it names entries the
    /// settings no longer have.
    fn close_editors(&mut self) {
        self.profile = 0;
        self.selected_automation = 0;
        self.selected_model = 0;
    }

    fn reset_settings(&mut self) {
        self.replaced = true;
        self.config = Config {
            models: std::mem::take(&mut self.config.models),
            providers: self.config.providers.clone(),
            ..Config::default()
        };
        self.close_editors();
    }

    /// Deletes everything Prism Type wrote.
    fn purge(&mut self) {
        if let Some(mut s) = prism_ipc::connect_existing() {
            let _ = prism_ipc::send(&mut s, &prism_ipc::Request::Shutdown);
        }
        let mut errors = Vec::new();
        for dir in paths::owned_dirs() {
            if dir.exists()
                && let Err(e) = std::fs::remove_dir_all(&dir)
            {
                errors.push(format!("{}: {e}", dir.display()));
            }
        }
        self.status = if errors.is_empty() {
            t("about.all_data_deleted").into()
        } else {
            errors.join("; ")
        };
        self.replaced = true;
        self.config = Config::default();
        self.saved = self.config.clone();
        self.learned = Learned::default();
        self.typed = TypedWords::default();
        self.purge_confirm = false;
        self.pairs = None;
        self.recent = None;
        self.instructions = None;
        self.secrets = None;
        self.secrets_edited = false;
        self.close_editors();
    }

    fn copy_debug_log(&mut self) {
        self.status = match debug_report(&debug_log().0) {
            Ok(text) => {
                self.copy(text);
                t("about.log_copied").into()
            }
            Err(e) => e,
        };
    }

    fn open_repository(&mut self) {
        match Command::new("xdg-open").arg(REPOSITORY).spawn() {
            // Waited for, so it leaves no zombie behind.
            Ok(mut opener) => {
                std::thread::spawn(move || opener.wait());
            }
            Err(e) => self.status = tf("about.no_browser", &e.to_string()),
        }
    }

    fn troubleshooting(&self) -> ui::Section<'_, Msg> {
        let (log, size) = debug_log();
        ui::section()
            .title(t("about.troubleshooting"))
            .push(
                ui::row(t("common.debug_log"))
                    .description(tf("about.debug_log_about", &log.display().to_string()))
                    .control(self.switch(self.config.debug_log, |s, on| s.config.debug_log = on)),
            )
            .push(
                ui::row(t("about.recorded_log"))
                    .description(if size == 0 {
                        t("about.empty").to_string()
                    } else {
                        tf("about.log_size", &size.div_ceil(1024).to_string())
                    })
                    .control(ui::line(vec![
                        ui::button(t("common.copy"))
                            .on_press_maybe(msg_if(size > 0, Self::copy_debug_log))
                            .into(),
                        ui::button(t("about.clear"))
                            .on_press_maybe(msg_if(size > 0, Self::clear_debug_log))
                            .into(),
                    ])),
            )
    }

    fn start_over(&self) -> ui::Section<'_, Msg> {
        ui::section()
            .title(t("about.start_over"))
            .push(
                ui::row(t("about.reset_settings"))
                    .description(t("about.reset_settings_about"))
                    .control(
                        ui::button(t("about.reset_settings")).on_press(msg(Self::reset_settings)),
                    ),
            )
            .push(
                ui::row(t("about.remove_everything"))
                    .description(t("about.remove_everything_about"))
                    .below(ui::ends(
                        ui::checkbox(t("about.i_understand"), self.purge_confirm, |on| {
                            msg(move |s| s.purge_confirm = on)
                        }),
                        ui::danger_button(t("about.delete_all"))
                            .on_press_maybe(msg_if(self.purge_confirm, Self::purge)),
                    )),
            )
    }

    pub(super) fn about_page(&self) -> El<'_> {
        let mut files = ui::section().title(t("about.files"));
        for (label, path) in [
            ("about.settings", paths::config_file()),
            ("about.data", paths::data_dir()),
            ("common.models", paths::models_dir()),
            ("about.runtime", paths::runtime_dir()),
        ] {
            files = files.push(ui::row(t(label)).wide(ui::path_control(&path, |path| {
                msg(move |s| s.copy(path.clone()))
            })));
        }
        ui::page(format!("Prism Type {}", env!("CARGO_PKG_VERSION")))
            .subtitle(t("about.offline"))
            .push(
                ui::section().push(
                    ui::row(t("about.license"))
                        .description(REPOSITORY)
                        .control(ui::button("GitHub").on_press(msg(Self::open_repository))),
                ),
            )
            .push(files)
            .push(self.troubleshooting())
            .push(self.start_over())
            .into()
    }
}
