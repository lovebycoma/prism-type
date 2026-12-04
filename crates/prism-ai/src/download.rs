//! Resumable downloads of GGUF model files by link. This is the only network
//! access the local pipeline ever makes, and only when the user asks for it.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::Result;

/// A model file someone links to: an `https://` address of a GGUF file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    /// The name it is saved under in the models folder.
    pub file: String,
}

impl Link {
    pub fn parse(input: &str) -> Result<Link> {
        let url = input.trim().to_string();
        if !url.starts_with("https://") {
            return Err("Paste an https:// link to a .gguf file".into());
        }
        let file = url
            .split(['?', '#'])
            .next()
            .and_then(|u| u.rsplit('/').next())
            .unwrap_or("")
            .to_string();
        let safe = !file.is_empty()
            && !file.starts_with('.')
            && file
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c));
        if !safe || !file.to_ascii_lowercase().ends_with(".gguf") {
            return Err("llama.cpp needs a .gguf file; the link must end in one".into());
        }
        Ok(Link { url, file })
    }

    pub fn path(&self) -> PathBuf {
        prism_config::paths::models_dir().join(&self.file)
    }
}

/// Downloads a linked model file, calling `progress(done, total)`; `total`
/// is 0 when the server doesn't say. Return `false` from `progress` to stop;
/// the partial file is kept, and the next download resumes it.
pub fn download_link(link: &Link, progress: impl FnMut(u64, u64) -> bool) -> Result<()> {
    if link.path().is_file() {
        return Ok(());
    }
    fetch(&link.url, &link.path(), None, progress)
}

/// Downloads `url` to `dest` through a `.part` file. `expected` is the size
/// when known; otherwise the server's length is checked.
fn fetch(
    url: &str,
    dest: &Path,
    expected: Option<u64>,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<()> {
    let dir = dest.parent().ok_or("invalid model path")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let partial = dest.with_extension("gguf.part");
    let mut done = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent("prism-type")
        .build()
        .into();
    let mut request = agent.get(url);
    if done > 0 {
        request = request.header("Range", format!("bytes={done}-"));
    }
    let response = request.call().map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let append = match status {
        206 => true,
        200 => {
            done = 0;
            false
        }
        416 => true,
        _ => return Err(format!("download failed: HTTP {status}")),
    };
    // The full size: known, from Content-Range on a resume, or Content-Length.
    let total = expected.or_else(|| match status {
        206 => header("content-range")?.rsplit('/').next()?.parse().ok(),
        200 => header("content-length")?.parse().ok(),
        _ => None,
    });
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(&partial)
        .map_err(|e| e.to_string())?;
    let mut reader = response.into_body().into_reader();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if !progress(done, total.unwrap_or(0)) {
            return Err("cancelled".into());
        }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
    if let Some(total) = total
        && size != total
    {
        return Err(format!("incomplete download: {size} of {total} bytes"));
    }
    std::fs::rename(&partial, dest).map_err(|e| e.to_string())
}

/// Deletes a model file from the models folder and any partial download.
pub fn remove_file(path: &Path) -> Result<()> {
    for p in [path.to_path_buf(), path.with_extension("gguf.part")] {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_links() {
        let l = |s: &str| Link::parse(s).map(|l| (l.url, l.file));
        assert_eq!(
            l("https://example.com/models/m.Q4.gguf?download=1"),
            Ok((
                "https://example.com/models/m.Q4.gguf?download=1".into(),
                "m.Q4.gguf".into()
            ))
        );
        assert!(l("owner/repo/m.gguf").is_err());
        assert!(l("http://example.com/m.gguf").is_err());
        assert!(l("https://example.com/model.bin").is_err());
        assert!(l("https://example.com/../x.gguf/..").is_err());
    }
}
