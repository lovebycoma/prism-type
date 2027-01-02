mod i18n;
mod keys;
mod popup;
mod settings;
mod worker;

use std::io::{IsTerminal, Read};

use iced::window;
use nokmagi as ui;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// What the program was started for.
enum Launch {
    Settings,
    Popup(Box<popup::Start>),
}

fn popup_start(args: &[String], config: &prism_config::Config) -> popup::Start {
    let mut text = arg(args, "--text").unwrap_or_default();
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
    popup::Start {
        profile: config.profile_named(arg(args, "--profile").as_deref()),
        // The addon still passes it by its older name.
        preset: arg(args, "--automation")
            .or_else(|| arg(args, "--preset"))
            .unwrap_or_default(),
        source: arg(args, "--source").unwrap_or_else(|| "none".into()),
        text,
        given,
        result: arg(args, "--result"),
    }
}

const SETTINGS_SIZE: (f32, f32) = (980.0, 720.0);
const POPUP_SIZE: (f32, f32) = (640.0, 440.0);

fn opened(result: iced::Result) {
    if let Err(e) = result {
        eprintln!("prism-type-gui: {e}");
        std::process::exit(1);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        println!("Usage: prism-type-gui              Open the settings");
        println!(
            "       prism-type-gui popup [--profile NAME] [--automation NAME] [--source SOURCE] [--text TEXT] [--result TEXT]"
        );
        return;
    }
    let config = prism_config::Config::load_or_default();
    ui::i18n::init(i18n::LANGUAGES, &config.ui_language);
    let launch = if args.first().map(String::as_str) == Some("popup") {
        Launch::Popup(Box::new(popup_start(&args, &config)))
    } else {
        Launch::Settings
    };
    match launch {
        Launch::Settings => opened(ui::run(
            iced::application(
                settings::Settings::new,
                settings::Settings::update,
                settings::Settings::view,
            )
            .title("Prism Type")
            .theme(settings::Settings::theme)
            .style(settings::Settings::style)
            .subscription(settings::Settings::subscription)
            .exit_on_close_request(false)
            .default_font(ui::regular())
            .window(ui::window("prism-type", SETTINGS_SIZE)),
            SETTINGS_SIZE,
            ui::Remote {
                key: settings::Msg::Key,
                scroll: |to| Some(settings::Settings::scroll_to(to)),
            },
        )),
        Launch::Popup(start) => {
            opened(ui::run(
                iced::application(
                    move || popup::Popup::new((*start).clone()),
                    popup::Popup::update,
                    popup::Popup::view,
                )
                .title("Prism Type")
                .theme(popup::Popup::theme)
                .subscription(popup::Popup::subscription)
                .default_font(ui::regular())
                .window(window::Settings {
                    level: window::Level::AlwaysOnTop,
                    ..ui::window("prism-type-popup", POPUP_SIZE)
                }),
                POPUP_SIZE,
                ui::Remote {
                    key: popup::Msg::Key,
                    scroll: |_| None,
                },
            ));
            // A window closed by its title bar gives no answer of its own.
            popup::cancel();
        }
    }
}
