//! Local model files: the GGUF files in the models folder, downloaded by link
//! (see `download`), and how a configured model resolves to one of them.

use std::path::PathBuf;

/// Model ids that configs from before downloads went by link may still name,
/// with the file each one downloaded to.
const OLD_IDS: &[(&str, &str)] = &[
    ("gemma-4-e2b-it-q4_0", "gemma-4-E2B-it-Q4_0.gguf"),
    ("gemma-4-e2b-it-q8_0", "gemma-4-E2B-it-Q8_0.gguf"),
    ("gemma-4-e2b-it-bf16", "gemma-4-E2B-it-BF16.gguf"),
    ("gemma-4-e4b-it-q4_0", "gemma-4-E4B-it-Q4_0.gguf"),
    ("gemma-4-e4b-it-q8_0", "gemma-4-E4B-it-Q8_0.gguf"),
    ("gemma-4-e4b-it-bf16", "gemma-4-E4B-it-BF16.gguf"),
    ("gemma-4-12b-it-q4_0", "gemma-4-12B-it-Q4_0.gguf"),
    ("gemma-4-12b-it-q8_0", "gemma-4-12B-it-Q8_0.gguf"),
    ("gemma-4-26b-a4b-it-q4_0", "gemma-4-26B-A4B-it-Q4_0.gguf"),
    ("gemma-4-26b-a4b-it-q8_0", "gemma-4-26B-A4B-it-Q8_0.gguf"),
    ("gemma-4-31b-it-q4_0", "gemma-4-31B-it-Q4_0.gguf"),
    ("gemma-4-31b-it-q8_0", "gemma-4-31B-it-Q8_0.gguf"),
    (
        "gemma-4-e2b-it-abliterated-q4_k",
        "Huihui-gemma-4-E2B-it-qat-q4_0-unquantized-abliterated-Q4_K.gguf",
    ),
    (
        "gemma-4-e4b-it-abliterated-q4_k",
        "Huihui-gemma-4-E4B-it-qat-q4_0-unquantized-abliterated-Q4_K.gguf",
    ),
    (
        "gemma-4-12b-it-abliterated-q4_k",
        "Huihui-gemma-4-12B-it-qat-q4_0-unquantized-abliterated-Q4_K.gguf",
    ),
    (
        "gemma-4-26b-a4b-it-abliterated-q4_k",
        "Huihui-gemma-4-26B-A4B-it-qat-q4_0-unquantized-abliterated-Q4_K.gguf",
    ),
    (
        "gemma-4-31b-it-abliterated-q4_k",
        "Huihui-gemma-4-31B-it-qat-q4_0-unquantized-abliterated-Q4_K.gguf",
    ),
];

/// The GGUF files in the models folder, with their sizes, by name.
pub fn files() -> Vec<(PathBuf, u64)> {
    let mut files: Vec<(PathBuf, u64)> = std::fs::read_dir(prism_config::paths::models_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_str()?;
            name.to_ascii_lowercase()
                .ends_with(".gguf")
                .then(|| (path.clone(), e.metadata().map(|m| m.len()).unwrap_or(0)))
        })
        .collect();
    files.sort();
    files
}

/// Resolves a configured model to a GGUF path: a path, a file name in the
/// models folder, or an old model id.
pub fn resolve(model: &str) -> Option<PathBuf> {
    let model = model.trim();
    if model.is_empty() {
        return None;
    }
    let dir = prism_config::paths::models_dir();
    let candidates = [
        PathBuf::from(model),
        dir.join(model),
        OLD_IDS
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(model))
            .map(|(_, file)| dir.join(file))
            .unwrap_or_default(),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

pub fn human_size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else {
        format!("{:.0} MB", (bytes as f64 / 1e6).max(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_well() {
        assert_eq!(human_size(4_600_000_000), "4.6 GB");
        assert_eq!(human_size(1_185_376), "1 MB");
        assert_eq!(resolve(""), None);
    }
}
