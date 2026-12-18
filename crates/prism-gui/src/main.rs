mod fonts;
mod i18n;
mod keys;
mod popup;
#[cfg(feature = "screenshot")]
mod screenshot;
mod settings;
mod theme;
mod worker;

use std::io::{IsTerminal, Read};
use std::sync::{Arc, Mutex};

use eframe::egui;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn boxed<A: eframe::App + 'static>(app: A) -> Box<dyn eframe::App> {
    #[cfg(feature = "screenshot")]
    if let Ok(path) = std::env::var("PRISM_GUI_SCREENSHOT") {
        return Box::new(screenshot::Capture {
            inner: app,
            path,
            started: std::time::Instant::now(),
            requested: false,
        });
    }
    Box::new(app)
}

fn japanese_first(config: &prism_config::Config) -> bool {
    config.global_profile().assistant.your_language() == "Japanese"
}

fn options(app_id: &str, size: [f32; 2], always_on_top: bool) -> eframe::NativeOptions {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Prism Type")
        .with_app_id(app_id)
        .with_inner_size(size)
        .with_min_inner_size([360.0, 220.0]);
    if always_on_top {
        viewport = viewport.with_always_on_top();
    }
    eframe::NativeOptions {
        viewport,
        ..Default::default()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = if args.first().map(String::as_str) == Some("popup") {
        let preset = arg(&args, "--preset").unwrap_or_default();
        let profile_name = arg(&args, "--profile");
        let finished = arg(&args, "--result");
        let source = arg(&args, "--source").unwrap_or_else(|| "none".into());
        let mut text = arg(&args, "--text").unwrap_or_default();
        if text.is_empty() && !std::io::stdin().is_terminal() {
            let _ = std::io::stdin().read_to_string(&mut text);
        }
        // The addon passes the instruction typed so far and a snippet's
        // values as the first line of stdin, a JSON object.
        let mut given = popup::Given::default();
        if args.iter().any(|a| a == "--input-line")
            && let Some((line, rest)) = text.split_once('\n')
        {
            let input: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
            given.instruction = input["instruction"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            given.values = serde_json::from_value(input["values"].clone()).unwrap_or_default();
            text = rest.to_string();
        }
        let decision = Arc::new(Mutex::new(None));
        let config = prism_config::Config::load_or_default();
        i18n::init(&config.ui_language);
        let japanese = japanese_first(&config);
        let app = popup::Popup::new(
            config.profile_named(profile_name.as_deref()),
            &preset,
            &source,
            text,
            given,
            finished,
            Arc::clone(&decision),
        );
        let result = eframe::run_native(
            "Prism Type",
            options("prism-type-popup", [580.0, 380.0], true),
            Box::new(move |cc| {
                fonts::install(&cc.egui_ctx, japanese);
                theme::install(&cc.egui_ctx);
                Ok(boxed(app))
            }),
        );
        let decision = decision.lock().unwrap().take();
        println!(
            "{}",
            decision.unwrap_or_else(|| r#"{"action":"cancel"}"#.into())
        );
        result
    } else if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        println!("Usage: prism-type-gui              Open the editor and settings");
        println!(
            "       prism-type-gui popup [--profile NAME] [--preset NAME] [--source SOURCE] [--text TEXT] [--result TEXT]"
        );
        return;
    } else {
        let config = prism_config::Config::load_or_default();
        i18n::init(&config.ui_language);
        let japanese = japanese_first(&config);
        eframe::run_native(
            "Prism Type",
            options("prism-type", [780.0, 640.0], false),
            Box::new(move |cc| {
                fonts::install(&cc.egui_ctx, japanese);
                theme::install(&cc.egui_ctx);
                Ok(boxed(settings::Settings::new()))
            }),
        )
    };
    if let Err(e) = result {
        eprintln!("prism-type-gui: {e}");
        std::process::exit(1);
    }
}
