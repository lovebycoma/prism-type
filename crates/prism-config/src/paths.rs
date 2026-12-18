//! Every file Prism Type writes lives under one of these directories, so
//! `prism-type purge` can remove all of them.

use std::path::PathBuf;

pub const APP: &str = "prism-type";

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}

pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join(APP)
}

pub fn data_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join(APP)
}

/// Source and build files that `install.sh` fetches when run from the internet.
pub fn cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache").join(APP)
}

pub fn runtime_dir() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => dir.join(APP),
        _ => std::env::temp_dir().join(format!("{APP}-{}", user_tag())),
    }
}

fn user_tag() -> String {
    std::env::var("UID")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "user".into())
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

/// Values commands get as environment variables (tokens, webhook
/// addresses), so they stay out of `config.toml`.
pub fn secrets_file() -> PathBuf {
    config_dir().join("secrets.env")
}

pub fn learned_file() -> PathBuf {
    data_dir().join("learned.tsv")
}

/// Words in no dictionary that were typed and kept, with counts.
pub fn typed_words_file() -> PathBuf {
    data_dir().join("typed.tsv")
}

/// Word pairs learned for next-word suggestions, with counts.
pub fn word_pairs_file() -> PathBuf {
    data_dir().join("pairs.tsv")
}

/// The programs and fields typed in lately, until logout.
pub fn recent_fields_file() -> PathBuf {
    runtime_dir().join("recent.tsv")
}

pub fn instructions_file() -> PathBuf {
    runtime_dir().join("instructions.txt")
}

pub fn models_dir() -> PathBuf {
    data_dir().join("models")
}

pub fn socket_path() -> PathBuf {
    runtime_dir().join("daemon.sock")
}

/// All directories owned by Prism Type, for purging.
pub fn owned_dirs() -> Vec<PathBuf> {
    vec![config_dir(), data_dir(), cache_dir(), runtime_dir()]
}
