mod i18n;
mod keys;
mod popup;
mod settings;
mod ui;
mod worker;

use std::io::{IsTerminal, Read};

use iced::{Size, window};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn options(app_id: &str, size: (f32, f32), on_top: bool) -> window::Settings {
    window::Settings {
        size: Size::new(size.0, size.1),
        min_size: Some(Size::new(360.0, 220.0)),
        level: if on_top {
            window::Level::AlwaysOnTop
        } else {
            window::Level::Normal
        },
        platform_specific: window::settings::PlatformSpecific {
            application_id: app_id.to_string(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// PRISM_GUI_SIZE=420x900, for screenshots of a narrow layout.
#[cfg(feature = "screenshot")]
fn screenshot_size(width: f32, height: f32) -> (f32, f32) {
    std::env::var("PRISM_GUI_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((width, height))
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

/// What the headless window can be told besides clicks and typed text:
/// a key press, and how far down to scroll.
#[cfg(feature = "screenshot")]
struct Remote<M> {
    key: fn(iced::keyboard::Event) -> M,
    scroll: fn(f32) -> Option<M>,
}

/// A key as PRISM_GUI_DO names it: `ctrl-alt-k`, `enter`, `shift-;`.
#[cfg(feature = "screenshot")]
fn key_press(name: &str) -> iced::keyboard::Event {
    use iced::keyboard::{Key, Location, Modifiers, key};
    let mut modifiers = Modifiers::empty();
    let mut parts: Vec<&str> = name.split('-').collect();
    let last = parts.pop().filter(|k| !k.is_empty()).unwrap_or("-");
    for part in parts {
        modifiers |= match part {
            "ctrl" => Modifiers::CTRL,
            "alt" => Modifiers::ALT,
            "shift" => Modifiers::SHIFT,
            _ => Modifiers::empty(),
        };
    }
    let key = match last {
        "enter" => Key::Named(key::Named::Enter),
        "escape" => Key::Named(key::Named::Escape),
        "tab" => Key::Named(key::Named::Tab),
        "space" => Key::Named(key::Named::Space),
        "backspace" => Key::Named(key::Named::Backspace),
        "up" => Key::Named(key::Named::ArrowUp),
        "down" => Key::Named(key::Named::ArrowDown),
        other => Key::Character(other.into()),
    };
    iced::keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        text: match &key {
            Key::Character(c) if !modifiers.control() && !modifiers.alt() => Some(c.clone()),
            _ => None,
        },
        key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers,
        repeat: false,
    }
}

/// Runs the window without a display and saves a picture of it.
#[cfg(feature = "screenshot")]
fn screenshot<P>(program: P, size: (f32, f32), remote: Remote<P::Message>, path: &str) -> !
where
    P: iced::Program<Theme = iced::Theme> + 'static,
{
    use iced_test::emulator::{Emulator, Event, Mode};
    use iced_test::instruction::{Instruction, Interaction, Keyboard, Mouse, Target};
    use iced_test::runtime::futures::futures::channel::mpsc;
    use iced_test::runtime::futures::futures::{StreamExt, executor};

    let (sender, mut receiver) = mpsc::channel(100);
    let (width, height) = screenshot_size(size.0, size.1);
    let mut emulator = Emulator::new(sender, &program, Mode::Zen, Size::new(width, height));
    // Runs what the window has to do until it is ready for the next
    // step. A message sent to it directly is not followed by a "ready", so
    // `quiet` only runs what comes within a moment.
    let mut pump = |emulator: &mut Emulator<P>, quiet: bool| {
        loop {
            let event = if quiet {
                std::thread::sleep(std::time::Duration::from_millis(30));
                receiver.try_recv().ok()
            } else {
                executor::block_on(receiver.next())
            };
            match event {
                Some(Event::Action(action)) => emulator.perform(&program, action),
                Some(Event::Failed(instruction)) => {
                    eprintln!("prism-type-gui: can't {instruction}");
                    break;
                }
                Some(Event::Ready) | None => break,
            }
        }
    };
    pump(&mut emulator, false);
    if let Some(message) = std::env::var("PRISM_GUI_SCROLL")
        .ok()
        .and_then(|v| v.parse().ok())
        .and_then(remote.scroll)
    {
        emulator.update(&program, message);
        pump(&mut emulator, true);
    }
    // PRISM_GUI_DO="click 300,200; click Save; scroll 200; keys ctrl-a x; type hello":
    // what to do in the window before the picture, to try a page without
    // a display.
    for step in std::env::var("PRISM_GUI_DO").unwrap_or_default().split(';') {
        let Some((verb, rest)) = step.trim().split_once(' ') else {
            continue;
        };
        let rest = rest.trim();
        match verb {
            "click" => {
                let point = rest.split_once(',').and_then(|(x, y)| {
                    Some(iced::Point::new(
                        x.trim().parse().ok()?,
                        y.trim().parse().ok()?,
                    ))
                });
                let target = match point {
                    Some(point) => Target::Point(point),
                    None => Target::Text(rest.to_string()),
                };
                emulator.run(
                    &program,
                    Instruction::Interact(Interaction::Mouse(Mouse::Click {
                        button: iced::mouse::Button::Left,
                        target: Some(target),
                    })),
                );
                pump(&mut emulator, false);
            }
            // Presses at the first point and lets go at the second; `hold`
            // keeps the button down there.
            "drag" | "hold" => {
                let points: Vec<iced::Point> = rest
                    .split_whitespace()
                    .filter_map(|point| {
                        let (x, y) = point.split_once(',')?;
                        Some(iced::Point::new(x.parse().ok()?, y.parse().ok()?))
                    })
                    .collect();
                if let [from, to] = points[..] {
                    let button = iced::mouse::Button::Left;
                    let mid = iced::Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
                    let mut steps = vec![
                        Mouse::Press {
                            button,
                            target: Some(Target::Point(from)),
                        },
                        Mouse::Move(Target::Point(mid)),
                        Mouse::Move(Target::Point(to)),
                    ];
                    if verb == "drag" {
                        steps.push(Mouse::Release {
                            button,
                            target: Some(Target::Point(to)),
                        });
                    }
                    for step in steps {
                        emulator.run(&program, Instruction::Interact(Interaction::Mouse(step)));
                        pump(&mut emulator, false);
                    }
                }
            }
            "keys" => {
                for key in rest.split_whitespace() {
                    emulator.update(&program, (remote.key)(key_press(key)));
                    pump(&mut emulator, true);
                }
            }
            "scroll" => {
                if let Some(message) = rest.parse().ok().and_then(remote.scroll) {
                    emulator.update(&program, message);
                    pump(&mut emulator, true);
                }
            }
            "type" => {
                emulator.run(
                    &program,
                    Instruction::Interact(Interaction::Keyboard(Keyboard::Typewrite(
                        rest.to_string(),
                    ))),
                );
                pump(&mut emulator, false);
            }
            _ => {}
        }
    }
    let theme = emulator.theme(&program).unwrap_or_else(|| ui::theme(false));
    let shot = emulator.screenshot(&program, &theme, 2.0);
    let save = || -> Result<(), Box<dyn std::error::Error>> {
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut encoder = png::Encoder::new(file, shot.size.width, shot.size.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header()?.write_image_data(&shot.rgba)?;
        Ok(())
    };
    if let Err(e) = save() {
        eprintln!("prism-type-gui: {path}: {e}");
    }
    // The clock and the worker threads would keep the program alive.
    std::process::exit(0);
}

/// Opens the window, or with PRISM_GUI_SCREENSHOT draws it into a file.
macro_rules! open {
    ($program:expr, $size:expr, $remote:expr) => {{
        let program = $program;
        #[cfg(feature = "screenshot")]
        if let Ok(path) = std::env::var("PRISM_GUI_SCREENSHOT") {
            screenshot(program, $size, $remote, &path);
        }
        if let Err(e) = program.run() {
            eprintln!("prism-type-gui: {e}");
            std::process::exit(1);
        }
    }};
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
    i18n::init(&config.ui_language);
    let launch = if args.first().map(String::as_str) == Some("popup") {
        Launch::Popup(Box::new(popup_start(&args, &config)))
    } else {
        Launch::Settings
    };
    match launch {
        Launch::Settings => open!(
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
            .window(options("prism-type", SETTINGS_SIZE, false)),
            SETTINGS_SIZE,
            Remote {
                key: settings::Msg::Key,
                scroll: |to| Some(settings::Settings::scroll_to(to)),
            }
        ),
        Launch::Popup(start) => {
            open!(
                iced::application(
                    move || popup::Popup::new((*start).clone()),
                    popup::Popup::update,
                    popup::Popup::view,
                )
                .title("Prism Type")
                .theme(popup::Popup::theme)
                .subscription(popup::Popup::subscription)
                .default_font(ui::regular())
                .window(options("prism-type-popup", POPUP_SIZE, true)),
                POPUP_SIZE,
                Remote {
                    key: popup::Msg::Key,
                    scroll: |_| None,
                }
            );
            // A window closed by its title bar gives no answer of its own.
            popup::cancel();
        }
    }
}
