//! Runs daemon requests off the UI thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

use prism_ai::{RunResult, TaskRequest};

pub enum Msg {
    Delta(String),
    Done(RunResult),
    Error(String),
}

pub struct Job {
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    pub streamed: String,
}

impl Job {
    /// The window polls the job while one runs; nothing wakes it.
    pub fn start(request: TaskRequest) -> Job {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        std::thread::spawn(move || {
            let result = prism_ipc::run(request, |delta| {
                let _ = tx.send(Msg::Delta(delta.to_string()));
                !stop.load(Ordering::Relaxed)
            });
            let _ = tx.send(match result {
                Ok(done) => Msg::Done(done),
                Err(e) => Msg::Error(e),
            });
        });
        Job {
            rx,
            cancel,
            streamed: String::new(),
        }
    }

    /// Drains pending messages. Returns the final result once.
    pub fn poll(&mut self) -> Option<Result<RunResult, String>> {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Delta(d) => self.streamed.push_str(&d),
                Msg::Done(r) => return Some(Ok(r)),
                Msg::Error(e) => return Some(Err(e)),
            }
        }
        None
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// A request tried from the settings window, and how it went.
pub struct Trial {
    /// What is tried, so that only its place shows the result.
    pub what: String,
    job: Option<Job>,
    pub result: Option<Result<RunResult, String>>,
    /// How far the progress symbol has turned.
    pub turn: f32,
}

impl Trial {
    pub fn start(what: String, request: TaskRequest) -> Trial {
        Trial {
            what,
            job: Some(Job::start(request)),
            result: None,
            turn: 0.0,
        }
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// What has come so far.
    pub fn streamed(&self) -> &str {
        self.job.as_ref().map_or("", |job| job.streamed.as_str())
    }

    pub fn poll(&mut self) {
        self.turn = (self.turn + 0.125).fract();
        if let Some(done) = self.job.as_mut().and_then(Job::poll) {
            self.result = Some(done);
            self.job = None;
        }
    }
}
