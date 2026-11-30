//! Runs llama.cpp's `llama-server` for local models. The server listens on
//! localhost only and is stopped when idle to free memory.

use std::net::TcpListener;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use prism_config::{Local, paths};

use crate::{Result, catalog};

#[derive(Default)]
pub struct LocalServer {
    child: Option<Child>,
    port: u16,
    signature: Vec<String>,
    last_used: Option<Instant>,
}

fn free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    Ok(listener.local_addr().map_err(|e| e.to_string())?.port())
}

fn log_path() -> PathBuf {
    paths::runtime_dir().join("llama-server.log")
}

fn log_tail() -> String {
    let text = std::fs::read_to_string(log_path()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().rev().take(8).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join("\n")
}

fn healthy(port: u16) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .http_status_as_error(false)
        .build()
        .into();
    agent
        .get(&format!("http://127.0.0.1:{port}/health"))
        .call()
        .is_ok_and(|r| r.status().as_u16() == 200)
}

impl LocalServer {
    pub fn is_running(&mut self) -> bool {
        match &mut self.child {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => false,
        }
    }

    pub fn model(&self) -> Option<&str> {
        self.signature.get(2).map(String::as_str)
    }

    /// Starts the server for `model` if needed and returns its base URL.
    pub fn ensure(&mut self, config: &Local, model: &str) -> Result<String> {
        if let Some(m) = catalog::find(model)
            && !m.is_installed()
        {
            let partial = m.partial_bytes();
            return Err(if partial > 0 {
                format!(
                    "{} is still downloading ({}%). Finish it in Settings → Models, or run: prism-type model pull {}",
                    m.label,
                    partial * 100 / m.bytes.max(1),
                    m.id
                )
            } else {
                format!(
                    "{} is not downloaded. Download it in Settings → Models, or run: prism-type model pull {}",
                    m.label, m.id
                )
            });
        }
        let path = catalog::resolve(model).ok_or_else(|| {
            format!("local model `{model}` is not downloaded. Run: prism-type model pull {model}")
        })?;
        if !path.is_file() {
            return Err(format!(
                "local model `{model}` is not downloaded. Run: prism-type model pull {model}"
            ));
        }
        let mut args = vec![
            "-m".to_string(),
            path.display().to_string(),
            "--host".into(),
            "127.0.0.1".into(),
            "-c".into(),
            config.context.to_string(),
            "-ngl".into(),
            config.gpu_layers.to_string(),
            "--jinja".into(),
        ];
        if config.threads > 0 {
            args.extend(["-t".into(), config.threads.to_string()]);
        }
        args.extend(config.extra_args.iter().cloned());
        let signature: Vec<String> = [config.server.clone(), "-m".into(), model.into()]
            .into_iter()
            .chain(args.iter().cloned())
            .collect();

        self.last_used = Some(Instant::now());
        if self.is_running() && self.signature == signature {
            return Ok(self.base_url());
        }
        self.stop();

        let port = free_port()?;
        std::fs::create_dir_all(paths::runtime_dir()).map_err(|e| e.to_string())?;
        let log = std::fs::File::create(log_path()).map_err(|e| e.to_string())?;
        let mut command = Command::new(&config.server);
        // SAFETY: prctl is async-signal-safe. The server dies with the daemon.
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let child = command
            .args(&args)
            .args(["--port", &port.to_string()])
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(|e| e.to_string())?)
            .stderr(log)
            .spawn()
            .map_err(|e| {
                format!(
                    "cannot start `{}`: {e}. Install llama.cpp (Arch: llama.cpp from AUR, NixOS: \
                     llama-cpp) or set providers.local.server.",
                    config.server
                )
            })?;
        self.child = Some(child);
        self.port = port;
        self.signature = signature;

        let deadline = Instant::now() + Duration::from_secs(300);
        while Instant::now() < deadline {
            if !self.is_running() {
                self.child = None;
                return Err(format!("llama-server exited:\n{}", log_tail()));
            }
            if healthy(port) {
                return Ok(self.base_url());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        self.stop();
        Err("llama-server did not become ready in time".into())
    }

    fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    pub fn touch(&mut self) {
        self.last_used = Some(Instant::now());
    }

    /// Stops the server if it has been idle longer than `minutes`.
    pub fn stop_if_idle(&mut self, minutes: u64) {
        if minutes == 0 || !self.is_running() {
            return;
        }
        if self
            .last_used
            .is_some_and(|t| t.elapsed() > Duration::from_secs(minutes * 60))
        {
            self.stop();
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            // SAFETY: sending SIGTERM to a child process we own.
            unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        self.signature.clear();
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stop();
    }
}
