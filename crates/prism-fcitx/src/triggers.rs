//! What starts automations: keys, the palette, a program's focus, and
//! snippets typed where their conditions hold.

use std::collections::HashMap;
use std::ffi::{CString, c_char};
use std::time::{Duration, Instant};

use prism_config::automation::{Automation, Condition, On, Test};
use prism_config::automation::{Typed, combo_keys};
use prism_config::{Config, Profile, lang_code};
use prism_core::combo::Step;
use prism_core::{Lang, Layouts, Settings};

use crate::{PrismEngine, PrismSession, field_kinds, guard, str_arg};

/// An automation doesn't start again this soon when focus comes into its
/// program, so two that send focus back and forth can't go on forever.
const PROGRAM_AGAIN_AFTER: Duration = Duration::from_secs(1);

/// Fields kept with their snippets before they are built afresh.
const MAX_FIELDS: usize = 64;

/// Where something starts: the variables trigger conditions test, which
/// the run gets too.
pub(crate) struct Place {
    program: String,
    field: String,
    mode: Option<Lang>,
}

impl Place {
    /// `lang` is a `Lang` code, or -1 for an input method of no known language.
    fn new(program: &str, caps: u64, lang: i32) -> Self {
        Place {
            program: program.to_string(),
            field: field_kinds(caps).join(" "),
            mode: u32::try_from(lang).ok().and_then(Lang::from_code),
        }
    }

    fn values(&self) -> [(&'static str, &str); 3] {
        [
            ("program", &self.program),
            ("field", &self.field),
            ("mode", self.mode.map_or("", lang_code)),
        ]
    }

    pub(crate) fn holds(&self, when: &[Condition]) -> bool {
        when.iter().all(|c| {
            let name = c.value.trim();
            let known = self.values().into_iter().find(|(n, _)| *n == name);
            c.holds(known.map_or("", |(_, value)| value), &c.to)
        })
    }

    /// The same for a snippet, whose field is known before it is typed but
    /// not the input mode.
    fn holds_for_snippet(&self, when: &[Condition]) -> bool {
        when.iter().all(|c| c.value.trim() != "mode") && self.holds(when)
    }
}

type Tables = HashMap<char, prism_core::Snippets>;

/// The snippets of fields in profiles where some have conditions, built once
/// for each field. The ones in use sit in the profile's settings.
#[derive(Default)]
pub(crate) struct FieldSnippets {
    built: HashMap<(usize, String, u64), Tables>,
    /// For each profile that has such snippets, the field whose snippets
    /// its settings hold.
    shown: HashMap<usize, Option<(String, u64)>>,
}

impl FieldSnippets {
    pub(crate) fn new(profiles: &[Profile]) -> Self {
        let conditional = |p: &Profile| {
            p.snippets.enabled
                && (p.automations.iter().filter(|a| a.enabled))
                    .any(|a| a.snippets().any(|(_, trigger)| !trigger.when.is_empty()))
        };
        FieldSnippets {
            built: HashMap::new(),
            shown: (profiles.iter().enumerate())
                .filter(|(_, p)| conditional(p))
                .map(|(i, _)| (i, None))
                .collect(),
        }
    }

    /// Puts the field's snippets into the profile's settings. Called at
    /// every key, so it only compares while the field stays the same.
    pub(crate) fn show(
        &mut self,
        index: usize,
        profile: &Profile,
        settings: &mut Settings,
        program: &str,
        caps: u64,
    ) {
        let Some(shown) = self.shown.get_mut(&index) else {
            return;
        };
        if matches!(shown, Some((p, c)) if p == program && *c == caps) {
            return;
        }
        if self.built.len() >= MAX_FIELDS {
            self.built.clear();
        }
        let before = std::mem::take(&mut settings.snippets);
        if let Some((program, caps)) = shown.replace((program.to_string(), caps)) {
            self.built.insert((index, program, caps), before);
        }
        settings.snippets = self
            .built
            .remove(&(index, program.to_string(), caps))
            .unwrap_or_else(|| {
                let place = Place::new(program, caps, -1);
                profile.typed_snippets(&|trigger| place.holds_for_snippet(&trigger.when))
            });
    }
}

/// The program focus came into last, and what its triggers started.
#[derive(Default)]
pub(crate) struct Programs {
    last: String,
    started: HashMap<(usize, String), Instant>,
}

impl Programs {
    /// Whether focus came into `program` from another one. Our own windows
    /// and clients without a name are not somewhere else.
    fn entered(&mut self, program: &str) -> bool {
        if program.is_empty() || program.starts_with("prism-type") || program == self.last {
            return false;
        }
        self.last = program.to_string();
        true
    }
}

/// The first automation of the profile that starts in this program.
fn started_in<'a>(profile: &'a Profile, place: &Place) -> Option<&'a Automation> {
    let matches = |pattern: &str| {
        pattern.trim().is_empty()
            || Condition {
                test: Test::Matches,
                ..Condition::default()
            }
            .holds(&place.program, pattern)
    };
    // A list popping up with the focus helps nobody.
    let mut able = profile
        .automations
        .iter()
        .filter(|a| a.enabled && !a.stands_alone());
    able.find(|a| {
        a.triggers.iter().any(|t| {
            matches!(&t.on, On::Program { program } if matches(program)) && place.holds(&t.when)
        })
    })
}

/// The automations the palette lists there, never one that opens it or is
/// the switch key.
fn listed<'a>(profile: &'a Profile, place: &'a Place) -> impl Iterator<Item = &'a Automation> {
    profile
        .automations
        .iter()
        .filter(|a| profile.assistant.enabled && a.enabled && !a.stands_alone())
        .filter(|a| {
            a.triggers
                .iter()
                .any(|t| t.on == On::Panel && place.holds(&t.when))
        })
}

/// The start variables, then the values typed with a snippet (a JSON array
/// of pairs), which win over them.
fn start_values(place: &Place, typed: &str) -> String {
    let typed: Vec<(String, String)> = serde_json::from_str(typed).unwrap_or_default();
    let all: Vec<(String, String)> = place
        .values()
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .chain(typed)
        .collect();
    serde_json::to_string(&all).unwrap_or_default()
}

/// Whether hotkey `index` may start what it does in this field: the
/// conditions of its trigger hold. `lang` is the language of the input
/// method in use, or -1.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hotkey_holds(
    engine: *mut PrismEngine,
    index: u32,
    program: *const c_char,
    caps: u64,
    lang: i32,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&*engine, str_arg(program)) };
    guard(false, || {
        e.hotkeys
            .get(index as usize)
            .is_some_and(|h| h.when.is_empty() || Place::new(program, caps, lang).holds(&h.when))
    })
}

/// A combo of one profile.
pub(crate) struct Combo {
    profile: usize,
    /// The automation it starts, and what the addon starts it by.
    name: String,
    start: String,
    /// Physical keys without Shift, sorted.
    keys: Vec<char>,
    when: Vec<Condition>,
}

impl Combo {
    /// The combos of every profile, in the order of the automations.
    pub(crate) fn all(config: &Config, layouts: &Layouts) -> Vec<Combo> {
        let mut all = Vec::new();
        for (profile, p) in config.profiles.iter().enumerate() {
            if !config.enabled || !p.assistant.enabled {
                continue;
            }
            for a in p.automations.iter().filter(|a| a.enabled) {
                for (keys, trigger) in a.combos() {
                    all.extend(combo_keys(keys, layouts).map(|keys| Combo {
                        profile,
                        name: a.name.clone(),
                        start: a.start_name().to_string(),
                        keys,
                        when: trigger.when.clone(),
                    }));
                }
            }
        }
        all
    }
}

/// What the addon does with a key, as `prism_combo_press` returns it.
fn step_code(e: &PrismEngine, s: &mut PrismSession, step: Step) -> u32 {
    match step {
        Step::Pass => 0,
        Step::Hold => 1,
        Step::Swallow => 2,
        Step::Fire(n) => {
            let Some(combo) = e.combos.get(n) else {
                return 2;
            };
            s.combo_action = CString::new(combo.start.as_str()).unwrap_or_default();
            s.combo_text = CString::default();
            // Text that needs no run is typed at once.
            let automation = e.config.profiles.get(combo.profile);
            let automation = automation.and_then(|p| p.automation(&combo.name));
            if let Some(Typed::Text(text)) =
                automation.filter(|a| !a.stands_alone()).map(|a| a.typed())
            {
                let now = e.profiles.first().map(|p| (p.clock)()).unwrap_or_default();
                let text = prism_core::snippet::render(&text, &now);
                s.combo_text = CString::new(text).unwrap_or_default();
            }
            3
        }
    }
}

/// A key went down in a field whose profile is selected: what combos make
/// of it (`PRISM_COMBO_*`). `physical` is 0 for a key no combo can use here.
/// With `flush` the keys held back are typed before this one.
///
/// # Safety
/// `engine` and `session` must be valid pointers from this library, `flush`
/// a valid pointer, and `program` a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_combo_press(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    physical: u32,
    program: *const c_char,
    caps: u64,
    lang: i32,
    flush: *mut bool,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (e, s, program) = unsafe { (&*engine, &mut *session, str_arg(program)) };
    let (flushed, code) = guard((false, 0), || {
        let key = char::from_u32(physical)
            .filter(|c| matches!(c, ' '..='~'))
            .map(|c| prism_core::layout::unshifted(c).unwrap_or(c));
        let mine = |c: &Combo| c.profile == e.current;
        // Most keys are in no combo, and need no conditions checked.
        let used = key.is_some_and(|k| e.combos.iter().any(|c| mine(c) && c.keys.contains(&k)));
        let place = used.then(|| Place::new(program, caps, lang));
        let here: Vec<(usize, &[char])> = (e.combos.iter().enumerate())
            .filter(|(_, c)| mine(c) && place.as_ref().is_some_and(|p| p.holds(&c.when)))
            .map(|(n, c)| (n, c.keys.as_slice()))
            .collect();
        let (flushed, step) = s.combo.press(key, here.iter().copied());
        (flushed, step_code(e, s, step))
    });
    // SAFETY: a valid pointer from the addon.
    unsafe { *flush = flushed };
    code
}

/// A key went up (`physical`), or with 0 the delay is over: like
/// `prism_combo_press`.
///
/// # Safety
/// `engine` and `session` must be valid pointers from this library, and
/// `flush` a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_combo_release(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    physical: u32,
    flush: *mut bool,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &mut *session) };
    let (flushed, code) = guard((false, 0), || {
        let (flushed, step) = match char::from_u32(physical) {
            Some('\0') | None => s.combo.end(),
            Some(c) => s
                .combo
                .release(prism_core::layout::unshifted(c).unwrap_or(c)),
        };
        (flushed, step_code(e, s, step))
    });
    // SAFETY: a valid pointer from the addon.
    unsafe { *flush = flushed };
    code
}

/// Forgets the combo keys of a field that lost focus. True when some were
/// held back.
///
/// # Safety
/// `session` must be a valid pointer from this library.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_combo_clear(session: *mut PrismSession) -> bool {
    // SAFETY: a valid pointer from the addon.
    let s = unsafe { &mut *session };
    guard(false, || s.combo.clear())
}

/// The automation the last combo starts, "" for the palette, `SWITCH_KEY` for
/// the switch key. `text` gets
/// what it types when it only types text, else "". Both are valid until the
/// next combo.
///
/// # Safety
/// `session` must be a valid pointer from this library, and `text` a valid
/// pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_combo_action(
    session: *mut PrismSession,
    text: *mut *const c_char,
) -> *const c_char {
    // SAFETY: valid pointers from the addon.
    let s = unsafe { &*session };
    unsafe { *text = s.combo_text.as_ptr() };
    s.combo_action.as_ptr()
}

/// How long a combo key waits for the others in the selected profile, in
/// milliseconds; 0 when the profile has no combos.
///
/// # Safety
/// `engine` must be a valid pointer from this library.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_combo_ms(engine: *mut PrismEngine) -> u32 {
    // SAFETY: a valid pointer from the addon.
    let e = unsafe { &*engine };
    guard(0, || {
        if !e.combos.iter().any(|c| c.profile == e.current) {
            return 0;
        }
        e.current_profile()
            .map_or(0, |p| p.assistant.combo_ms.clamp(10, 1000))
    })
}

/// Lists the automations the palette offers in this field and returns how
/// many. `prism_engine_palette_name` names them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_palette(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
    lang: i32,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&mut *engine, str_arg(program)) };
    guard(0, || {
        let place = Place::new(program, caps, lang);
        let names = e.current_profile().map(|p| {
            listed(p, &place)
                .map(|a| CString::new(a.name.as_str()).unwrap_or_default())
                .collect()
        });
        e.palette = names.unwrap_or_default();
        e.palette.len() as u32
    })
}

/// A name of the last `prism_engine_palette`. Valid until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_palette_name(
    engine: *mut PrismEngine,
    index: u32,
) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.palette
        .get(index as usize)
        .map_or(c"".as_ptr(), |name| name.as_ptr())
}

/// Focus settled in a field of `program`. Selects its profile and returns
/// the automation to start because focus came from another program, or NULL.
/// Valid until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_program_trigger(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
    lang: i32,
) -> *const c_char {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&mut *engine, str_arg(program)) };
    let found = guard(None, || {
        if !e.programs.entered(program) {
            return None;
        }
        let i = e.select(program, caps)?;
        let profile = e.config.profiles.get(i).filter(|p| p.assistant.enabled)?;
        let name = &started_in(profile, &Place::new(program, caps, lang))?.name;
        let now = Instant::now();
        let started = &mut e.programs.started;
        started.retain(|_, at| now.duration_since(*at) < PROGRAM_AGAIN_AFTER);
        let key = (i, name.clone());
        if started.contains_key(&key) {
            return None;
        }
        started.insert(key, now);
        e.program_trigger = CString::new(name.as_str()).ok()?;
        Some(e.program_trigger.as_ptr())
    });
    found.unwrap_or(std::ptr::null())
}

/// The values a run starts with: `program`, `field`, and `mode` here, and
/// `typed`, the ones typed with a snippet (a JSON array of pairs, or "").
/// Valid until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_start_values(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
    lang: i32,
    typed: *const c_char,
) -> *const c_char {
    // SAFETY: valid pointers from the addon.
    let (e, program, typed) = unsafe { (&mut *engine, str_arg(program), str_arg(typed)) };
    guard(c"".as_ptr(), || {
        let values = start_values(&Place::new(program, caps, lang), typed);
        e.start_values = CString::new(values).unwrap_or_default();
        e.start_values.as_ptr()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_config::Config;
    use prism_core::{Langs, Layouts};

    const TERMINAL: u64 = 1 << 32;

    fn profile(automations: &str) -> Profile {
        let config = Config::parse(&format!(
            "[[profiles]]\nname = \"Default\"\n[profiles.assistant]\nenabled = true\n\
             [profiles.snippets]\nenabled = true\n{automations}"
        ))
        .unwrap();
        config.profiles[0].clone()
    }

    fn automation(name: &str, trigger: &str) -> String {
        format!(
            "[[profiles.automations]]\nname = \"{name}\"\n\
             [[profiles.automations.steps]]\ndo = \"reply\"\ntext = \"{name}\"\nshow = \"insert\"\n\
             [[profiles.automations.triggers]]\n{trigger}\n"
        )
    }

    fn when(value: &str, test: &str, to: &str) -> String {
        format!(
            "[[profiles.automations.triggers.when]]\nvalue = \"{value}\"\n\
             test = \"{test}\"\nto = \"{to}\""
        )
    }

    #[test]
    fn conditions_read_the_place() {
        let place = Place::new("foot", TERMINAL, 1);
        let condition = |value: &str, to: &str| Condition {
            value: value.into(),
            test: Test::Is,
            to: to.into(),
        };
        assert!(place.holds(&[]));
        assert!(place.holds(&[condition("program", "foot"), condition("mode", "ko")]));
        assert!(place.holds(&[condition("field", "terminal")]));
        assert!(!place.holds(&[condition("program", "foot"), condition("mode", "en")]));
        // A snippet can't wait for a mode.
        assert!(!place.holds_for_snippet(&[condition("mode", "ko")]));
        assert!(place.holds_for_snippet(&[condition("program", "foot")]));
    }

    #[test]
    fn the_palette_lists_what_has_a_panel_trigger() {
        let mut p = profile(&format!(
            "{}{}{}{}",
            automation("Everywhere", "on = \"panel\""),
            automation("Keys", "on = \"hotkey\"\nkeys = \"Control+Alt+k\""),
            automation(
                "Terminal",
                &format!("on = \"panel\"\n{}", when("field", "is", "terminal"))
            ),
            automation("Off", "on = \"panel\"")
                .replace("name = \"Off\"\n[", "name = \"Off\"\nenabled = false\n["),
        ));
        let names = |p: &Profile, caps| {
            listed(p, &Place::new("app", caps, 0))
                .map(|a| a.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&p, 0), ["Everywhere"]);
        assert_eq!(names(&p, TERMINAL), ["Everywhere", "Terminal"]);
        p.assistant.enabled = false;
        assert!(names(&p, 0).is_empty());
    }

    #[test]
    fn the_switch_key_stands_alone() {
        let config = Config::parse(
            "[[profiles]]\nname = \"Default\"\n[profiles.assistant]\nenabled = true\n\
             [[profiles.automations]]\nname = \"Switch\"\nsteps = [{ do = \"switch_key\" }]\n\
             triggers = [{ on = \"combo\", keys = [\"f\", \"j\"] }, { on = \"panel\" }]\n",
        )
        .unwrap();
        let all = Combo::all(&config, &Layouts::default());
        assert_eq!(all[0].start, prism_config::automation::SWITCH_KEY);
        assert_eq!(all[0].name, "Switch");
        assert_eq!(
            listed(&config.profiles[0], &Place::new("app", 0, 0)).count(),
            0
        );
    }

    #[test]
    fn the_palette_lists_and_starts_no_palette() {
        let palette = |trigger: &str| {
            format!(
                "[[profiles.automations]]\nname = \"Palette\"\n\
                 steps = [{{ do = \"palette\" }}]\ntriggers = [{{ {trigger} }}]\n"
            )
        };
        let place = Place::new("app", 0, 0);
        let p = profile(&format!(
            "{}{}",
            palette("on = \"panel\""),
            automation("Other", "on = \"panel\"")
        ));
        let names: Vec<_> = listed(&p, &place).map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Other"]);
        let p = profile(&format!(
            "{}{}",
            palette("on = \"program\""),
            automation("Other", "on = \"program\"")
        ));
        let started = started_in(&p, &place).map(|a| a.name.as_str());
        assert_eq!(started, Some("Other"));
    }

    #[test]
    fn a_program_starts_the_first_that_matches() {
        let p = profile(&format!(
            "{}{}",
            automation("Fox", "on = \"program\"\nprogram = \"fire.*\""),
            automation(
                "Korean",
                &format!("on = \"program\"\n{}", when("mode", "is", "ko"))
            ),
        ));
        let name = |program: &str, lang| {
            started_in(&p, &Place::new(program, 0, lang)).map(|a| a.name.as_str())
        };
        assert_eq!(name("Firefox", 1), Some("Fox"));
        assert_eq!(name("foot", 1), Some("Korean"));
        assert_eq!(name("foot", 0), None);
        // A pattern is over the whole name, like a rule's.
        assert_eq!(name("my-firefox", 0), None);
    }

    #[test]
    fn a_program_is_entered_once() {
        let mut programs = Programs::default();
        assert!(programs.entered("foot"));
        assert!(!programs.entered("foot"));
        // Our own window and nameless clients in between are no way out.
        assert!(!programs.entered("prism-type-popup"));
        assert!(!programs.entered(""));
        assert!(!programs.entered("foot"));
        assert!(programs.entered("firefox"));
        assert!(programs.entered("foot"));
    }

    #[test]
    fn snippets_follow_the_field_and_are_built_once() {
        let p = profile(&format!(
            "{}{}",
            automation(
                "work",
                &format!(
                    "on = \"snippet\"\ntext = \";sig\"\n{}",
                    when("program", "is", "mail")
                )
            ),
            automation("home", "on = \"snippet\"\ntext = \";sig\""),
        ));
        let mut settings =
            prism_config::Config::core_settings(Layouts::default(), Langs::default(), &p);
        let mut fields = FieldSnippets::new(std::slice::from_ref(&p));
        let mut sig = |program: &str| {
            fields.show(0, &p, &mut settings, program, 0);
            settings.snippets[&';'].text["sig"].clone()
        };
        assert_eq!(sig("mail"), "work");
        assert_eq!(sig("editor"), "home");
        assert_eq!(sig("mail"), "work");
        assert_eq!(fields.built.len(), 1);
        // A table that is there is taken as it is, not built again.
        for table in fields.built.values_mut() {
            table.clear();
        }
        fields.show(0, &p, &mut settings, "editor", 0);
        assert!(settings.snippets.is_empty());
        // Without conditions nothing is kept.
        let plain = profile(&automation("a", "on = \"snippet\"\ntext = \";a\""));
        assert!(FieldSnippets::new(&[plain]).shown.is_empty());
    }

    #[test]
    fn typed_values_come_after_the_start_variables() {
        let values = start_values(&Place::new("foot", TERMINAL, 2), r#"[["days","3"]]"#);
        assert_eq!(
            values,
            r#"[["program","foot"],["field","terminal"],["mode","ja"],["days","3"]]"#
        );
        assert!(start_values(&Place::new("", 0, -1), "").contains(r#"["mode",""]"#));
    }
}
