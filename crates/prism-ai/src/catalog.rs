//! Local models known to work with llama.cpp. Files come from the ggml-org
//! Gemma 4 GGUF repositories on Hugging Face. Uncensored variants are
//! huihui-ai's abliterated Gemma 4 builds, which remove refusals.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy)]
pub struct Model {
    pub id: &'static str,
    pub label: &'static str,
    pub repo: &'static str,
    pub file: &'static str,
    pub bytes: u64,
    /// Refusals removed (abliterated). Shown only when the user asks for them.
    pub uncensored: bool,
}

macro_rules! gemma {
    ($id:literal, $label:literal, $repo:literal, $file:literal, $bytes:literal) => {
        Model {
            id: $id,
            label: $label,
            repo: $repo,
            file: $file,
            bytes: $bytes,
            uncensored: false,
        }
    };
}

macro_rules! abliterated {
    ($id:literal, $label:literal, $size:literal, $bytes:literal) => {
        Model {
            id: $id,
            label: $label,
            repo: concat!(
                "huihui-ai/Huihui-gemma-4-",
                $size,
                "-it-qat-q4_0-unquantized-abliterated-GGUF"
            ),
            file: concat!(
                "Huihui-gemma-4-",
                $size,
                "-it-qat-q4_0-unquantized-abliterated-Q4_K.gguf"
            ),
            bytes: $bytes,
            uncensored: true,
        }
    };
}

pub const MODELS: &[Model] = &[
    gemma!(
        "gemma-4-e2b-it-q4_0",
        "Gemma 4 E2B · Q4_0 · fastest",
        "ggml-org/gemma-4-E2B-it-GGUF",
        "gemma-4-E2B-it-Q4_0.gguf",
        2_841_481_184
    ),
    gemma!(
        "gemma-4-e2b-it-q8_0",
        "Gemma 4 E2B · Q8_0",
        "ggml-org/gemma-4-E2B-it-GGUF",
        "gemma-4-E2B-it-Q8_0.gguf",
        4_967_491_520
    ),
    gemma!(
        "gemma-4-e2b-it-bf16",
        "Gemma 4 E2B · BF16",
        "ggml-org/gemma-4-E2B-it-GGUF",
        "gemma-4-E2B-it-BF16.gguf",
        9_311_299_520
    ),
    gemma!(
        "gemma-4-e4b-it-q4_0",
        "Gemma 4 E4B · Q4_0 · recommended",
        "ggml-org/gemma-4-E4B-it-GGUF",
        "gemma-4-E4B-it-Q4_0.gguf",
        4_590_807_392
    ),
    gemma!(
        "gemma-4-e4b-it-q8_0",
        "Gemma 4 E4B · Q8_0",
        "ggml-org/gemma-4-E4B-it-GGUF",
        "gemma-4-E4B-it-Q8_0.gguf",
        8_031_237_344
    ),
    gemma!(
        "gemma-4-e4b-it-bf16",
        "Gemma 4 E4B · BF16",
        "ggml-org/gemma-4-E4B-it-GGUF",
        "gemma-4-E4B-it-BF16.gguf",
        15_053_092_064
    ),
    gemma!(
        "gemma-4-12b-it-q4_0",
        "Gemma 4 12B · Q4_0",
        "ggml-org/gemma-4-12B-it-GGUF",
        "gemma-4-12B-it-Q4_0.gguf",
        7_219_673_216
    ),
    gemma!(
        "gemma-4-12b-it-q8_0",
        "Gemma 4 12B · Q8_0",
        "ggml-org/gemma-4-12B-it-GGUF",
        "gemma-4-12B-it-Q8_0.gguf",
        12_669_641_920
    ),
    gemma!(
        "gemma-4-26b-a4b-it-q4_0",
        "Gemma 4 26B A4B (MoE) · Q4_0",
        "ggml-org/gemma-4-26B-A4B-it-GGUF",
        "gemma-4-26B-A4B-it-Q4_0.gguf",
        14_618_145_824
    ),
    gemma!(
        "gemma-4-26b-a4b-it-q8_0",
        "Gemma 4 26B A4B (MoE) · Q8_0",
        "ggml-org/gemma-4-26B-A4B-it-GGUF",
        "gemma-4-26B-A4B-it-Q8_0.gguf",
        26_859_860_992
    ),
    gemma!(
        "gemma-4-31b-it-q4_0",
        "Gemma 4 31B · Q4_0",
        "ggml-org/gemma-4-31B-it-GGUF",
        "gemma-4-31B-it-Q4_0.gguf",
        17_992_313_088
    ),
    gemma!(
        "gemma-4-31b-it-q8_0",
        "Gemma 4 31B · Q8_0",
        "ggml-org/gemma-4-31B-it-GGUF",
        "gemma-4-31B-it-Q8_0.gguf",
        32_635_676_896
    ),
    abliterated!(
        "gemma-4-e2b-it-abliterated-q4_k",
        "Gemma 4 E2B · uncensored · Q4_K",
        "E2B",
        3_416_118_240
    ),
    abliterated!(
        "gemma-4-e4b-it-abliterated-q4_k",
        "Gemma 4 E4B · uncensored · Q4_K",
        "E4B",
        5_302_272_352
    ),
    abliterated!(
        "gemma-4-12b-it-abliterated-q4_k",
        "Gemma 4 12B · uncensored · Q4_K",
        "12B",
        7_381_382_240
    ),
    abliterated!(
        "gemma-4-26b-a4b-it-abliterated-q4_k",
        "Gemma 4 26B A4B (MoE) · uncensored · Q4_K",
        "26B-A4B",
        16_796_015_648
    ),
    abliterated!(
        "gemma-4-31b-it-abliterated-q4_k",
        "Gemma 4 31B · uncensored · Q4_K",
        "31B",
        18_687_062_272
    ),
];

pub fn find(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id.eq_ignore_ascii_case(id))
}

impl Model {
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/main/{}",
            self.repo, self.file
        )
    }

    pub fn path(&self) -> PathBuf {
        prism_config::paths::models_dir().join(self.file)
    }

    pub fn is_installed(&self) -> bool {
        std::fs::metadata(self.path()).is_ok_and(|m| m.len() == self.bytes)
    }

    /// Bytes of an interrupted download that can be resumed.
    pub fn partial_bytes(&self) -> u64 {
        std::fs::metadata(self.path().with_extension("gguf.part"))
            .map(|m| m.len())
            .unwrap_or(0)
    }
}

/// Resolves a configured model (catalog id or file path) to a GGUF path.
pub fn resolve(model: &str) -> Option<PathBuf> {
    if let Some(entry) = find(model) {
        return Some(entry.path());
    }
    let path = PathBuf::from(model);
    path.is_file().then_some(path)
}

pub fn human_size(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_files_are_unique() {
        for (i, a) in MODELS.iter().enumerate() {
            for b in &MODELS[i + 1..] {
                assert_ne!(a.id, b.id);
                assert_ne!(a.file, b.file);
            }
        }
        let m = find("gemma-4-e4b-it-abliterated-q4_k").unwrap();
        assert!(m.uncensored);
        assert!(m.url().ends_with("abliterated-Q4_K.gguf"));
    }
}
