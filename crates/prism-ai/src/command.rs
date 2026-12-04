//! Replies from a command-line AI tool the user is signed in to, such as
//! Vibe, Claude Code, Codex, or Gemini CLI in their headless modes. This lets a
//! personal subscription answer presets without an API key, and works with
//! any tool that prints its reply.
//!
//! The template is split into arguments without a shell, and `{prompt}`,
//! `{system}`, and `{user}` are replaced inside them, so the text can't run
//! as a command. Without a placeholder, the prompt goes to standard input.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::Result;
use crate::provider::ChatRequest;

/// Templates for tools people commonly have, by label.
pub const TEMPLATES: &[(&str, &str)] = &[
    ("Vibe", "vibe -p {prompt}"),
    ("Claude Code", "claude -p {prompt}"),
    ("Codex", "codex exec --skip-git-repo-check {prompt}"),
    ("Gemini CLI", "gemini -p {prompt}"),
];

/// How long a tool may take before it is stopped.
const TIMEOUT: Duration = Duration::from_secs(300);

/// Splits a template into arguments: spaces separate them, and single or
/// double quotes keep spaces inside one.
pub fn split(template: &str) -> Result<Vec<String>> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut started = false;
    for c in template.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => current.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            (None, c) => {
                current.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return Err("The command has an unclosed quote".into());
    }
    if started {
        args.push(current);
    }
    if args.is_empty() {
        return Err("Set a command in Settings → AI, such as vibe -p {prompt}".into());
    }
    Ok(args)
}

/// Runs the tool and returns what it printed. `on_delta` sees output as it
/// comes and returns `false` to stop.
pub fn complete(
    template: &str,
    req: &ChatRequest,
    on_delta: &mut dyn FnMut(&str) -> bool,
) -> Result<String> {
    let prompt = if req.system.trim().is_empty() {
        req.user.clone()
    } else {
        format!("{}\n\n{}", req.system.trim(), req.user)
    };
    let mut uses_placeholder = false;
    let args: Vec<String> = split(template)?
        .into_iter()
        .map(|a| {
            let filled = a
                .replace("{prompt}", &prompt)
                .replace("{system}", &req.system)
                .replace("{user}", &req.user);
            uses_placeholder |= filled != a;
            filled
        })
        .collect();
    // Run where no project files are, so the tool sees only the prompt.
    let dir = prism_config::paths::runtime_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut child = Command::new(&args[0])
        .args(&args[1..])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => format!(
                "{} is not installed or not in PATH. Install it and sign in, or change the command in Settings → AI.",
                args[0]
            ),
            _ => format!("{}: {e}", args[0]),
        })?;
    {
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        if !uses_placeholder {
            stdin
                .write_all(prompt.as_bytes())
                .map_err(|e| e.to_string())?;
        }
    }
    let mut stderr = child.stderr.take().ok_or("no stderr")?;
    let err_reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    // Stop a tool that hangs, such as one waiting for a login.
    let done = Arc::new(AtomicBool::new(false));
    let timed_out = Arc::new(AtomicBool::new(false));
    let pid = child.id();
    {
        let (done, timed_out) = (Arc::clone(&done), Arc::clone(&timed_out));
        std::thread::spawn(move || {
            let start = Instant::now();
            while !done.load(Ordering::Relaxed) {
                if start.elapsed() > TIMEOUT {
                    timed_out.store(true, Ordering::Relaxed);
                    // SAFETY: signalling the child we started.
                    unsafe { libc::kill(pid as i32, libc::SIGTERM) };
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
    }
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    let mut out = String::new();
    let mut pending = Vec::new();
    let mut buf = [0u8; 4096];
    let mut stopped = false;
    loop {
        let n = stdout.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        pending.extend_from_slice(&buf[..n]);
        // Hand on only whole UTF-8 characters.
        let valid = match std::str::from_utf8(&pending) {
            Ok(s) => s.len(),
            Err(e) => e.valid_up_to(),
        };
        if valid > 0 {
            let text = String::from_utf8_lossy(&pending[..valid]).into_owned();
            pending.drain(..valid);
            out.push_str(&text);
            if !on_delta(&text) {
                stopped = true;
                let _ = child.kill();
                break;
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    done.store(true, Ordering::Relaxed);
    let err = err_reader.join().unwrap_or_default();
    if timed_out.load(Ordering::Relaxed) {
        return Err(format!("{} took too long and was stopped", args[0]));
    }
    if !status.success() && !stopped {
        let detail = err.trim().lines().last().unwrap_or("").to_string();
        return Err(if detail.is_empty() {
            format!("{} failed ({status})", args[0])
        } else {
            format!("{}: {detail}", args[0])
        });
    }
    Ok(out.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> ChatRequest {
        ChatRequest {
            system: "Be brief.".into(),
            user: "Fix: teh".into(),
            temperature: 0.2,
            max_tokens: 100,
            structured: false,
        }
    }

    #[test]
    fn splits_templates() {
        assert_eq!(
            split("claude -p {prompt}").unwrap(),
            ["claude", "-p", "{prompt}"]
        );
        assert_eq!(
            split("tool --x 'a b' \"c\"").unwrap(),
            ["tool", "--x", "a b", "c"]
        );
        assert!(split("tool 'open").is_err());
        assert!(split("  ").is_err());
    }

    #[test]
    fn passes_the_prompt_as_one_argument() {
        // printf prints its argument; a shell would have run $(...).
        let out = complete(
            "printf %s {user}",
            &ChatRequest {
                user: "$(echo hacked) ok".into(),
                ..req()
            },
            &mut |_| true,
        )
        .unwrap();
        assert_eq!(out, "$(echo hacked) ok");
    }

    #[test]
    fn sends_the_prompt_on_stdin_without_a_placeholder() {
        let out = complete("cat", &req(), &mut |_| true).unwrap();
        assert_eq!(out, "Be brief.\n\nFix: teh");
    }

    #[test]
    fn reports_missing_tools_and_failures() {
        let e = complete("no-such-tool-xyz {prompt}", &req(), &mut |_| true).unwrap_err();
        assert!(e.contains("not installed"), "{e}");
        let e = complete("sh -c 'echo nope >&2; exit 3'", &req(), &mut |_| true).unwrap_err();
        assert!(e.contains("nope"), "{e}");
    }
}
