mod daemon;
mod uninstall;

use std::io::{IsTerminal, Read, Write};

use prism_ai::{TaskRequest, catalog, download};
use prism_config::{Config, paths};
use prism_core::{KoreanLayout, LatinLayout, Layouts, hangul};

const USAGE: &str = "\
Prism Type: automations for writing and offline English/Korean/Japanese auto-conversion.

Usage: prism-type <command> [options]

Writing (reads stdin when TEXT is omitted):
  automations [--profile NAME]   List a profile's automations (the global one by default)
  run NAME [TEXT]                Run an automation, e.g. `prism-type run grammar`
  NAME [TEXT]                    The same, when no command has that name
  run -p PROMPT [TEXT]           Run a one-off prompt; {text} marks the text
      Options: --profile NAME uses that profile's automations and settings
               -r MODEL uses another model (its name in Settings,
                  or PROVIDER[:MODEL] such as local:gemma.gguf)
               -o ORIGINAL explains the changes from ORIGINAL to TEXT
               -i INSTRUCTION answers an automation that asks,
                  such as Instruction: `run instruction -i \"fix typos\"`
               -v NAME=VALUE sets a variable it starts with

Conversion:
  convert [--latin ID] [--korean ID] TEXT
      Flip text typed in the wrong mode between English and Korean,
      e.g. `dkssud` -> `안녕`
  layouts                        List keyboard layout ids

Models:
  model list                     Show downloaded local models
  model pull LINK                Download a GGUF file by https:// link
  model rm FILE                  Delete a local model

Service:
  daemon                         Run the AI daemon in the foreground
  status                         Show daemon status
  stop                           Stop the daemon and free model memory
  config path|show|init          Show or create the config file
  purge [--yes]                  Delete all settings, learned words, and models
  uninstall [--purge] [--yes]    Remove a user-local install (from `make install`)
";

fn fail(message: impl std::fmt::Display) -> ! {
    eprintln!("prism-type: {message}");
    std::process::exit(1);
}

fn read_text(rest: &[String]) -> String {
    if !rest.is_empty() {
        return rest.join(" ");
    }
    if std::io::stdin().is_terminal() {
        eprintln!("(reading text from stdin, end with Ctrl+D)");
    }
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .unwrap_or_else(|e| fail(e));
    text
}

fn writing(preset: Option<&str>, args: &[String]) {
    let mut req = TaskRequest {
        preset: preset.unwrap_or_default().to_string(),
        ..Default::default()
    };
    let mut rest = Vec::new();
    let mut events = false;
    let mut input_line = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .unwrap_or_else(|| fail(format!("{arg} needs a value")))
        };
        match arg.as_str() {
            "--events" => events = true,
            "-p" | "--prompt" => req.prompt = Some(value()),
            "--profile" => req.profile = Some(value()),
            "-r" | "--route" => req.route = Some(value()),
            "-o" | "--original" => req.original = Some(value()),
            "-i" | "--instruction" => req.instruction = Some(value()),
            "-v" | "--value" => {
                let pair = value();
                let Some((name, v)) = pair.split_once('=') else {
                    fail(format!("{arg} needs NAME=VALUE"));
                };
                req.values.push((name.trim().to_string(), v.to_string()));
            }
            // The addon passes the instruction and a snippet's values as the
            // first line of stdin, a JSON object, where other users can't
            // read them as arguments.
            "--input-line" => input_line = true,
            _ => rest.push(arg.clone()),
        }
    }
    if req.preset.is_empty() && req.prompt.is_none() {
        let Some((name, others)) = rest.split_first() else {
            fail("run needs an automation's name or -p PROMPT. See `prism-type automations`.");
        };
        req.preset = name.clone();
        rest = others.to_vec();
    }
    let profile = Config::load_or_default().profile_named(req.profile.as_deref());
    if req.prompt.is_none() && profile.automation(&req.preset).is_none() {
        fail(format!(
            "no automation named \"{}\". See `prism-type automations`.",
            req.preset
        ));
    }
    req.text = read_text(&rest);
    if input_line {
        let (line, text) = req.text.split_once('\n').unwrap_or((req.text.as_str(), ""));
        let input: serde_json::Value = serde_json::from_str(line)
            .unwrap_or_else(|e| fail(format!("the input line is no JSON: {e}")));
        if let Some(instruction) = input["instruction"].as_str().filter(|i| !i.is_empty()) {
            req.instruction = Some(instruction.to_string());
        }
        let values: Vec<(String, String)> =
            serde_json::from_value(input["values"].clone()).unwrap_or_default();
        req.values.extend(values);
        req.text = text.to_string();
    }
    if events {
        run_with_events(req);
        return;
    }
    let mut stdout = std::io::stdout();
    let tty = stdout.is_terminal();
    let result = prism_ipc::run(req, |delta| {
        if tty {
            let _ = stdout.write_all(delta.as_bytes());
            let _ = stdout.flush();
        }
        true
    })
    .unwrap_or_else(|e| fail(e));
    if tty {
        println!();
        eprintln!(
            "[{} · {} · {} ms]",
            result.provider, result.model, result.elapsed_ms
        );
    } else {
        print!("{}", result.text);
    }
}

/// Prints JSON lines: `{"delta":…}` while streaming, then `{"done":…}` or
/// `{"error":…}`. Used by the fcitx5 addon. A closed stdout cancels.
fn run_with_events(req: TaskRequest) {
    let mut stdout = std::io::stdout();
    let mut emit = |value: serde_json::Value| {
        writeln!(stdout, "{value}")
            .and_then(|_| stdout.flush())
            .is_ok()
    };
    let result = prism_ipc::run(req, |delta| emit(serde_json::json!({ "delta": delta })));
    match result {
        Ok(done) => {
            emit(serde_json::json!({ "done": done }));
        }
        Err(e) => {
            emit(serde_json::json!({ "error": e }));
            std::process::exit(1);
        }
    }
}

/// How a trigger starts its automation, for the list.
fn started_by(trigger: &prism_config::automation::Trigger) -> String {
    use prism_config::automation::On;
    match &trigger.on {
        On::Snippet { text, .. } => text.trim().to_string(),
        On::Hotkey { keys } => keys.trim().to_string(),
        On::Key { keys } => format!("key {}", keys.join(" ")),
        On::Panel => "panel".into(),
        On::Program { program } if program.trim().is_empty() => "any program".into(),
        On::Program { program } => format!("program {}", program.trim()),
    }
}

fn detected_layouts() -> Layouts {
    Layouts {
        latin: LatinLayout::Qwerty,
        korean: prism_config::fcitx_hangul_layout(),
        kana: None,
    }
}

fn convert(args: &[String]) {
    let profile = Config::load_or_default().global_profile();
    let mut layouts =
        Config::core_settings(detected_layouts(), Default::default(), &profile).layouts;
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--latin" => {
                let id = it
                    .next()
                    .unwrap_or_else(|| fail("--latin needs a layout id"));
                layouts.latin = LatinLayout::from_id(id)
                    .unwrap_or_else(|| fail(format!("unknown layout {id}")));
            }
            "--korean" => {
                let id = it
                    .next()
                    .unwrap_or_else(|| fail("--korean needs a layout id"));
                layouts.korean = match id.as_str() {
                    // fcitx5-semoe's keyboard, read from its files.
                    "semoe" => prism_config::semoe_layout().unwrap_or_else(|e| fail(e)),
                    _ => KoreanLayout::from_id(id)
                        .unwrap_or_else(|| fail(format!("unknown layout {id}"))),
                };
            }
            _ => rest.push(arg.clone()),
        }
    }
    let text = read_text(&rest);
    println!("{}", convert_text(&text, layouts));
}

/// Flips each run of Latin or Hangul letters to the other script.
fn convert_text(text: &str, layouts: Layouts) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let mut run_is_hangul = false;
    let flush = |run: &mut String, hangul_run: bool, out: &mut String| {
        if run.is_empty() {
            return;
        }
        if hangul_run {
            out.push_str(&layouts.latin.text(&layouts.korean.decompose(run)));
        } else {
            out.push_str(&layouts.korean.compose(&layouts.latin.keys_for(run)).text);
        }
        run.clear();
    };
    for c in text.chars() {
        let is_hangul = hangul::is_hangul(c);
        if is_hangul || c.is_ascii_alphabetic() {
            if !run.is_empty() && is_hangul != run_is_hangul {
                flush(&mut run, run_is_hangul, &mut out);
            }
            run_is_hangul = is_hangul;
            run.push(c);
        } else {
            flush(&mut run, run_is_hangul, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, run_is_hangul, &mut out);
    out
}

fn model(args: &[String]) {
    match args.first().map(String::as_str) {
        Some("list") | None => {
            let config = Config::load_or_default();
            let used: Vec<_> = config
                .models
                .iter()
                .filter(|m| m.kind == prism_config::ModelKind::Local)
                .filter_map(|m| catalog::resolve(&m.model))
                .collect();
            for (path, bytes) in catalog::files() {
                let mark = if used.contains(&path) { "*" } else { " " };
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                println!("{mark} {name}  {}", catalog::human_size(bytes));
            }
            println!("\nModels are stored in {}", paths::models_dir().display());
        }
        Some("pull") => {
            let link = args
                .get(1)
                .unwrap_or_else(|| fail("model pull needs a link to a .gguf file"));
            let link = download::Link::parse(link).unwrap_or_else(|e| fail(e));
            eprintln!("Downloading {} from {}", link.file, link.url);
            let mut last = u64::MAX;
            download::download_link(&link, |done, total| {
                // Percent, or every 64 MB when the size is unknown.
                let shown = (done * 100).checked_div(total).unwrap_or(done >> 26);
                if shown != last {
                    last = shown;
                    match total {
                        0 => eprint!("\r{}", catalog::human_size(done)),
                        _ => eprint!(
                            "\r{shown:3}%  {} / {}",
                            catalog::human_size(done),
                            catalog::human_size(total)
                        ),
                    }
                }
                true
            })
            .unwrap_or_else(|e| fail(e));
            eprintln!(
                "\nSaved to {}\nUse it by adding a local model with {} in Settings → Models.",
                link.path().display(),
                link.file
            );
        }
        Some("rm") => {
            let name = args
                .get(1)
                .unwrap_or_else(|| fail("model rm needs a file name"));
            let (path, _) = catalog::files()
                .into_iter()
                .find(|(p, _)| p.file_name().is_some_and(|n| n == name.as_str()))
                .unwrap_or_else(|| fail(format!("no model file named {name}")));
            download::remove_file(&path).unwrap_or_else(|e| fail(e));
            println!("Removed {}", path.display());
        }
        Some(other) => fail(format!("unknown model command {other}")),
    }
}

fn confirm(question: &str, yes: bool) -> bool {
    if yes {
        return true;
    }
    eprint!("{question} [y/N] ");
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    matches!(answer.trim(), "y" | "Y" | "yes")
}

pub fn purge(yes: bool) {
    let dirs: Vec<_> = paths::owned_dirs()
        .into_iter()
        .filter(|d| d.exists())
        .collect();
    if dirs.is_empty() {
        println!("Nothing to purge.");
        return;
    }
    println!("This deletes:");
    for d in &dirs {
        println!("  {}", d.display());
    }
    if !confirm("Continue?", yes) {
        return;
    }
    if let Some(mut s) = prism_ipc::connect_existing() {
        let _ = prism_ipc::send(&mut s, &prism_ipc::Request::Shutdown);
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    for d in dirs {
        if let Err(e) = std::fs::remove_dir_all(&d) {
            eprintln!("{}: {e}", d.display());
        }
    }
    println!("Done.");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (command, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => {
            print!("{USAGE}");
            return;
        }
    };
    let yes = rest.iter().any(|a| a == "--yes" || a == "-y");
    match command {
        "run" => writing(None, rest),
        "automations" | "presets" => {
            let config = Config::load_or_default();
            let name = rest
                .iter()
                .position(|a| a == "--profile")
                .and_then(|i| rest.get(i + 1));
            let profile = config.profile_named(name.map(String::as_str));
            println!("Profile: {}\n", profile.name);
            for a in &profile.automations {
                let starts: Vec<String> = a.triggers.iter().map(started_by).collect();
                println!(
                    "{:16} {:22} {}{}",
                    a.name,
                    a.output().label(),
                    if starts.is_empty() {
                        "-".to_string()
                    } else {
                        starts.join(", ")
                    },
                    if a.enabled { "" } else { "  (off)" }
                );
            }
        }
        "convert" => convert(rest),
        "layouts" => {
            for l in LatinLayout::ALL {
                println!("latin   {:20} {}", l.id(), l.label());
            }
            for l in KoreanLayout::ALL {
                println!("korean  {:20} {}", l.id(), l.label());
            }
            if let Ok(l) = prism_config::semoe_layout() {
                println!("korean  {:20} {}", l.id(), l.label());
            }
        }
        "model" => model(rest),
        "daemon" => daemon::run().unwrap_or_else(|e| fail(e)),
        "status" => match prism_ipc::connect_existing() {
            None => println!("daemon: not running (starts on demand)"),
            Some(_) => match prism_ipc::call(&prism_ipc::Request::Status, |_| true) {
                Ok(prism_ipc::Event::Status(s)) => {
                    println!("daemon: running (pid {}, v{})", s.pid, s.version);
                    println!(
                        "local model: {}",
                        s.local_model.as_deref().unwrap_or("not loaded")
                    );
                    println!("active requests: {}", s.active_requests);
                }
                other => println!("{other:?}"),
            },
        },
        "stop" => match prism_ipc::connect_existing() {
            Some(mut s) => {
                let _ = prism_ipc::send(&mut s, &prism_ipc::Request::Shutdown);
                println!("daemon stopped");
            }
            None => println!("daemon: not running"),
        },
        "config" => match rest.first().map(String::as_str) {
            Some("path") | None => println!("{}", paths::config_file().display()),
            Some("show") => {
                let config = Config::load().unwrap_or_else(|e| fail(e));
                print!("{}", toml_string(&config));
            }
            Some("init") => {
                if paths::config_file().exists() {
                    fail(format!("{} already exists", paths::config_file().display()));
                }
                Config::default().save().unwrap_or_else(|e| fail(e));
                println!("wrote {}", paths::config_file().display());
            }
            Some(other) => fail(format!("unknown config command {other}")),
        },
        "purge" => purge(yes),
        "uninstall" => uninstall::run(rest.iter().any(|a| a == "--purge"), yes),
        "-h" | "--help" | "help" => print!("{USAGE}"),
        "-V" | "--version" => println!("prism-type {}", env!("CARGO_PKG_VERSION")),
        other
            if Config::load_or_default()
                .global_profile()
                .automation(other)
                .is_some() =>
        {
            writing(Some(other), rest)
        }
        other => fail(format!("unknown command {other}. See prism-type --help")),
    }
}

fn toml_string(config: &Config) -> String {
    config.to_toml().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_mixed_text() {
        let l = Layouts::default();
        assert_eq!(convert_text("dkssud, 세상!", l), "안녕, tptkd!");
    }
}
