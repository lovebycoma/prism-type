mod daemon;
mod uninstall;

use std::io::{IsTerminal, Read, Write};

use prism_ai::{TaskRequest, catalog, download};
use prism_config::{Config, paths};
use prism_core::{KoreanLayout, LatinLayout, Layouts, hangul};

const USAGE: &str = "\
Prism Type: offline Korean/English auto-conversion and AI writing tools.

Usage: prism-type <command> [options]

Writing (reads stdin when TEXT is omitted):
  grammar [TEXT]                 Fix spelling, grammar, and spacing
  fluency [TEXT]                 Make the text read naturally
  rewrite [-p PRESET] [TEXT]     Rewrite with a preset or -i INSTRUCTION
  translate [-t LANG] [TEXT]     Translate (auto: Korean <-> English)
  explain [TEXT]                 Explain the text
  custom -p NAME|-i INSTRUCTION [TEXT]
      Common options: -r PROVIDER[:MODEL] to override the task's provider

Conversion:
  convert [--latin ID] [--korean ID] TEXT
      Fix text typed in the wrong mode, e.g. `dkssud` -> `안녕`
  layouts                        List keyboard layout ids

Models:
  model list                     Show local models and download state
  model pull ID                  Download a local model
  model rm ID                    Delete a local model
  models PROVIDER                List models a cloud provider offers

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

fn writing(task: &str, args: &[String]) {
    let mut req = TaskRequest {
        task: task.into(),
        ..Default::default()
    };
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .unwrap_or_else(|| fail(format!("{arg} needs a value")))
        };
        match arg.as_str() {
            "-p" | "--preset" => req.preset = Some(value()),
            "-i" | "--instruction" => req.instruction = Some(value()),
            "-t" | "--target" => req.target = Some(value()),
            "-r" | "--route" => req.route = Some(value()),
            "-o" | "--original" => req.original = Some(value()),
            _ => rest.push(arg.clone()),
        }
    }
    req.text = read_text(&rest);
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

fn detected_layouts() -> Layouts {
    Layouts {
        latin: LatinLayout::Qwerty,
        korean: prism_config::fcitx_hangul_layout(),
    }
}

fn convert(args: &[String]) {
    let config = Config::load_or_default();
    let mut layouts = config.core_settings(detected_layouts()).layouts;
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
                layouts.korean = KoreanLayout::from_id(id)
                    .unwrap_or_else(|| fail(format!("unknown layout {id}")));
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
            for m in catalog::MODELS {
                let state = if m.is_installed() { "installed" } else { "" };
                let active = if m.id == config.providers.local.model {
                    "*"
                } else {
                    " "
                };
                println!(
                    "{active} {:26} {:>8}  {:10} {}",
                    m.id,
                    catalog::human_size(m.bytes),
                    state,
                    m.label
                );
            }
            println!("\nModels are stored in {}", paths::models_dir().display());
        }
        Some("pull") => {
            let id = args
                .get(1)
                .unwrap_or_else(|| fail("model pull needs an id"));
            let m = catalog::find(id).unwrap_or_else(|| fail(format!("unknown model {id}")));
            eprintln!(
                "Downloading {} ({}) from {}",
                m.label,
                catalog::human_size(m.bytes),
                m.url()
            );
            let mut last = 0u64;
            download::download(m, |done, total| {
                let pct = done * 100 / total.max(1);
                if pct != last {
                    last = pct;
                    eprint!(
                        "\r{pct:3}%  {} / {}",
                        catalog::human_size(done),
                        catalog::human_size(total)
                    );
                }
                true
            })
            .unwrap_or_else(|e| fail(e));
            eprintln!("\nSaved to {}", m.path().display());
        }
        Some("rm") => {
            let id = args.get(1).unwrap_or_else(|| fail("model rm needs an id"));
            let m = catalog::find(id).unwrap_or_else(|| fail(format!("unknown model {id}")));
            download::remove(m).unwrap_or_else(|e| fail(e));
            println!("Removed {}", m.id);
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
        "grammar" | "fluency" | "rewrite" | "translate" | "explain" | "custom" => {
            writing(command, rest)
        }
        "run" => {
            let (task, rest) = rest
                .split_first()
                .unwrap_or_else(|| fail("run needs a task"));
            writing(task, rest);
        }
        "convert" => convert(rest),
        "layouts" => {
            for l in LatinLayout::ALL {
                println!("latin   {:20} {}", l.id(), l.label());
            }
            for l in KoreanLayout::ALL {
                println!("korean  {:20} {}", l.id(), l.label());
            }
        }
        "model" => model(rest),
        "models" => {
            let provider = rest
                .first()
                .unwrap_or_else(|| fail("models needs a provider"));
            match prism_ipc::call(
                &prism_ipc::Request::Models {
                    provider: provider.clone(),
                },
                |_| true,
            ) {
                Ok(prism_ipc::Event::Models { ids }) => ids.iter().for_each(|id| println!("{id}")),
                Ok(other) => fail(format!("unexpected reply: {other:?}")),
                Err(e) => fail(e),
            }
        }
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
        other => fail(format!("unknown command {other}. See prism-type --help")),
    }
}

fn toml_string(config: &Config) -> String {
    let mut redacted = config.clone();
    for name in ["openai", "anthropic", "mistral", "gemini"] {
        if let Some(c) = redacted.providers.cloud_mut(name)
            && !c.api_key.is_empty()
        {
            c.api_key = "<set>".into();
        }
    }
    toml::to_string_pretty(&redacted).unwrap_or_default()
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
