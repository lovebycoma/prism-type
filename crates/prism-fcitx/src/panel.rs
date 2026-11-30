//! Presets shown in the input method's candidate window. A run goes through
//! `prism-type run PRESET --events`, so the addon needs no network code, and
//! its result is laid out as short styled lines.

use std::collections::{HashMap, VecDeque};
use std::ffi::{CString, c_char};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use prism_config::Output;
use prism_diff::{Style, lines, runs};

use crate::{PrismEngine, guard, sibling_binary, str_arg};

const COLUMNS: usize = 46;
const RESULT_LINES: usize = 10;
const PROGRESS_LINES: usize = 3;
const PROGRESS_EVERY: Duration = Duration::from_millis(80);

pub const PROGRESS: u32 = 1;
pub const DONE: u32 = 2;
pub const ERROR: u32 = 3;

pub struct Update {
    id: u64,
    kind: u32,
    text: String,
    original: String,
    output: Output,
}

#[derive(Default)]
pub struct Runs {
    pub updates: Mutex<VecDeque<Update>>,
    /// Child process ids of running presets.
    pub children: Mutex<HashMap<u64, u32>>,
}

/// What the addon draws for the last update it polled.
#[derive(Default)]
pub struct Display {
    text: CString,
    lines: Vec<Vec<(u32, CString)>>,
}

fn style_code(style: Style) -> u32 {
    match style {
        Style::Plain => 0,
        Style::Removed => 1,
        Style::Added => 2,
    }
}

fn layout(update: &Update) -> Vec<Vec<(u32, CString)>> {
    let plain = |text: &str| vec![(Style::Plain, text.to_string())];
    let laid = match update.kind {
        PROGRESS => {
            let all = lines(&plain(update.text.trim()), COLUMNS, usize::MAX);
            let skip = all.len().saturating_sub(PROGRESS_LINES);
            all.into_iter().skip(skip).collect()
        }
        DONE if update.output == Output::Diff => {
            let pieces = prism_diff::pieces(&update.original, &update.text);
            if prism_diff::changes(&pieces) == 0 {
                vec![vec![(Style::Plain, "✓ No changes needed".to_string())]]
            } else {
                lines(&runs(&pieces), COLUMNS, RESULT_LINES)
            }
        }
        DONE => lines(&plain(update.text.trim()), COLUMNS, RESULT_LINES),
        _ => lines(&plain(&update.text), COLUMNS, RESULT_LINES),
    };
    laid.into_iter()
        .map(|line| {
            line.into_iter()
                .map(|(style, text)| (style_code(style), CString::new(text).unwrap_or_default()))
                .collect()
        })
        .collect()
}

impl PrismEngine {
    fn current_profile(&self) -> Option<&prism_config::Profile> {
        self.config.profiles.get(self.current)
    }

    fn output_of(&self, preset: &str) -> Output {
        self.current_profile()
            .and_then(|p| p.preset(preset))
            .map(|p| p.output)
            .unwrap_or_default()
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_popup_in_panel(engine: *mut PrismEngine) -> bool {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.current_profile()
        .is_some_and(|p| p.assistant.popup == prism_config::Popup::Panel)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_preset_count(engine: *mut PrismEngine) -> u32 {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.preset_names.get(e.current).map_or(0, |n| n.len() as u32)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_preset_name(
    engine: *mut PrismEngine,
    index: u32,
) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.preset_names
        .get(e.current)
        .and_then(|names| names.get(index as usize))
        .map(|n| n.as_ptr())
        .unwrap_or(c"".as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_preset_output(
    engine: *mut PrismEngine,
    preset: *const c_char,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (e, preset) = unsafe { (&*engine, str_arg(preset)) };
    match e.output_of(preset) {
        Output::Diff => 0,
        Output::Replace => 1,
        Output::Answer => 2,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_inline_start(
    engine: *mut PrismEngine,
    preset: *const c_char,
    text: *const c_char,
) -> u64 {
    // SAFETY: valid pointers from the addon.
    let (e, preset, text) = unsafe { (&mut *engine, str_arg(preset), str_arg(text)) };
    guard(0, || {
        let id = e.next_id;
        e.next_id += 1;
        let profile = e
            .current_profile()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let child = Command::new(sibling_binary("prism-type"))
            .args(["run", preset, "--profile", &profile, "--events"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return 0 };
        let queue = Arc::clone(&e.ai);
        queue.runs.children.lock().unwrap().insert(id, child.id());
        let original = text.to_string();
        let output = e.output_of(preset);
        std::thread::spawn(move || {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(original.as_bytes());
            }
            let update = |kind, text: String| Update {
                id,
                kind,
                text,
                original: original.clone(),
                output,
            };
            let mut streamed = String::new();
            let mut shown = Instant::now() - PROGRESS_EVERY;
            let mut finished = false;
            if let Some(stdout) = child.stdout.take() {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let Ok(event) = serde_json::from_str::<serde_json::Value>(&line) else {
                        continue;
                    };
                    if let Some(delta) = event["delta"].as_str() {
                        streamed.push_str(delta);
                        if shown.elapsed() >= PROGRESS_EVERY {
                            shown = Instant::now();
                            queue.push_update(update(PROGRESS, streamed.clone()));
                        }
                    } else if let Some(text) = event["done"]["text"].as_str() {
                        queue.push_update(update(DONE, text.to_string()));
                        finished = true;
                    } else if let Some(message) = event["error"].as_str() {
                        queue.push_update(update(ERROR, message.to_string()));
                        finished = true;
                    }
                }
            }
            let _ = child.wait();
            let cancelled = queue.runs.children.lock().unwrap().remove(&id).is_none();
            if !finished && !cancelled {
                queue.push_update(update(ERROR, "prism-type stopped unexpectedly".into()));
            }
        });
        id
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_inline_cancel(engine: *mut PrismEngine, id: u64) {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    guard((), || {
        if let Some(pid) = e.ai.runs.children.lock().unwrap().remove(&id) {
            // SAFETY: signalling a child process we spawned.
            unsafe { libc::kill(pid as i32, libc::SIGTERM) };
        }
    })
}

/// Pops one update: `kind` is 1 (progress, `text` so far), 2 (done, the
/// result), or 3 (error, a message). Its display lines replace the last ones.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_inline_poll(
    engine: *mut PrismEngine,
    id: *mut u64,
    kind: *mut u32,
    text: *mut *const c_char,
) -> bool {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    let Some(update) = e.ai.runs.updates.lock().unwrap().pop_front() else {
        return false;
    };
    e.display = Display {
        lines: guard(Vec::new(), || layout(&update)),
        text: CString::new(update.text.as_str()).unwrap_or_default(),
    };
    // SAFETY: the caller passes valid out pointers.
    unsafe {
        id.write(update.id);
        kind.write(update.kind);
        text.write(e.display.text.as_ptr());
    }
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_inline_line_count(engine: *mut PrismEngine) -> u32 {
    // SAFETY: valid engine pointer.
    unsafe { &*engine }.display.lines.len() as u32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_inline_run_count(engine: *mut PrismEngine, line: u32) -> u32 {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.display
        .lines
        .get(line as usize)
        .map(|l| l.len() as u32)
        .unwrap_or(0)
}

/// A run of text in a display line. `style` is 0 plain, 1 removed, 2 added.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_inline_run(
    engine: *mut PrismEngine,
    line: u32,
    run: u32,
    style: *mut u32,
) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    let Some((s, text)) = e
        .display
        .lines
        .get(line as usize)
        .and_then(|l| l.get(run as usize))
    else {
        return c"".as_ptr();
    };
    if !style.is_null() {
        // SAFETY: the caller passes a valid out pointer.
        unsafe { style.write(*s) };
    }
    text.as_ptr()
}
