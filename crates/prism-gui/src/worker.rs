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
