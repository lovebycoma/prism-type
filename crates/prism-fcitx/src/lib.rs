//! C ABI for the fcitx5 addon. All calls come from the fcitx5 main thread,
//! except AI replies, which arrive from worker threads through an eventfd.

#![allow(clippy::missing_safety_doc)]

mod panel;

use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char};
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use prism_config::{Config, paths};
use prism_core::{
    Action, ActionKind, Lang, Langs, LatinLayout, Layouts, Learned, Session, Settings,
};

pub struct PrismEngine {
    config: Config,
    stamps: Vec<Option<SystemTime>>,
    latin: LatinLayout,
    langs: Langs,
    settings: Settings,
    learned: Learned,
    paused: bool,
    /// (action, keys): `toggle_conversion`, `palette`, or `preset:NAME`.
    hotkeys: Vec<(CString, CString)>,
    ai: Arc<AiQueue>,
    next_id: u64,
    reply_text: CString,
    preset_names: Vec<CString>,
    display: panel::Display,
}

pub struct PrismSession {
    session: Session,
    text: CString,
}

#[repr(C)]
pub struct PrismAction {
    kind: u32,
    lang: u32,
    delete_chars: i32,
    pass_key: bool,
    on_screen_after: i32,
    text: *const c_char,
}

struct Reply {
    id: u64,
    apply: bool,
    text: String,
}

struct AiQueue {
    fd: i32,
    replies: Mutex<VecDeque<Reply>>,
    runs: panel::Runs,
}

impl AiQueue {
    fn wake(&self) {
        let one: u64 = 1;
        // SAFETY: writing 8 bytes to an eventfd we own.
        unsafe { libc::write(self.fd, (&one as *const u64).cast(), 8) };
    }

    fn push(&self, reply: Reply) {
        self.replies.lock().unwrap().push_back(reply);
        self.wake();
    }

    fn push_update(&self, update: panel::Update) {
        self.runs.updates.lock().unwrap().push_back(update);
        self.wake();
    }
}

impl Drop for AiQueue {
    fn drop(&mut self) {
        // SAFETY: closing the eventfd we created.
        unsafe { libc::close(self.fd) };
    }
}

pub(crate) fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

pub(crate) unsafe fn str_arg<'a>(ptr: *const c_char) -> &'a str {
    if ptr.is_null() {
        return "";
    }
    // SAFETY: the caller passes a NUL-terminated string.
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
}

fn lang_of(code: u32) -> Lang {
    Lang::from_code(code).unwrap_or(Lang::Latin)
}

/// Input methods that compose romaji in a preedit, like mozc.
const KANA_IMS: [&str; 2] = ["mozc", "anthy"];

fn hangul_conf() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    base.join("fcitx5/conf/hangul.conf")
}

fn watched_files() -> [PathBuf; 3] {
    [paths::config_file(), paths::learned_file(), hangul_conf()]
}

fn stamps() -> Vec<Option<SystemTime>> {
    watched_files()
        .iter()
        .map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
        .collect()
}

impl PrismEngine {
    fn new() -> Self {
        // SAFETY: plain eventfd creation.
        let fd = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
        let mut engine = PrismEngine {
            config: Config::default(),
            stamps: Vec::new(),
            latin: LatinLayout::Qwerty,
            langs: Langs::default(),
            settings: Settings::default(),
            learned: Learned::default(),
            paused: false,
            hotkeys: Vec::new(),
            ai: Arc::new(AiQueue {
                fd,
                replies: Mutex::new(VecDeque::new()),
                runs: panel::Runs::default(),
            }),
            next_id: 1,
            reply_text: CString::default(),
            preset_names: Vec::new(),
            display: panel::Display::default(),
        };
        engine.reload();
        engine
    }

    fn reload(&mut self) {
        self.stamps = stamps();
        self.config = Config::load_or_default();
        self.learned =
            Learned::parse(&std::fs::read_to_string(paths::learned_file()).unwrap_or_default());
        let c = &self.config;
        let mut hotkeys = Vec::new();
        if c.conversion_anywhere() {
            hotkeys.push((
                "toggle_conversion".to_string(),
                c.conversion.toggle_hotkey.clone(),
            ));
        }
        if c.assistant_anywhere() {
            hotkeys.push(("palette".to_string(), c.assistant.palette_hotkey.clone()));
            for p in &c.presets {
                hotkeys.push((format!("preset:{}", p.name), p.hotkey.clone()));
            }
        }
        self.preset_names = if c.assistant_anywhere() {
            c.presets
                .iter()
                .map(|p| CString::new(p.name.as_str()).unwrap_or_default())
                .collect()
        } else {
            Vec::new()
        };
        self.hotkeys = hotkeys
            .into_iter()
            .filter(|(_, keys)| !keys.trim().is_empty())
            .map(|(action, keys)| {
                (
                    CString::new(action).unwrap_or_default(),
                    CString::new(keys).unwrap_or_default(),
                )
            })
            .collect();
        self.rebuild_settings();
    }

    fn rebuild_settings(&mut self) {
        let detected = Layouts {
            latin: self.latin,
            korean: prism_config::fcitx_hangul_layout(),
        };
        self.settings = self.config.core_settings(detected, self.langs);
        // Per-program rules decide in prism_engine_active.
        self.settings.enabled = !self.paused;
    }

    fn save_learned(&self) {
        let _ = prism_config::write_private(
            &paths::learned_file(),
            self.learned.serialize().as_bytes(),
        );
    }
}

fn write_action(session: &mut PrismSession, action: &Action, out: *mut PrismAction) {
    session.text = CString::new(action.text.as_str()).unwrap_or_default();
    let value = PrismAction {
        kind: match action.kind {
            ActionKind::None => 0,
            ActionKind::Commit => 1,
            ActionKind::Replay => 2,
        },
        lang: action.lang.code(),
        delete_chars: action.delete.map(|d| d as i32).unwrap_or(-1),
        pass_key: action.pass_key,
        on_screen_after: action.on_screen_after.map(|n| n as i32).unwrap_or(-1),
        text: session.text.as_ptr(),
    };
    if !out.is_null() {
        // SAFETY: the caller passes a valid pointer to a PrismAction.
        unsafe { out.write(value) };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn prism_engine_new() -> *mut PrismEngine {
    guard(std::ptr::null_mut(), || {
        Box::into_raw(Box::new(PrismEngine::new()))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_free(engine: *mut PrismEngine) {
    if !engine.is_null() {
        // SAFETY: created by prism_engine_new.
        drop(unsafe { Box::from_raw(engine) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_reload_if_changed(engine: *mut PrismEngine) {
    // SAFETY: valid engine pointer from prism_engine_new.
    let e = unsafe { &mut *engine };
    guard((), || {
        if stamps() != e.stamps {
            e.reload();
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_set_latin_im(engine: *mut PrismEngine, im: *const c_char) {
    // SAFETY: valid pointers from the addon.
    let (e, im) = unsafe { (&mut *engine, str_arg(im)) };
    guard((), || {
        let layout = LatinLayout::from_input_method(im).unwrap_or(LatinLayout::Qwerty);
        if layout != e.latin {
            e.latin = layout;
            e.rebuild_settings();
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_active(
    engine: *mut PrismEngine,
    program: *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&*engine, str_arg(program)) };
    guard(false, || !e.paused && e.config.conversion_on(program))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_assistant_active(
    engine: *mut PrismEngine,
    program: *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&*engine, str_arg(program)) };
    guard(false, || e.config.assistant_on(program))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_toggle_pause(engine: *mut PrismEngine) -> bool {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    guard(false, || {
        e.paused = !e.paused;
        e.rebuild_settings();
        !e.paused
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_undo_enabled(engine: *mut PrismEngine) -> bool {
    // SAFETY: valid engine pointer.
    unsafe { &*engine }.config.conversion.undo_with_language_key
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hotkey_count(engine: *mut PrismEngine) -> u32 {
    // SAFETY: valid engine pointer.
    unsafe { &*engine }.hotkeys.len() as u32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hotkey_action(
    engine: *mut PrismEngine,
    index: u32,
) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.hotkeys
        .get(index as usize)
        .map(|(action, _)| action.as_ptr())
        .unwrap_or(c"".as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hotkey_keys(
    engine: *mut PrismEngine,
    index: u32,
) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.hotkeys
        .get(index as usize)
        .map(|(_, keys)| keys.as_ptr())
        .unwrap_or(c"".as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_lang_of_im(
    _engine: *mut PrismEngine,
    name: *const c_char,
    is_keyboard: bool,
) -> i32 {
    // SAFETY: valid string from the addon.
    let name = unsafe { str_arg(name) };
    if is_keyboard {
        Lang::Latin.code() as i32
    } else if name == "hangul" {
        Lang::Hangul.code() as i32
    } else if KANA_IMS.contains(&name) {
        Lang::Kana.code() as i32
    } else {
        -1
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_set_langs(engine: *mut PrismEngine, mask: u32) {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    guard((), || {
        let langs: Vec<Lang> = Lang::ALL
            .into_iter()
            .filter(|l| mask & (1 << l.code()) != 0)
            .collect();
        let langs = Langs::of(&langs);
        if langs != e.langs {
            e.langs = langs;
            e.rebuild_settings();
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn prism_session_new() -> *mut PrismSession {
    Box::into_raw(Box::new(PrismSession {
        session: Session::new(),
        text: CString::default(),
    }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_free(session: *mut PrismSession) {
    if !session.is_null() {
        // SAFETY: created by prism_session_new.
        drop(unsafe { Box::from_raw(session) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_reset(session: *mut PrismSession) {
    // SAFETY: valid session pointer.
    unsafe { &mut *session }.session.reset();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_mode_switched(session: *mut PrismSession) {
    // SAFETY: valid session pointer.
    unsafe { &mut *session }.session.mode_switched();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_committed(session: *mut PrismSession, text: *const c_char) {
    // SAFETY: valid pointers from the addon.
    let (s, text) = unsafe { (&mut *session, str_arg(text)) };
    s.session.committed(text);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_backspace(
    session: *mut PrismSession,
    lang: u32,
    preedit_empty: bool,
) {
    // SAFETY: valid session pointer.
    unsafe { &mut *session }
        .session
        .backspace(lang_of(lang), preedit_empty);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_on_screen(session: *mut PrismSession) -> u32 {
    // SAFETY: valid session pointer.
    unsafe { &*session }.session.on_screen() as u32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_set_on_screen(session: *mut PrismSession, chars: u32) {
    // SAFETY: valid session pointer.
    unsafe { &mut *session }
        .session
        .set_on_screen(chars as usize);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_key(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    physical: u32,
    lang: u32,
    out: *mut PrismAction,
) {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &mut *session) };
    let action = guard(None, || {
        let ch = char::from_u32(physical)?;
        Some(s.session.key(ch, lang_of(lang), &e.settings, &e.learned))
    });
    let action = action.unwrap_or(Action {
        kind: ActionKind::None,
        lang: Lang::Latin,
        text: String::new(),
        delete: None,
        pass_key: true,
        on_screen_after: None,
    });
    write_action(s, &action, out);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_undo(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    out: *mut PrismAction,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &mut *session) };
    match guard(None, || s.session.undo(&e.settings)) {
        Some(action) => {
            write_action(s, &action, out);
            true
        }
        None => false,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_applied(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
) {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&mut *engine, &mut *session) };
    guard((), || {
        if let Some(keys) = s.session.applied() {
            e.learned.record(&keys);
            e.save_learned();
            e.stamps = stamps();
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_event_fd(engine: *mut PrismEngine) -> i32 {
    // SAFETY: valid engine pointer.
    unsafe { &*engine }.ai.fd
}

/// Finds a program next to the addon: `<prefix>/lib/.../libprismtype.so` -> `<prefix>/bin`.
pub(crate) fn sibling_binary(name: &str) -> PathBuf {
    let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };
    let addr = sibling_binary as *const libc::c_void;
    // SAFETY: dladdr fills `info` for an address inside this library.
    if unsafe { libc::dladdr(addr, &mut info) } != 0 && !info.dli_fname.is_null() {
        // SAFETY: dladdr returns a NUL-terminated path.
        let lib = PathBuf::from(
            unsafe { CStr::from_ptr(info.dli_fname) }
                .to_string_lossy()
                .into_owned(),
        );
        for up in [2, 3] {
            let mut dir = lib.clone();
            for _ in 0..up {
                dir.pop();
            }
            let candidate = dir.join("bin").join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from(name)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_ai_start(
    engine: *mut PrismEngine,
    preset: *const c_char,
    text: *const c_char,
    source: *const c_char,
    result: *const c_char,
) -> u64 {
    // SAFETY: valid pointers from the addon.
    let (e, preset, text, source, result) = unsafe {
        (
            &mut *engine,
            str_arg(preset),
            str_arg(text),
            str_arg(source),
            str_arg(result),
        )
    };
    guard(0, || {
        let id = e.next_id;
        e.next_id += 1;
        let mut command = Command::new(sibling_binary("prism-type-gui"));
        command.args(["popup", "--preset", preset, "--source", source]);
        if !result.is_empty() {
            command.args(["--result", result]);
        }
        let child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return 0 };
        let queue = Arc::clone(&e.ai);
        let text = text.to_string();
        std::thread::spawn(move || {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let mut out = String::new();
            if let Some(mut stdout) = child.stdout.take() {
                let _ = stdout.read_to_string(&mut out);
            }
            let _ = child.wait();
            let reply = serde_json::from_str::<serde_json::Value>(out.trim()).ok();
            let applied = reply
                .as_ref()
                .and_then(|v| v["text"].as_str())
                .filter(|_| reply.as_ref().is_some_and(|v| v["action"] == "apply"));
            queue.push(Reply {
                id,
                apply: applied.is_some(),
                text: applied.unwrap_or_default().to_string(),
            });
        });
        id
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_ai_poll(
    engine: *mut PrismEngine,
    id: *mut u64,
    apply: *mut bool,
    text: *mut *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let e = unsafe { &mut *engine };
    let mut drained = 0u64;
    // SAFETY: reading the eventfd counter we own; nonblocking.
    unsafe { libc::read(e.ai.fd, (&mut drained as *mut u64).cast(), 8) };
    let Some(reply) = e.ai.replies.lock().unwrap().pop_front() else {
        return false;
    };
    e.reply_text = CString::new(reply.text).unwrap_or_default();
    // SAFETY: the caller passes valid out pointers.
    unsafe {
        id.write(reply.id);
        apply.write(reply.apply);
        text.write(e.reply_text.as_ptr());
    }
    true
}
