//! The models automations ask, the files local ones use, and the llama.cpp
//! server that runs them. Every profile shares them.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use iced::widget::{self, column, container};
use iced::{Alignment, Length};
use prism_ai::{catalog, download};
use prism_config::automation::Step;
use prism_config::{Config, Model, ModelKind, paths};

use super::bind::{msg, msg_if, text, whole};
use super::{Download, El, Settings};
use crate::i18n::{t, tf};
use crate::ui;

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
    for p in &mut config.profiles {
        let steps = p.automations.iter_mut().flat_map(|a| &mut a.steps);
        let routes = std::iter::once(&mut p.assistant.default_route).chain(steps.filter_map(
            |step| match step {
                Step::Ai { model, .. } => Some(model),
                _ => None,
            },
        ));
        for route in routes {
            if route.trim().eq_ignore_ascii_case(old) {
                *route = new.to_string();
            }
        }
    }
}

fn kind_choices() -> Vec<(ModelKind, String)> {
    ModelKind::ALL
        .into_iter()
        .map(|kind| (kind, t(kind.label()).into()))
        .collect()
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
        ui::page(t("Models"))
            .subtitle(t("The models automations ask. Every profile shares them."))
            .push(self.models_card())
            .push(self.model_files())
            .push(self.server_card())
            .push(self.service_card())
            .into()
    }

    fn models_card(&self) -> El<'_> {
        let add = self.select(t("Add"), None, kind_choices(), Self::add_model);
        let section = ui::section().title(t("Models")).trailing(add);
        match self.config.models.get(self.selected_model) {
            Some(m) => section.push(ui::split(self.model_list(), self.model_detail(m))),
            None => section.push(ui::empty(t(
                "No models yet. Add one for automations to ask.",
            ))),
        }
        .into()
    }

    fn model_list(&self) -> El<'_> {
        let items = self.config.models.iter().enumerate().map(|(i, m)| {
            ui::side_item(m.name.as_str(), t(m.kind.label()), i == self.selected_model)
                .on_press(msg(move |s| s.selected_model = i))
                .into()
        });
        widget::Column::with_children(items)
            .spacing(2)
            .width(Length::Fill)
            .into()
    }

    /// What is done to the selected model as a whole.
    fn model_actions(&self) -> El<'_> {
        let i = self.selected_model;
        let last = i + 1 >= self.config.models.len();
        let name = self.config.models[i].name.clone();
        let whole = ui::line(vec![
            ui::button(t("Try it"))
                .on_press(msg(move |s| {
                    let request = prism_ai::TaskRequest {
                        prompt: Some(TRIAL_PROMPT.into()),
                        text: "Hello!".into(),
                        route: Some(name.clone()),
                        ..Default::default()
                    };
                    s.try_out(format!("model:{name}"), request);
                }))
                .into(),
            ui::button(t("Duplicate"))
                .on_press(msg(Self::duplicate_model))
                .into(),
            ui::button(t("Remove"))
                .on_press(msg(Self::remove_model))
                .into(),
        ]);
        widget::Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(container(whole).width(Length::Fill))
            .push(ui::icon_button(
                ui::Icon::ArrowUp,
                t("Move up"),
                msg_if(i > 0, |s| s.move_model(false)),
            ))
            .push(ui::icon_button(
                ui::Icon::ArrowDown,
                t("Move down"),
                msg_if(!last, |s| s.move_model(true)),
            ))
            .into()
    }

    fn model_detail(&self, m: &Model) -> El<'_> {
        let i = self.selected_model;
        let name = self.input(
            &format!("model-{i}-name"),
            &m.name,
            text(),
            move |s, name| s.rename_model(i, name),
        );
        let kind = self.segmented(&m.kind, &kind_choices(), move |s, kind| {
            if let Some(m) = s.config.models.get_mut(i) {
                m.set_kind(kind);
            }
        });
        let form = column![ui::field(t("Name"), name), ui::field(t("Type"), kind)]
            .spacing(16)
            .width(Length::Fill);
        let form = match m.kind {
            ModelKind::Local => form.push(ui::field(
                t("File"),
                column![
                    self.local_file_picker(i, &m.model),
                    ui::note(t("Download or copy .gguf files in Model files below."))
                ]
                .spacing(6),
            )),
            ModelKind::Command => {
                let command = self
                    .input(
                        &format!("model-{i}-command"),
                        &m.command,
                        text().hint(prism_config::DEFAULT_COMMAND),
                        move |s, command| {
                            if let Some(m) = s.config.models.get_mut(i) {
                                m.command = command;
                            }
                        },
                    )
                    .font(ui::mono_font())
                    .size(13);
                form.push(ui::field(
                    t("Command"),
                    column![
                        command,
                        ui::note(t(
                            "Use an AI tool you're signed in to, such as Vibe or Claude Code with your subscription, without an API key. {prompt} is replaced by the prompt; without it, the prompt goes to the tool's input.",
                        ))
                    ]
                    .spacing(6),
                ))
            }
            ModelKind::Removed => form,
        };
        let form = form.push(self.model_actions());
        match self.trial_of(&format!("model:{}", m.name)) {
            Some(trial) => form.push(trial),
            None => form,
        }
        .into()
    }

    /// Picks a GGUF file from the models folder.
    fn local_file_picker(&self, i: usize, model: &str) -> El<'_> {
        let shown = if model.is_empty() { t("None") } else { model };
        let choices: Vec<(String, String)> = self
            .model_files
            .iter()
            .filter_map(|(path, _)| {
                let name = path.file_name()?.to_string_lossy().to_string();
                Some((name.clone(), name))
            })
            .collect();
        if choices.is_empty() {
            let none = vec![((), t("No model files yet.").to_string())];
            return self.select(shown, None, none, |_, ()| {}).into();
        }
        self.select(shown, Some(model.to_string()), choices, move |s, file| {
            if let Some(m) = s.config.models.get_mut(i) {
                m.model = file;
            }
        })
        .into()
    }

    fn add_model(&mut self, kind: ModelKind) {
        let models = &mut self.config.models;
        let name =
            prism_config::unique_name(t(kind.label()), models.iter().map(|m| m.name.as_str()));
        models.push(Model::new(kind, &name));
        self.selected_model = models.len() - 1;
    }

    fn duplicate_model(&mut self) {
        let i = self.selected_model;
        let models = &mut self.config.models;
        let Some(mut copy) = models.get(i).cloned() else {
            return;
        };
        copy.name = prism_config::unique_name(
            &tf("{} copy", &copy.name),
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
            folder = folder
                .push(ui::block().push(ui::list(tf("{} files", &rows.len().to_string()), rows)));
        }
        let link = self.input(
            "model-link",
            &self.model_link,
            text()
                .hint("https://…/model.gguf")
                .on_enter(Self::download_typed_link),
            |s, link| s.model_link = link,
        );
        let start = ui::button(t("Download")).on_press(msg(Self::download_typed_link));
        ui::section()
            .title(t("Model files"))
            .description(t(
                ".gguf files in this folder show up here, downloaded or copied in.",
            ))
            .push(folder)
            .push(
                ui::block()
                    .push(ui::label(t("Download any GGUF model")))
                    .push(
                        widget::row![link.width(Length::Fill), start]
                            .spacing(8)
                            .align_y(Alignment::Center),
                    )
                    .push(match &self.link_error {
                        Some(e) => ui::error(e.as_str()),
                        None => ui::note(t("A direct https:// link to a .gguf file.")),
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
                .trailing(ui::button(t("Keep")).on_press(msg(|s| s.confirm_delete = None)))
                .trailing(
                    ui::danger_button(t("Really delete")).on_press(msg(move |s| {
                        if let Err(e) = download::remove_file(&path) {
                            s.status = e;
                        }
                        s.confirm_delete = None;
                    })),
                )
                .into();
        }
        row.trailing(
            ui::button(t("Delete")).on_press(msg(move |s| s.confirm_delete = Some(id.clone()))),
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
                Err(_) if s.cancel => Some(t("Paused. Download it again to resume.").into()),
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
            .title(t("llama.cpp server"))
            .push(ui::row(t("Server program")).control(server))
            .push(ui::row(t("Context size")).control(context))
            .push(ui::row(t("GPU layers")).control(gpu_layers))
            .push(
                ui::row(t("Threads"))
                    .description(t("0 is automatic"))
                    .control(threads),
            )
            .push(
                ui::row(t("Unload after idle (minutes)"))
                    .description(t("0 keeps the model loaded"))
                    .control(unload),
            )
            .push(ui::row(t("Extra arguments")).control(extra))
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
            .title(t("Background service"))
            .push(
                ui::row(t("Stop the background service after idle (minutes)"))
                    .description(t("0 keeps it running"))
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
        .trailing(ui::button(t("Cancel")).on_press(msg(move |_| lock(&cancelled).cancel = true)))
        .into()
}
