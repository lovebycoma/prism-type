//! JSON-lines protocol over a Unix socket in `$XDG_RUNTIME_DIR`. Clients
//! start the daemon on demand, so nothing needs to autostart.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use prism_ai::{RunResult, TaskRequest};
use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Run(TaskRequest),
    Status,
    /// Lists the model ids the API behind a model (by name, or a provider
    /// id) offers.
    Models {
        provider: String,
    },
    /// Stops the local model server to free memory.
    Unload,
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Delta { text: String },
    Done(RunResult),
    Error { message: String },
    Status(Status),
    Models { ids: Vec<String> },
    Ok,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub pid: u32,
    pub local_model: Option<String>,
    pub active_requests: usize,
}

fn daemon_binary() -> PathBuf {
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("prism-type")))
        .filter(|p| p.is_file());
    sibling.unwrap_or_else(|| PathBuf::from("prism-type"))
}

fn spawn_daemon() -> Result<()> {
    let mut command = Command::new(daemon_binary());
    command
        .arg("daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid is async-signal-safe; it detaches the daemon from our session.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot start the daemon: {e}"))
}

/// Connects to the daemon, starting it if needed.
pub fn connect() -> Result<UnixStream> {
    let socket = prism_config::paths::socket_path();
    if let Ok(stream) = UnixStream::connect(&socket) {
        return Ok(stream);
    }
    spawn_daemon()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match UnixStream::connect(&socket) {
            Ok(stream) => return Ok(stream),
            Err(e) if Instant::now() > deadline => {
                return Err(format!("daemon did not start: {e}"));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(30)),
        }
    }
}

/// Connects only if the daemon is already running.
pub fn connect_existing() -> Option<UnixStream> {
    UnixStream::connect(prism_config::paths::socket_path()).ok()
}

pub fn send(stream: &mut UnixStream, request: &Request) -> Result<()> {
    let mut line = serde_json::to_string(request).map_err(|e| e.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())
}

/// Sends a request and calls `on_event` for each reply until a final event.
pub fn call(request: &Request, mut on_event: impl FnMut(&Event) -> bool) -> Result<Event> {
    // An outdated daemon closes the first connection without a word and exits;
    // the second attempt starts the current one.
    for attempt in 0..2 {
        match call_once(request, &mut on_event) {
            Err(e) if e == CLOSED_EARLY && attempt == 0 => {
                std::thread::sleep(Duration::from_millis(100));
            }
            other => return other,
        }
    }
    Err("daemon closed the connection".into())
}

const CLOSED_EARLY: &str = "daemon closed the connection before answering";

fn call_once(request: &Request, on_event: &mut impl FnMut(&Event) -> bool) -> Result<Event> {
    let mut stream = connect()?;
    send(&mut stream, request).map_err(|_| CLOSED_EARLY.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let mut answered = false;
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return Err(if answered {
                "daemon closed the connection".into()
            } else {
                CLOSED_EARLY.into()
            });
        }
        answered = true;
        let event: Event = serde_json::from_str(line.trim()).map_err(|e| e.to_string())?;
        match event {
            Event::Delta { .. } => {
                if !on_event(&event) {
                    return Err("cancelled".into());
                }
            }
            Event::Error { message } => return Err(message),
            other => return Ok(other),
        }
    }
}

/// Runs a task, streaming text to `on_delta`. Return `false` to cancel.
pub fn run(request: TaskRequest, mut on_delta: impl FnMut(&str) -> bool) -> Result<RunResult> {
    match call(&Request::Run(request), |e| match e {
        Event::Delta { text } => on_delta(text),
        _ => true,
    })? {
        Event::Done(result) => Ok(result),
        other => Err(format!("unexpected reply: {other:?}")),
    }
}
