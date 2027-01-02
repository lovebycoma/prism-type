//! The models automations ask, the files local ones use, and the llama.cpp
//! server that runs them. Every profile shares them.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use iced::widget::{self, column, container};
use iced::{Alignment, Length};
use prism_ai::{catalog, download};
use prism_config::automation::Step;
use prism_config::{Config, Model, paths};

use super::bind::{msg, text, whole};
use super::{Download, El, Settings};
use nokmagi as ui;
use nokmagi::i18n::{t, tf};

/// What a model is asked when it is tried.
const TRIAL_PROMPT: &str = "Reply to this greeting in one short sentence.\n\n{text}";

/// What a lock holds, also after a thread that held it panicked.
fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Blocks follow their model's new name, and fall back to the default
/// (`new` is empty) when it is removed.
fn retarget(config: &mut Config, old: &str, new: &str) {
    let old = old.trim();
    if old.is_empty() {
        return;
    }
    let defaults = config
        .profiles
        .iter_mut()
        .map(|p| &mut p.assistant.default_route);
    let steps = config.automations.iter_mut().flat_map(|a| &mut a.steps);
    let routes = defaults.chain(steps.filter_map(|step| match step {
        Step::Ai { model, .. } => Some(model),
        _ => None,
    }));
    for route in routes {
        if route.trim().eq_ignore_ascii_case(old) {
            *route = new.to_string();
        }
    }
}

impl Settings {
    /// Drops the downloads that are done and reads the models folder.
    pub(super) fn models_refresh(&mut self) {
        self.downloads.retain(|(_, state)| {
            let d = lock(state);
            !d.finished || d.error.is_some()
        });
        self.model_files = catalog::files();
        self.selected_model = self
            .selected_model
            .min(self.config.models.len().saturating_sub(1));
    }

    pub(super) fn models_page(&self) -> El<'_> {
        ui::page(t("common.models"))
            .subtitle(t("models.about"))
            .push(self.models_card())
            .push(self.model_files())
            .push(self.ai_section())
            .push(self.generation_section())
            .push(self.server_card())
            .push(self.service_card())
            .into()
    }

    fn models_card(&self) -> El<'_> {
        let add = ui::button(t("common.add")).on_press(msg(Self::add_model));
        let section = ui::section().title(t("common.models")).trailing(add);
        match self.config.models.get(self.selected_model) {
            Some(m) => section.push(ui::split(self.model_list(), self.model_detail(m))),
            None => section.push(ui::empty(t("models.no_models"))),
        }
        .into()
    }

    fn model_list(&self) -> El<'_> {
        let items = self.config.models.iter().enumerate().map(|(i, m)| {
            ui::side_item(m.name.as_str(), "", i == self.selected_model)
                .on_press(msg(move |s| s.selected_model = i))
                .into()
        });
        widget::Column::with_children(items)
            .spacing(ui::GAP_LIST)
            .width(Length::Fill)
            .into()
    }

    /// Asks the selected model something, to see that it answers.
    fn model_actions(&self) -> El<'_> {
        let name = self.config.models[self.selected_model].name.clone();
        ui::button(t("models.try"))
            .on_press(msg(move |s| {
                let request = prism_ai::TaskRequest {
                    prompt: Some(TRIAL_PROMPT.into()),
                    text: "Hello!".into(),
                    route: Some(name.clone()),
                    ..Default::default()
                };
                s.try_out(format!("model:{name}"), request);
            }))
            .into()
    }

    /// What else is done to the selected model as a whole.
    fn model_more(&self) -> El<'_> {
        let i = self.selected_model;
        let mut choices = vec![(0, t("common.duplicate").to_string())];
        if i > 0 {
            choices.push((1, t("models.move_up").to_string()));
        }
        if i + 1 < self.config.models.len() {
            choices.push((2, t("models.move_down").to_string()));
        }
        choices.push((3, t("common.remove").to_string()));
        ui::more(choices, |what| match what {
            0 => msg(Self::duplicate_model),
            1 => msg(|s| s.move_model(false)),
            2 => msg(|s| s.move_model(true)),
            _ => msg(Self::remove_model),
        })
    }

    fn model_detail(&self, m: &Model) -> El<'_> {
        let i = self.selected_model;
        let name = self.input(
            &format!("model-{i}-name"),
            &m.name,
            text(),
            move |s, name| s.rename_model(i, name),
        );
        let file = ui::field(
            t("models.file"),
            column![
                self.local_file_picker(i, &m.model),
                ui::note(t("models.file_about"))
            ]
            .spacing(ui::GAP_CLOSE),
        );
        let name = widget::Row::new()
            .spacing(ui::GAP_PART)
            .align_y(Alignment::Center)
            .push(name.width(Length::Fill))
            .push(self.model_more());
        let form = column![ui::field(t("common.name"), name), file]
            .spacing(ui::GAP_GROUP)
            .width(Length::Fill);
        let form = form.push(self.model_actions());
        match self.trial_of(&format!("model:{}", m.name)) {
            Some(trial) => form.push(trial),
            None => form,
        }
        .into()
    }

    /// Picks a GGUF file from the models folder.
    fn local_file_picker(&self, i: usize, model: &str) -> El<'_> {
        let shown = if model.is_empty() {
            t("models.none")
        } else {
            model
        };
        let choices: Vec<(String, String)> = self
            .model_files
            .iter()
            .filter_map(|(path, _)| {
                let name = path.file_name()?.to_string_lossy().to_string();
                Some((name.clone(), name))
            })
            .collect();
        if choices.is_empty() {
            let none = vec![((), t("models.no_files").to_string())];
            return self.select(shown, None, none, |_, ()| {}).into();
        }
        self.select(shown, Some(model.to_string()), choices, move |s, file| {
            if let Some(m) = s.config.models.get_mut(i) {
                m.model = file;
            }
        })
        .into()
    }

    /// Adds a model for the first file no model uses yet.
    fn add_model(&mut self) {
        let models = &mut self.config.models;
        let files = self
            .model_files
            .iter()
            .filter_map(|(path, _)| Some(path.file_name()?.to_string_lossy().to_string()));
        let mut free = files.filter(|file| !models.iter().any(|m| m.model == *file));
        let mut model = Model::new(&free.next().unwrap_or_default());
        model.name = prism_config::unique_name(&model.name, models.iter().map(|m| m.name.as_str()));
        models.push(model);
        self.selected_model = models.len() - 1;
    }

    fn duplicate_model(&mut self) {
        let i = self.selected_model;
        let models = &mut self.config.models;
        let Some(mut copy) = models.get(i).cloned() else {
            return;
        };
        copy.name = prism_config::unique_name(
            &tf("common.copy_of", &copy.name),
            models.iter().map(|m| m.name.as_str()),
        );
        models.insert(i + 1, copy);
        self.selected_model = i + 1;
    }

    fn remove_model(&mut self) {
        let i = self.selected_model;
        if i < self.config.models.len() {
            let old = self.config.models.remove(i).name;
            self.selected_model = i.saturating_sub(1);
            retarget(&mut self.config, &old, "");
        }
    }

    fn move_model(&mut self, down: bool) {
        let i = self.selected_model;
        let to = if down { i + 1 } else { i.wrapping_sub(1) };
        if i.max(to) < self.config.models.len() {
            self.config.models.swap(i, to);
            self.selected_model = to;
        }
    }

    fn rename_model(&mut self, i: usize, name: String) {
        let Some(m) = self.config.models.get_mut(i) else {
            return;
        };
        if m.name != name {
            let old = std::mem::replace(&mut m.name, name.clone());
            retarget(&mut self.config, &old, &name);
        }
    }

    /// Downloaded model files, and a field to download another by link.
    fn model_files(&self) -> El<'_> {
        let mut rows: Vec<El<'_>> = self
            .model_files
            .iter()
            .map(|(path, bytes)| self.file_row(path.clone(), *bytes))
            .collect();
        rows.extend(
            self.downloads
                .iter()
                .map(|(file, state)| download_row(file, state)),
        );
        let mut folder = column![ui::block().push(ui::path(&paths::models_dir(), |path| {
            msg(move |s| s.copy(path.clone()))
        }))];
        if !rows.is_empty() {
            folder = folder.push(ui::block().push(ui::list(
                tf("models.file_count", &rows.len().to_string()),
                rows,
            )));
        }
        let link = self.input(
            "model-link",
            &self.model_link,
            text()
                .hint("https://…/model.gguf")
                .on_enter(Self::download_typed_link),
            |s, link| s.model_link = link,
        );
        let start = ui::button(t("models.download")).on_press(msg(Self::download_typed_link));
        ui::section()
            .title(t("models.model_files"))
            .description(t("models.model_files_about"))
            .push(folder)
            .push(
                ui::block()
                    .push(ui::label(t("models.download_link")))
                    .push(
                        widget::row![link.width(Length::Fill), start]
                            .spacing(ui::GAP)
                            .align_y(Alignment::Center),
                    )
                    .push(match &self.link_error {
                        Some(e) => ui::error(e.as_str()),
                        None => ui::note(t("models.download_link_hint")),
                    }),
            )
            .into()
    }

    /// A model file, deleted with a second click.
    fn file_row<'a>(&self, path: PathBuf, bytes: u64) -> El<'a> {
        let id = path.to_string_lossy().to_string();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let row = ui::list_row(name).detail(catalog::human_size(bytes));
        if self.confirm_delete.as_ref() == Some(&id) {
            return row
                .trailing(
                    ui::small(ui::button(t("common.keep")))
                        .on_press(msg(|s| s.confirm_delete = None)),
                )
                .trailing(
                    ui::small(ui::danger_button(t("models.really_delete"))).on_press(msg(
                        move |s| {
                            if let Err(e) = download::remove_file(&path) {
                                s.status = e;
                            }
                            s.confirm_delete = None;
                        },
                    )),
                )
                .into();
        }
        row.trailing(
            ui::small(ui::button(t("models.delete")))
                .on_press(msg(move |s| s.confirm_delete = Some(id.clone()))),
        )
        .into()
    }

    fn download_typed_link(&mut self) {
        match download::Link::parse(&self.model_link) {
            Ok(link) => {
                self.link_error = None;
                self.model_link.clear();
                self.start_link_download(link);
            }
            Err(e) => self.link_error = Some(e),
        }
    }

    fn start_link_download(&mut self, link: download::Link) {
        self.downloads.retain(|(file, _)| *file != link.file);
        let state = Arc::new(Mutex::new(Download::default()));
        self.downloads.push((link.file.clone(), Arc::clone(&state)));
        std::thread::spawn(move || {
            let result = download::download_link(&link, |done, total| {
                let mut s = lock(&state);
                s.done = done;
                s.total = total;
                !s.cancel
            });
            let mut s = lock(&state);
            s.finished = true;
            s.error = match result {
                Err(_) if s.cancel => Some(t("models.paused").into()),
                other => other.err(),
            };
        });
    }

    fn server_card(&self) -> El<'_> {
        let local = &self.config.providers.local;
        let server = self
            .input("local-server", &local.server, text(), |s, server| {
                s.config.providers.local.server = server
            })
            .width(240);
        let context = self.number(
            "local-context",
            local.context as f64,
            whole(512, 131072).step(256.0),
            |s, v| s.config.providers.local.context = v as _,
        );
        let gpu_layers = self.number(
            "local-gpu-layers",
            local.gpu_layers as f64,
            whole(0, 999),
            |s, v| s.config.providers.local.gpu_layers = v as _,
        );
        let threads = self.number(
            "local-threads",
            local.threads as f64,
            whole(0, 256),
            |s, v| s.config.providers.local.threads = v as _,
        );
        let unload = self.number(
            "local-unload",
            local.unload_after_minutes as f64,
            whole(0, 1440),
            |s, v| s.config.providers.local.unload_after_minutes = v as _,
        );
        let extra = self
            .input(
                "local-extra-args",
                &local.extra_args.join(" "),
                text(),
                |s, args| {
                    s.config.providers.local.extra_args =
                        args.split_whitespace().map(str::to_string).collect();
                },
            )
            .width(240);
        ui::section()
            .title(t("models.llama_cpp_server"))
            .push(ui::row(t("models.server_program")).control(server))
            .push(ui::row(t("models.context_size")).control(context))
            .push(ui::row(t("models.gpu_layers")).control(gpu_layers))
            .push(
                ui::row(t("models.threads"))
                    .description(t("models.threads_about"))
                    .control(threads),
            )
            .push(
                ui::row(t("models.unload_after"))
                    .description(t("models.unload_after_about"))
                    .control(unload),
            )
            .push(ui::row(t("models.extra_arguments")).control(extra))
            .into()
    }

    fn service_card(&self) -> El<'_> {
        let idle = self.number(
            "idle-exit",
            self.config.idle_exit_minutes as f64,
            whole(0, 1440),
            |s, v| s.config.idle_exit_minutes = v as _,
        );
        ui::section()
            .title(t("models.background_service"))
            .push(
                ui::row(t("models.stop_service_after"))
                    .description(t("models.stop_service_after_about"))
                    .control(idle),
            )
            .into()
    }
}

/// A download in progress, or why it stopped.
fn download_row<'a>(file: &str, state: &Arc<Mutex<Download>>) -> El<'a> {
    let s = lock(state);
    if let Some(e) = &s.error {
        return ui::block()
            .push(ui::label(file.to_string()))
            .push(ui::error(e.clone()))
            .into();
    }
    let amount = if s.total > 0 {
        format!(
            "{} / {}",
            catalog::human_size(s.done),
            catalog::human_size(s.total)
        )
    } else {
        catalog::human_size(s.done)
    };
    let cancelled = Arc::clone(state);
    ui::list_row(file)
        .detail(amount)
        .trailing(container(ui::progress(s.done as f32 / s.total.max(1) as f32)).width(96))
        .trailing(
            ui::small(ui::button(t("models.cancel")))
                .on_press(msg(move |_| lock(&cancelled).cancel = true)),
        )
        .into()
}
