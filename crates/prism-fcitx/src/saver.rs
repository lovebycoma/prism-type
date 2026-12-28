//! Writes the files that typing changes on a thread of its own. A synced
//! write takes milliseconds on a fast disk and far longer on a slow or busy
//! one, and fcitx5's main thread, which handles every key, must not wait.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::SystemTime;

/// Makes a file's contents, on the saver's thread.
type Contents = Box<dyn FnOnce() -> Vec<u8> + Send>;

#[derive(Default)]
struct State {
    /// The latest contents for each file still to write.
    queue: Vec<(PathBuf, Contents)>,
    writing: bool,
    closed: bool,
    /// The modification time each file had right after our last write.
    written: Vec<(PathBuf, Option<SystemTime>)>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    work: Condvar,
    idle: Condvar,
}

#[derive(Default)]
pub(crate) struct Saver {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    /// Queues `bytes` as the new contents of `path`; a write of the same
    /// file that has not started yet is replaced.
    pub(crate) fn save(&mut self, path: PathBuf, bytes: Vec<u8>) {
        self.queue(path, Box::new(move || bytes));
    }

    /// The same with contents that take a while to put together.
    pub(crate) fn save_with(
        &mut self,
        path: PathBuf,
        text: impl FnOnce() -> String + Send + 'static,
    ) {
        self.queue(path, Box::new(move || text().into_bytes()));
    }

    fn queue(&mut self, path: PathBuf, contents: Contents) {
        {
            let mut state = self.shared.state.lock().unwrap();
            match state.queue.iter_mut().find(|(p, _)| *p == path) {
                Some(entry) => entry.1 = contents,
                None => state.queue.push((path, contents)),
            }
        }
        self.shared.work.notify_one();
        if self.thread.is_none() {
            let shared = self.shared.clone();
            self.thread = std::thread::Builder::new()
                .name("prism-save".into())
                .spawn(move || run(&shared))
                .ok();
            if self.thread.is_none() {
                // No thread to be had: write here instead of losing the data.
                let mut state = self.shared.state.lock().unwrap();
                for (path, contents) in std::mem::take(&mut state.queue) {
                    let stamp = write(&path, &contents());
                    remember(&mut state, path, stamp);
                }
            }
        }
    }

    /// True while a write is queued or under way.
    pub(crate) fn pending(&self) -> bool {
        let state = self.shared.state.lock().unwrap();
        state.writing || !state.queue.is_empty()
    }

    /// True when `path` still has the modification time our own write gave it.
    pub(crate) fn wrote(&self, path: &Path, stamp: Option<SystemTime>) -> bool {
        let state = self.shared.state.lock().unwrap();
        state.written.iter().any(|(p, s)| p == path && *s == stamp)
    }

    /// Waits until everything queued is on disk.
    pub(crate) fn flush(&self) {
        if self.thread.is_none() {
            return;
        }
        let mut state = self.shared.state.lock().unwrap();
        while state.writing || !state.queue.is_empty() {
            state = self.shared.idle.wait(state).unwrap();
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.flush();
        self.shared.state.lock().unwrap().closed = true;
        self.shared.work.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn write(path: &Path, bytes: &[u8]) -> Option<SystemTime> {
    let _ = prism_config::write_private(path, bytes);
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn remember(state: &mut State, path: PathBuf, stamp: Option<SystemTime>) {
    match state.written.iter_mut().find(|(p, _)| *p == path) {
        Some(entry) => entry.1 = stamp,
        None => state.written.push((path, stamp)),
    }
}

fn run(shared: &Shared) {
    let mut state = shared.state.lock().unwrap();
    loop {
        if state.queue.is_empty() {
            if state.closed {
                return;
            }
            state = shared.work.wait(state).unwrap();
            continue;
        }
        let (path, contents) = state.queue.remove(0);
        state.writing = true;
        drop(state);
        let stamp = write(&path, &contents());
        state = shared.state.lock().unwrap();
        remember(&mut state, path, stamp);
        state.writing = false;
        if state.queue.is_empty() {
            shared.idle.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_latest_contents_and_knows_its_own_writes() {
        let dir = std::env::temp_dir().join(format!("prism-saver-{}", std::process::id()));
        let path = dir.join("words.tsv");
        let mut saver = Saver::default();
        assert!(!saver.pending());
        for i in 0..20 {
            saver.save(path.clone(), format!("{i}\n").into_bytes());
        }
        saver.flush();
        assert!(!saver.pending());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "19\n");
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        assert!(saver.wrote(&path, stamp));
        assert!(!saver.wrote(&dir.join("other.tsv"), stamp));
        drop(saver);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
