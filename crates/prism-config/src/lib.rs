//! Configuration shared by the fcitx5 addon, daemon, CLI, and GUI.

pub mod paths;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use prism_core::{KoreanLayout, LatinLayout, Layouts};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub conversion: Conversion,
    pub snippets: Snippets,
    pub hotkeys: Hotkeys,
    pub ai: Ai,
    pub tasks: Tasks,
    pub providers: Providers,
    pub rewrite_presets: Vec<Preset>,
    pub custom_prompts: Vec<Preset>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Conversion {
    pub enabled: bool,
    /// `auto` follows the active fcitx5 keyboard, or a layout id such as `dvorak`.
    pub latin_layout: String,
    /// `auto` follows fcitx5-hangul, or a layout id such as `sebeolsik-390`.
    pub korean_layout: String,
    pub midword: bool,
    pub midword_min_keys: usize,
    pub convert_on_enter: bool,
    pub protect_code: bool,
    pub undo_with_language_key: bool,
    pub learn_after_reverts: u32,
    /// Program names as fcitx5 reports them, such as `firefox`.
    pub disabled_apps: Vec<String>,
    /// Keys or words that are never converted.
    pub never_convert: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Snippets {
    pub enabled: bool,
    pub prefix: String,
    pub items: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle_conversion: String,
    pub palette: String,
    pub grammar: String,
    pub fluency: String,
    pub rewrite: String,
    pub translate: String,
    pub explain: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Ai {
    /// `auto` explains in the language of the text.
    pub explanation_language: String,
    /// `auto` translates Korean to English and anything else to Korean.
    pub translate_target: String,
    /// Terms that must never be changed, such as product names.
    pub dictionary: Vec<String>,
    pub temperature: f32,
    pub max_output_tokens: u32,
    pub max_input_chars: usize,
    /// The daemon exits after this many idle minutes. 0 keeps it running.
    pub idle_exit_minutes: u64,
}

/// Provider for each task: `local`, `openai`, `anthropic`, `mistral`, `gemini`,
/// optionally followed by `:model` to override the provider's model.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Tasks {
    pub grammar: String,
    pub fluency: String,
    pub rewrite: String,
    pub translate: String,
    pub explain: String,
    pub custom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Providers {
    pub local: Local,
    pub openai: Cloud,
    pub anthropic: Cloud,
    pub mistral: Cloud,
    pub gemini: Cloud,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Local {
    /// A catalog id (see `prism-type model list`) or a path to a GGUF file.
    pub model: String,
    /// The llama.cpp server binary.
    pub server: String,
    pub context: u32,
    pub gpu_layers: i32,
    pub threads: u32,
    pub unload_after_minutes: u64,
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Cloud {
    pub api_key: String,
    pub api_key_env: String,
    pub base_url: String,
    pub model: String,
    /// Merged into every request body, e.g. `{ reasoning_effort = "low" }`.
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Preset {
    pub name: String,
    pub instruction: String,
}

impl Default for Conversion {
    fn default() -> Self {
        Conversion {
            enabled: true,
            latin_layout: "auto".into(),
            korean_layout: "auto".into(),
            midword: true,
            midword_min_keys: 3,
            convert_on_enter: true,
            protect_code: true,
            undo_with_language_key: true,
            learn_after_reverts: 3,
            disabled_apps: Vec::new(),
            never_convert: Vec::new(),
        }
    }
}

impl Default for Snippets {
    fn default() -> Self {
        Snippets {
            enabled: true,
            prefix: ";".into(),
            items: BTreeMap::new(),
        }
    }
}

impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys {
            toggle_conversion: "Control+Alt+w".into(),
            palette: "Control+Alt+space".into(),
            grammar: "Control+Alt+g".into(),
            fluency: "Control+Alt+f".into(),
            rewrite: "Control+Alt+r".into(),
            translate: "Control+Alt+n".into(),
            explain: "Control+Alt+e".into(),
        }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Ai {
            explanation_language: "auto".into(),
            translate_target: "auto".into(),
            dictionary: Vec::new(),
            temperature: 0.2,
            max_output_tokens: 2048,
            max_input_chars: 12_000,
            idle_exit_minutes: 30,
        }
    }
}

impl Default for Tasks {
    fn default() -> Self {
        let local = || "local".to_string();
        Tasks {
            grammar: local(),
            fluency: local(),
            rewrite: local(),
            translate: local(),
            explain: local(),
            custom: local(),
        }
    }
}

impl Default for Providers {
    fn default() -> Self {
        let cloud = |env: &str, url: &str, model: &str, extra: Value| Cloud {
            api_key: String::new(),
            api_key_env: env.into(),
            base_url: url.into(),
            model: model.into(),
            extra: extra.as_object().cloned().unwrap_or_default(),
        };
        Providers {
            local: Local::default(),
            openai: cloud(
                "OPENAI_API_KEY",
                "https://api.openai.com/v1",
                "gpt-5-mini",
                serde_json::json!({ "reasoning_effort": "low" }),
            ),
            anthropic: cloud(
                "ANTHROPIC_API_KEY",
                "https://api.anthropic.com/v1",
                "claude-haiku-5-5",
                Value::Null,
            ),
            mistral: cloud(
                "MISTRAL_API_KEY",
                "https://api.mistral.ai/v1",
                "mistral-small-latest",
                Value::Null,
            ),
            gemini: cloud(
                "GEMINI_API_KEY",
                "https://generativelanguage.googleapis.com/v1beta",
                "gemini-2.5-flash",
                serde_json::json!({ "generationConfig": { "thinkingConfig": { "thinkingBudget": 0 } } }),
            ),
        }
    }
}

impl Default for Local {
    fn default() -> Self {
        Local {
            model: "gemma-4-e4b-it-q4_0".into(),
            server: "llama-server".into(),
            context: 8192,
            gpu_layers: 99,
            threads: 0,
            unload_after_minutes: 10,
            extra_args: vec!["--reasoning-budget".into(), "0".into()],
        }
    }
}

impl Default for Cloud {
    fn default() -> Self {
        Cloud {
            api_key: String::new(),
            api_key_env: String::new(),
            base_url: String::new(),
            model: String::new(),
            extra: Map::new(),
        }
    }
}

fn preset(name: &str, instruction: &str) -> Preset {
    Preset {
        name: name.into(),
        instruction: instruction.into(),
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            conversion: Conversion::default(),
            snippets: Snippets::default(),
            hotkeys: Hotkeys::default(),
            ai: Ai::default(),
            tasks: Tasks::default(),
            providers: Providers::default(),
            rewrite_presets: vec![
                preset("Formal", "Rewrite in a formal, polite tone."),
                preset("Casual", "Rewrite in a relaxed, casual tone."),
                preset(
                    "Concise",
                    "Rewrite to be shorter and to the point. Keep every key fact.",
                ),
                preset("Friendly", "Rewrite in a warm, friendly tone."),
                preset(
                    "Professional",
                    "Rewrite in a clear, confident, professional tone.",
                ),
                preset("Simple", "Rewrite with simple words and short sentences."),
            ],
            custom_prompts: vec![
                preset(
                    "Summarize",
                    "Summarize the text in a few sentences, in the same language.",
                ),
                preset(
                    "Bullet points",
                    "Turn the text into a concise bullet list, in the same language.",
                ),
            ],
        }
    }
}

pub const PROVIDERS: [&str; 5] = ["local", "openai", "anthropic", "mistral", "gemini"];
pub const TASKS: [&str; 6] = [
    "grammar",
    "fluency",
    "rewrite",
    "translate",
    "explain",
    "custom",
];

impl Cloud {
    pub fn key(&self) -> Option<String> {
        if !self.api_key.trim().is_empty() {
            return Some(self.api_key.trim().to_string());
        }
        if self.api_key_env.is_empty() {
            return None;
        }
        std::env::var(&self.api_key_env)
            .ok()
            .filter(|k| !k.trim().is_empty())
    }
}

impl Providers {
    pub fn cloud(&self, name: &str) -> Option<&Cloud> {
        match name {
            "openai" => Some(&self.openai),
            "anthropic" => Some(&self.anthropic),
            "mistral" => Some(&self.mistral),
            "gemini" => Some(&self.gemini),
            _ => None,
        }
    }

    pub fn cloud_mut(&mut self, name: &str) -> Option<&mut Cloud> {
        match name {
            "openai" => Some(&mut self.openai),
            "anthropic" => Some(&mut self.anthropic),
            "mistral" => Some(&mut self.mistral),
            "gemini" => Some(&mut self.gemini),
            _ => None,
        }
    }
}

impl Tasks {
    pub fn get(&self, task: &str) -> &str {
        match task {
            "grammar" => &self.grammar,
            "fluency" => &self.fluency,
            "rewrite" => &self.rewrite,
            "translate" => &self.translate,
            "explain" => &self.explain,
            _ => &self.custom,
        }
    }

    pub fn get_mut(&mut self, task: &str) -> &mut String {
        match task {
            "grammar" => &mut self.grammar,
            "fluency" => &mut self.fluency,
            "rewrite" => &mut self.rewrite,
            "translate" => &mut self.translate,
            "explain" => &mut self.explain,
            _ => &mut self.custom,
        }
    }

    /// Splits a task route into provider and optional model override.
    pub fn route(&self, task: &str) -> (String, Option<String>) {
        let value = self.get(task).trim();
        match value.split_once(':') {
            Some((p, m)) if !m.trim().is_empty() => {
                (p.trim().to_string(), Some(m.trim().to_string()))
            }
            _ => (value.trim_end_matches(':').to_string(), None),
        }
    }
}

impl Config {
    /// Loads the user config. A missing file yields defaults.
    pub fn load() -> Result<Config, String> {
        Self::load_from(&paths::config_file())
    }

    pub fn load_from(path: &Path) -> Result<Config, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Loads the config, falling back to defaults on errors.
    pub fn load_or_default() -> Config {
        Self::load().unwrap_or_default()
    }

    /// Writes the config atomically, readable only by the user because it may hold API keys.
    pub fn save(&self) -> Result<(), String> {
        let path = paths::config_file();
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_private(&path, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Builds engine settings. `auto` layouts fall back to `detected`.
    pub fn core_settings(&self, detected: Layouts) -> prism_core::Settings {
        let c = &self.conversion;
        let layouts = Layouts {
            latin: LatinLayout::from_id(&c.latin_layout).unwrap_or(detected.latin),
            korean: KoreanLayout::from_id(&c.korean_layout).unwrap_or(detected.korean),
        };
        prism_core::Settings {
            enabled: c.enabled,
            layouts,
            midword: c.midword,
            midword_min_keys: c.midword_min_keys.max(2),
            convert_on_enter: c.convert_on_enter,
            protect_code: c.protect_code,
            learn_after_reverts: c.learn_after_reverts.max(1),
            never_convert: c.never_convert.iter().cloned().collect(),
            snippet_prefix: if self.snippets.enabled {
                self.snippets.prefix.chars().next()
            } else {
                None
            },
            snippets: if self.snippets.enabled {
                self.snippets.items.clone().into_iter().collect()
            } else {
                Default::default()
            },
        }
    }
}

/// Reads the Korean layout from fcitx5-hangul's config. Read only.
pub fn fcitx_hangul_layout() -> KoreanLayout {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            paths::config_dir()
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default()
        });
    std::fs::read_to_string(base.join("fcitx5/conf/hangul.conf"))
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|l| l.trim().strip_prefix("Keyboard=").map(str::to_string))
        })
        .and_then(|name| KoreanLayout::from_fcitx(&name))
        .unwrap_or_default()
}

/// Writes a file atomically with mode 0600.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trips_through_toml() {
        let config = Config::default();
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(config, back);
    }

    #[test]
    fn partial_files_use_defaults() {
        let config: Config = toml::from_str("[tasks]\ngrammar = \"openai:gpt-5\"\n").unwrap();
        assert_eq!(
            config.tasks.route("grammar"),
            ("openai".into(), Some("gpt-5".into()))
        );
        assert_eq!(config.tasks.route("rewrite"), ("local".into(), None));
        assert!(config.conversion.enabled);
    }
}
