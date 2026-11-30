//! Resumable model downloads. This is the only network access the local
//! pipeline ever makes, and only when the user asks for it.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::time::Duration;

use crate::Result;
use crate::catalog::Model;

/// Downloads `model`, calling `progress(done, total)`. Return `false` from
/// `progress` to cancel; the partial file is kept for resuming.
pub fn download(model: &Model, mut progress: impl FnMut(u64, u64) -> bool) -> Result<()> {
    let dest = model.path();
    if model.is_installed() {
        return Ok(());
    }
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
    let mut request = agent.get(&model.url());
    if done > 0 {
        request = request.header("Range", format!("bytes={done}-"));
    }
    if let Ok(token) = std::env::var("HF_TOKEN") {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let response = request.call().map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    let append = match status {
        206 => true,
        200 => {
            done = 0;
            false
        }
        416 => true,
        _ => return Err(format!("download failed: HTTP {status}")),
    };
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
        if !progress(done, model.bytes) {
            return Err("cancelled".into());
        }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
    if size != model.bytes {
        return Err(format!(
            "incomplete download: {size} of {} bytes",
            model.bytes
        ));
    }
    std::fs::rename(&partial, &dest).map_err(|e| e.to_string())
}

/// Deletes a downloaded model and any partial download.
pub fn remove(model: &Model) -> Result<()> {
    let path = model.path();
    for p in [path.clone(), path.with_extension("gguf.part")] {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    Ok(())
}
