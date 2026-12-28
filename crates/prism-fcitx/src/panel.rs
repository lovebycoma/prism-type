//! Automations run from the input method's candidate window. A run goes through
//! `prism-type run NAME --events`, so the addon needs no network code, and
//! its result is laid out as short styled lines.

use std::collections::{HashMap, VecDeque};
use std::ffi::{CString, c_char};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use prism_config::Output;
use prism_config::automation::Automation;
use prism_diff::{Style, lines, runs};

use crate::{PrismEngine, guard, paths, sibling_binary, str_arg};

const COLUMNS: usize = 46;
/// How much of a note is shown.
const NOTE_CHARS: usize = 200;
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
    /// Child process ids of running automations, `None` until started.
    pub children: Mutex<HashMap<u64, Option<u32>>>,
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
    pub(crate) fn current_profile(&self) -> Option<&prism_config::Profile> {
        self.config.profiles.get(self.current)
    }

    fn automation(&self, name: &str) -> Option<&Automation> {
        self.current_profile()?.automation(name)
    }

    fn output_of(&self, name: &str) -> Output {
        self.automation(name)
            .map_or_else(Output::default, Automation::output)
    }

    fn learns_instructions(&self) -> bool {
        self.current_profile()
            .is_some_and(|p| p.assistant.learn_instructions)
    }
}

/// What a run reads on stdin: the text, after a JSON line with the
/// instruction and a snippet's values (`values`, a JSON array of pairs) when
/// there are any (`--input-line`). Arguments would show them to other users
/// of the computer.
pub fn with_input(command: &mut Command, instruction: &str, values: &str, text: &str) -> String {
    let values: Vec<(String, String)> = serde_json::from_str(values).unwrap_or_default();
    if instruction.trim().is_empty() && values.is_empty() {
        return text.to_string();
    }
    command.arg("--input-line");
    let line = serde_json::json!({ "instruction": instruction.trim(), "values": values });
    format!("{line}\n{text}")
}

/// The hint of the block that asks for text before the automation runs, or
/// NULL when none asks. Valid until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_preset_asks(
    engine: *mut PrismEngine,
    preset: *const c_char,
) -> *const c_char {
    // SAFETY: valid pointers from the addon.
    let (e, preset) = unsafe { (&mut *engine, str_arg(preset)) };
    guard(std::ptr::null(), || {
        let Some((_, hint)) = e.automation(preset).and_then(Automation::ask) else {
            return std::ptr::null();
        };
        e.ask_hint = CString::new(hint.trim()).unwrap_or_default();
        e.ask_hint.as_ptr()
    })
}

/// Whether the automation can only run on some text.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_preset_needs_text(
    engine: *mut PrismEngine,
    preset: *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, preset) = unsafe { (&*engine, str_arg(preset)) };
    guard(true, || {
        e.automation(preset).is_none_or(Automation::needs_text)
    })
}

/// Keeps an instruction that ran, the last first, while the profile
/// learns instructions. The saver thread writes the file.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_instruction_used(
    engine: *mut PrismEngine,
    instruction: *const c_char,
) {
    // SAFETY: valid pointers from the addon.
    let (e, instruction) = unsafe { (&mut *engine, str_arg(instruction)) };
    guard((), || {
        if e.learns_instructions()
            && prism_config::instructions::note(&mut e.instructions, instruction)
        {
            e.saver.save(
                paths::instructions_file(),
                prism_config::instructions::serialize(&e.instructions).into_bytes(),
            );
        }
    })
}

/// The instruction `back` runs before the last one (0 is the last), or NULL,
/// also while the profile doesn't learn instructions.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_instruction(
    engine: *mut PrismEngine,
    back: u32,
) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    guard(std::ptr::null(), || {
        if !e.learns_instructions() {
            return std::ptr::null();
        }
        let Some(found) = e.instructions.get(back as usize) else {
            return std::ptr::null();
        };
        e.instruction_text = CString::new(found.as_str()).unwrap_or_default();
        e.instruction_text.as_ptr()
    })
}

/// Whether `preset` ("" for the palette) runs in the candidate window. One
/// that types its answer at the cursor or shows a note there always does: a
/// window has nothing to add.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_popup_in_panel(
    engine: *mut PrismEngine,
    preset: *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, preset) = unsafe { (&*engine, str_arg(preset)) };
    guard(false, || {
        e.current_profile()
            .is_some_and(|p| p.assistant.popup == prism_config::Popup::Panel)
            || e.automation(preset)
                .is_some_and(|a| matches!(a.output(), Output::Insert | Output::Note))
    })
}

fn output_code(output: Output) -> u32 {
    match output {
        Output::Diff => 0,
        Output::Replace => 1,
        Output::Answer => 2,
        Output::None => 3,
        Output::Insert => 4,
        Output::Note => 5,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_preset_output(
    engine: *mut PrismEngine,
    preset: *const c_char,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (e, preset) = unsafe { (&*engine, str_arg(preset)) };
    guard(output_code(Output::default()), || {
        output_code(e.output_of(preset))
    })
}

/// How a finished run gives its answer: as the run says, or as its
/// automation was going to.
fn given(done: &serde_json::Value, expected: Output) -> Output {
    serde_json::from_value(done["show"].clone()).unwrap_or(expected)
}

/// A note's text as the one line there is room for at the cursor.
pub(crate) fn note(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    match line.char_indices().nth(NOTE_CHARS) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line,
    }
}

/// Runs an automation on a thread, which also starts the program, so a key
/// that starts one isn't held up.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_inline_start(
    engine: *mut PrismEngine,
    preset: *const c_char,
    text: *const c_char,
    instruction: *const c_char,
    values: *const c_char,
) -> u64 {
    // SAFETY: valid pointers from the addon.
    let (e, preset, text, instruction, values) = unsafe {
        (
            &mut *engine,
            str_arg(preset),
            str_arg(text),
            str_arg(instruction),
            str_arg(values),
        )
    };
    guard(0, || {
        let id = e.next_id;
        e.next_id += 1;
        let profile = e
            .current_profile()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let queue = Arc::clone(&e.ai);
        queue.runs.children.lock().unwrap().insert(id, None);
        let output = e.output_of(preset);
        let [preset, original, instruction, values] =
            [preset, text, instruction, values].map(str::to_string);
        std::thread::spawn(move || {
            let update = |kind, text: String, output| Update {
                id,
                kind,
                text,
                original: original.clone(),
                output,
            };
            let mut command = Command::new(sibling_binary("prism-type"));
            command.args(["run", &preset, "--profile", &profile, "--events"]);
            let input = with_input(&mut command, &instruction, &values, &original);
            let child = command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut child) = child else {
                queue.runs.children.lock().unwrap().remove(&id);
                queue.push_update(update(ERROR, "cannot start prism-type".into(), output));
                return;
            };
            match queue.runs.children.lock().unwrap().get_mut(&id) {
                Some(pid) => *pid = Some(child.id()),
                // Cancelled before it started.
                None => {
                    let _ = child.kill();
                }
            }
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(input.as_bytes());
            }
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
                            queue.push_update(update(PROGRESS, streamed.clone(), output));
                        }
                    } else if let Some(text) = event["done"]["text"].as_str() {
                        let given = given(&event["done"], output);
                        let text = match given {
                            Output::Note => note(text),
                            _ => text.to_string(),
                        };
                        queue.push_update(update(DONE, text, given));
                        finished = true;
                    } else if let Some(message) = event["error"].as_str() {
                        queue.push_update(update(ERROR, message.to_string(), output));
                        finished = true;
                    }
                }
            }
            let _ = child.wait();
            let cancelled = queue.runs.children.lock().unwrap().remove(&id).is_none();
            if !finished && !cancelled {
                queue.push_update(update(
                    ERROR,
                    "prism-type stopped unexpectedly".into(),
                    output,
                ));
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
        if let Some(Some(pid)) = e.ai.runs.children.lock().unwrap().remove(&id) {
            // SAFETY: signalling a child process we spawned.
            unsafe { libc::kill(pid as i32, libc::SIGTERM) };
        }
    })
}

/// Pops one update: `kind` is 1 (progress, `text` so far), 2 (done, the
/// result), or 3 (error, a message), and `output` how the answer is given.
/// Its display lines replace the last ones.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_inline_poll(
    engine: *mut PrismEngine,
    id: *mut u64,
    kind: *mut u32,
    output: *mut u32,
    text: *mut *const c_char,
) -> bool {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    let Some(update) = guard(None, || e.ai.runs.updates.lock().unwrap().pop_front()) else {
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
        output.write(output_code(update.output));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_says_how_its_answer_is_given() {
        let done = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        let expected = Output::Replace;
        assert_eq!(given(&done(r#"{"text":"a"}"#), expected), expected);
        assert_eq!(given(&done(r#"{"show":"none"}"#), expected), Output::None);
        assert_eq!(
            given(&done(r#"{"show":"insert"}"#), expected),
            Output::Insert
        );
        assert_eq!(given(&done(r#"{"show":null}"#), expected), expected);
    }

    #[test]
    fn a_note_is_one_short_line() {
        assert_eq!(
            note(" 30m 뒤에\n알림이  옵니다.\n"),
            "30m 뒤에 알림이 옵니다."
        );
        assert_eq!(note("\n"), "");
        let long = note(&"가".repeat(NOTE_CHARS + 1));
        assert_eq!(long, format!("{}…", "가".repeat(NOTE_CHARS)));
    }

    #[test]
    fn values_go_in_the_first_line_of_input() {
        let mut command = Command::new("true");
        let input = with_input(&mut command, "", r#"[["program","foot"]]"#, "text");
        assert_eq!(
            input,
            "{\"instruction\":\"\",\"values\":[[\"program\",\"foot\"]]}\ntext"
        );
        assert!(command.get_args().any(|a| a == "--input-line"));
    }
}
