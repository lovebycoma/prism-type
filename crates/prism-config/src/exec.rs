//! Runs the commands of snippets and presets, with the values of
//! `secrets.env` in their environment.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use prism_core::snippet::Shell;

use crate::paths;

/// The most output a command may give back.
const OUTPUT_LIMIT: usize = 1 << 20;

/// The user's login shell, for commands written for it, or why they can't
/// run there. Read once: a new login shell counts after the next login.
pub fn my_shell() -> Result<Shell, String> {
    static SHELL: OnceLock<Result<Shell, String>> = OnceLock::new();
    SHELL
        .get_or_init(|| {
            let path = login_shell()
                .or_else(|| std::env::var("SHELL").ok())
                .filter(|path| !path.is_empty())
                .unwrap_or_else(|| "/bin/sh".into());
            Shell::new(&path).ok_or_else(|| {
                format!("Prism: commands can't run in {path}; use sh, or change your login shell to bash, zsh, or fish")
            })
        })
        .clone()
}

/// The shell the user database names, whatever `$SHELL` says where fcitx5
/// was started.
fn login_shell() -> Option<String> {
    let mut buffer = vec![0 as libc::c_char; 16 * 1024];
    let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut found = std::ptr::null_mut();
    // SAFETY: every pointer is valid for the call, with the buffer's length.
    let error = unsafe {
        libc::getpwuid_r(
            libc::geteuid(),
            entry.as_mut_ptr(),
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut found,
        )
    };
    if error != 0 || found.is_null() {
        return None;
    }
    // SAFETY: the entry was found, and its strings are in the buffer.
    let shell = unsafe {
        let shell = (*found).pw_shell;
        if shell.is_null() {
            return None;
        }
        std::ffi::CStr::from_ptr(shell)
    };
    shell.to_str().ok().map(String::from)
}

/// A command to run.
pub struct Job<'a> {
    /// The program and its arguments.
    pub argv: Vec<String>,
    /// Written to the command's standard input; `None` gives it none.
    pub stdin: Option<&'a str>,
    /// Keeps the output; otherwise it is dropped and no time limit applies.
    pub capture: bool,
    /// The program is `pkexec`: says so when it fails.
    pub root: bool,
    /// Seconds the command may take while its output is kept; 0 is no limit.
    pub timeout: u32,
}

/// Runs a job: its output, trimmed of the last line break, or an error a
/// user can act on.
pub fn run(job: &Job) -> Result<String, String> {
    // Ownership may have changed since the config was read (chmod).
    if let Some(why) = crate::commands_refused(&paths::config_file()) {
        return Err(why);
    }
    let secrets = secrets(&paths::secrets_file())?;
    let mut command = Command::new(&job.argv[0]);
    command
        .args(&job.argv[1..])
        .envs(secrets)
        .stdin(if job.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(if job.capture {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::piped());
    // HOME may name no folder (a build sandbox's /homeless-shelter).
    if let Some(home) = std::env::var_os("HOME").filter(|home| Path::new(home).is_dir()) {
        command.current_dir(home);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) if job.root && err.kind() == std::io::ErrorKind::NotFound => {
            return Err("Prism: pkexec is missing; install polkit to run commands as root".into());
        }
        Err(err) => return Err(format!("Prism: cannot run the command: {err}")),
    };
    if let (Some(text), Some(mut pipe)) = (job.stdin, child.stdin.take()) {
        let text = text.to_string();
        // A command that never reads its input must not block the run.
        std::thread::spawn(move || {
            let _ = pipe.write_all(text.as_bytes());
        });
    }
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            if let Some(pipe) = pipe {
                let _ = pipe.take(OUTPUT_LIMIT as u64).read_to_end(&mut out);
            }
            String::from_utf8_lossy(&out).into_owned()
        })
    };
    let stdout = read(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let stderr = read(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None)
                if job.capture
                    && job.timeout > 0
                    && started.elapsed() > Duration::from_secs(job.timeout.into()) =>
            {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break None,
        }
    };
    let out = stdout.join().unwrap_or_default();
    let err = stderr.join().unwrap_or_default();
    let Some(status) = status else {
        return Err("Prism: the command took too long and was stopped".into());
    };
    if !status.success() {
        // pkexec: 126 when the dialog was dismissed, 127 when not allowed.
        if job.root && matches!(status.code(), Some(126 | 127)) {
            return Err("Prism: the command was not allowed to run as root".into());
        }
        let reason = err
            .lines()
            .find(|l| !l.trim().is_empty())
            .map(str::trim)
            .map(String::from)
            .unwrap_or_else(|| status.to_string());
        return Err(format!("Prism: the command failed: {reason}"));
    }
    Ok(out.trim_end_matches(['\n', '\r']).to_string())
}

/// Whether `name` can be an environment variable's name.
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Reads `NAME=value` lines; blank lines and lines starting with `#` are
/// skipped, and so are lines without a valid name.
pub fn parse_secrets(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(name, value)| (name.trim().to_string(), value.to_string()))
        .filter(|(name, _)| valid_name(name))
        .collect()
}

pub fn serialize_secrets(secrets: &[(String, String)]) -> String {
    secrets
        .iter()
        .filter(|(name, _)| valid_name(name))
        .map(|(name, value)| format!("{name}={}\n", value.replace(['\n', '\r'], "")))
        .collect()
}

/// Why the secrets file may not be used: someone else owns it or could
/// read or change it. `None` when it is yours alone, or missing.
pub fn secrets_refused(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no preconditions.
    let me = unsafe { libc::geteuid() };
    let meta = std::fs::metadata(path).ok()?;
    (meta.uid() != me || meta.mode() & 0o077 != 0).then(|| {
        format!(
            "Prism: {} can be read by others, so commands don't run; make it yours alone (chmod 600)",
            path.display()
        )
    })
}

/// The secrets to give commands, or why they can't run.
pub fn secrets(path: &Path) -> Result<Vec<(String, String)>, String> {
    if let Some(why) = secrets_refused(path) {
        return Err(why);
    }
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(parse_secrets(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("Prism: cannot read {}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_secrets() {
        let text = "# Home Assistant\nHA_TOKEN=abc=def\n\n1BAD=x\nWEBHOOK_URL= https://x\n";
        let secrets = parse_secrets(text);
        assert_eq!(
            secrets,
            vec![
                ("HA_TOKEN".to_string(), "abc=def".to_string()),
                ("WEBHOOK_URL".to_string(), " https://x".to_string()),
            ]
        );
        assert_eq!(parse_secrets(&serialize_secrets(&secrets)), secrets);
    }

    #[test]
    fn runs_commands_with_input() {
        let job = Job {
            argv: [
                "/bin/sh",
                "-c",
                "tr a-z A-Z; echo \"$1\"",
                "prism-type",
                "arg",
            ]
            .map(String::from)
            .to_vec(),
            stdin: Some("text\n"),
            capture: true,
            root: false,
            timeout: 5,
        };
        assert_eq!(run(&job), Ok("TEXT\narg".to_string()));
        let fails = Job {
            argv: ["/bin/sh", "-c", "echo nope >&2; exit 3"]
                .map(String::from)
                .to_vec(),
            ..job
        };
        assert_eq!(run(&fails), Err("Prism: the command failed: nope".into()));
    }
}
