//! The AI daemon. It serves one request per connection, keeps the local model
//! warm between requests, and exits on its own when idle.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use prism_ai::local::LocalServer;
use prism_config::{Config, paths};
use prism_ipc::{Event, Request, Status};

struct Shared {
    config: Mutex<(Config, Option<SystemTime>)>,
    local: Mutex<LocalServer>,
    last_activity: Mutex<Instant>,
    active: AtomicUsize,
}

/// True when the program file was replaced, e.g. by a package update. An old
/// daemon would misread a newer config, so it steps aside for a new one.
fn replaced() -> bool {
    std::fs::read_link("/proc/self/exe").is_ok_and(|p| p.to_string_lossy().ends_with(" (deleted)"))
}

fn config_mtime() -> Option<SystemTime> {
    std::fs::metadata(paths::config_file())
        .and_then(|m| m.modified())
        .ok()
}

impl Shared {
    fn config(&self) -> Config {
        let mut guard = self.config.lock().unwrap();
        let mtime = config_mtime();
        if mtime != guard.1 {
            if let Ok(config) = Config::load() {
                guard.0 = config;
            }
            guard.1 = mtime;
        }
        guard.0.clone()
    }

    fn touch(&self) {
        *self.last_activity.lock().unwrap() = Instant::now();
    }
}

fn write_event(stream: &mut UnixStream, event: &Event) -> bool {
    let Ok(mut line) = serde_json::to_string(event) else {
        return false;
    };
    line.push('\n');
    stream.write_all(line.as_bytes()).is_ok()
}

fn handle(shared: &Shared, mut stream: UnixStream) {
    let mut line = String::new();
    {
        let mut reader = BufReader::new(&stream);
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
    }
    let request: Request = match serde_json::from_str(line.trim()) {
        Ok(r) => r,
        Err(e) => {
            write_event(
                &mut stream,
                &Event::Error {
                    message: format!("bad request: {e}"),
                },
            );
            return;
        }
    };
    shared.touch();
    match request {
        Request::Run(task) => {
            shared.active.fetch_add(1, Ordering::SeqCst);
            let config = shared.config();
            let mut local_url = |model: &str| {
                shared
                    .local
                    .lock()
                    .unwrap()
                    .ensure(&config.providers.local, model)
            };
            let mut out = stream.try_clone().ok();
            let mut on_delta = |text: &str| match out.as_mut() {
                Some(s) => write_event(
                    s,
                    &Event::Delta {
                        text: text.to_string(),
                    },
                ),
                None => true,
            };
            let result = prism_ai::task::run(&config, &task, &mut local_url, &mut on_delta);
            shared.active.fetch_sub(1, Ordering::SeqCst);
            shared.local.lock().unwrap().touch();
            shared.touch();
            match result {
                Ok(done) => write_event(&mut stream, &Event::Done(done)),
                Err(message) => write_event(&mut stream, &Event::Error { message }),
            };
        }
        Request::Status => {
            let local_model = {
                let mut local = shared.local.lock().unwrap();
                if local.is_running() {
                    local.model().map(str::to_string)
                } else {
                    None
                }
            };
            write_event(
                &mut stream,
                &Event::Status(Status {
                    version: env!("CARGO_PKG_VERSION").into(),
                    pid: std::process::id(),
                    local_model,
                    active_requests: shared.active.load(Ordering::SeqCst),
                }),
            );
        }
        Request::Models { provider } => {
            let config = shared.config();
            let result = config.resolve_model(&provider).and_then(|m| {
                if m.kind.is_api() {
                    prism_ai::task::api_provider(&m).and_then(|p| p.list_models())
                } else {
                    Err(format!(
                        "{} is not an API model; local files are listed by `prism-type model list`",
                        m.name
                    ))
                }
            });
            match result {
                Ok(ids) => write_event(&mut stream, &Event::Models { ids }),
                Err(message) => write_event(&mut stream, &Event::Error { message }),
            };
        }
        Request::Unload => {
            shared.local.lock().unwrap().stop();
            write_event(&mut stream, &Event::Ok);
        }
        Request::Shutdown => {
            write_event(&mut stream, &Event::Ok);
            cleanup(shared);
            std::process::exit(0);
        }
    }
}

fn cleanup(shared: &Shared) {
    shared.local.lock().unwrap().stop();
    let _ = std::fs::remove_file(paths::socket_path());
}

pub fn run() -> Result<(), String> {
    let socket = paths::socket_path();
    if UnixStream::connect(&socket).is_ok() {
        return Err("the daemon is already running".into());
    }
    let dir = paths::runtime_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).map_err(|e| format!("{}: {e}", socket.display()))?;
    let _ = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600));

    let shared = Arc::new(Shared {
        config: Mutex::new((Config::load_or_default(), config_mtime())),
        local: Mutex::new(LocalServer::default()),
        last_activity: Mutex::new(Instant::now()),
        active: AtomicUsize::new(0),
    });

    let watchdog = Arc::clone(&shared);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(20));
            if replaced() && watchdog.active.load(Ordering::SeqCst) == 0 {
                cleanup(&watchdog);
                std::process::exit(0);
            }
            let config = watchdog.config();
            watchdog
                .local
                .lock()
                .unwrap()
                .stop_if_idle(config.providers.local.unload_after_minutes);
            let idle = watchdog.last_activity.lock().unwrap().elapsed();
            let minutes = config.idle_exit_minutes;
            if minutes > 0
                && watchdog.active.load(Ordering::SeqCst) == 0
                && idle > Duration::from_secs(minutes * 60)
            {
                cleanup(&watchdog);
                std::process::exit(0);
            }
        }
    });

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        // Close without answering; the client starts the new version.
        if replaced() && shared.active.load(Ordering::SeqCst) == 0 {
            drop(stream);
            cleanup(&shared);
            std::process::exit(0);
        }
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || handle(&shared, stream));
    }
    cleanup(&shared);
    Ok(())
}
