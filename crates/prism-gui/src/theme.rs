//! Look and building blocks, after shadcn/ui: a page title, sections made of
//! a title and a bordered card, setting rows with a line between them, and
//! toggle switches, in light and dark variants that follow the system theme.
//! Pages use only these, so spacing and type stay the same everywhere.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Response, RichText, Sense, Stroke,
    TextStyle, Theme, Vec2,
};

const ACCENT_LIGHT: Color32 = Color32::from_rgb(0x3d, 0x6b, 0xf5);
const ACCENT_DARK: Color32 = Color32::from_rgb(0x74, 0x9b, 0xff);

pub fn accent(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        ACCENT_DARK
    } else {
        ACCENT_LIGHT
    }
}

pub fn error(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(0xff, 0x7b, 0x72)
    } else {
        Color32::from_rgb(0xc9, 0x2a, 0x2a)
    }
}

pub fn success(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(0x6c, 0xd4, 0x8a)
    } else {
        Color32::from_rgb(0x1f, 0x8a, 0x4c)
    }
}

fn card_fill(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(0x25, 0x28, 0x2f)
    } else {
        Color32::WHITE
    }
}

fn card_stroke(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(0x32, 0x36, 0x3f)
    } else {
        Color32::from_rgb(0xe3, 0xe6, 0xec)
    }
}

pub fn sidebar_fill(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(0x1e, 0x20, 0x26)
    } else {
        Color32::from_rgb(0xee, 0xf0, 0xf4)
    }
}

pub fn install(ctx: &egui::Context) {
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| apply(style, theme == Theme::Dark));
    }
}

fn apply(style: &mut egui::Style, dark: bool) {
    let accent = if dark { ACCENT_DARK } else { ACCENT_LIGHT };
    let (bg, field, text, weak) = if dark {
        (
            Color32::from_rgb(0x18, 0x1a, 0x1f),
            Color32::from_rgb(0x1c, 0x1f, 0x25),
            Color32::from_rgb(0xe6, 0xe8, 0xee),
            Color32::from_rgb(0x9a, 0xa0, 0xad),
        )
    } else {
        (
            Color32::from_rgb(0xf6, 0xf7, 0xf9),
            Color32::from_rgb(0xf1, 0xf3, 0xf7),
            Color32::from_rgb(0x1d, 0x21, 0x2b),
            Color32::from_rgb(0x66, 0x6d, 0x7b),
        )
    };
    let v = &mut style.visuals;
    v.dark_mode = dark;
    v.panel_fill = bg;
    v.window_fill = card_fill(dark);
    v.extreme_bg_color = field;
    v.text_edit_bg_color = Some(field);
    v.faint_bg_color = if dark {
        Color32::from_rgb(0x2a, 0x2d, 0x35)
    } else {
        Color32::from_rgb(0xf3, 0xf5, 0xf8)
    };
    v.override_text_color = Some(text);
    v.weak_text_color = Some(weak);
    v.hyperlink_color = accent;
    v.selection.bg_fill = accent.gamma_multiply(if dark { 0.55 } else { 0.85 });
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_stroke = Stroke::new(1.0, card_stroke(dark));
    let radius = CornerRadius::same(8);
    let base = if dark {
        Color32::from_rgb(0x2e, 0x32, 0x3b)
    } else {
        Color32::from_rgb(0xe9, 0xec, 0xf1)
    };
    let hover = if dark {
        Color32::from_rgb(0x38, 0x3d, 0x48)
    } else {
        Color32::from_rgb(0xdf, 0xe3, 0xea)
    };
    let w = &mut v.widgets;
    w.noninteractive.corner_radius = radius;
    w.noninteractive.bg_stroke = Stroke::new(1.0, card_stroke(dark));
    w.noninteractive.fg_stroke = Stroke::new(1.0, text);
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
    w.inactive.bg_fill = base;
    w.inactive.weak_bg_fill = base;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, text);
    w.hovered.bg_fill = hover;
    w.hovered.weak_bg_fill = hover;
    w.hovered.bg_stroke = Stroke::new(1.0, accent.gamma_multiply(0.5));
    w.hovered.fg_stroke = Stroke::new(1.0, text);
    w.active.bg_fill = accent.gamma_multiply(0.35);
    w.active.weak_bg_fill = accent.gamma_multiply(0.35);
    w.active.bg_stroke = Stroke::new(1.0, accent);
    w.active.fg_stroke = Stroke::new(1.0, text);
    w.open.bg_fill = hover;
    w.open.weak_bg_fill = hover;

    let s = &mut style.spacing;
    s.item_spacing = Vec2::new(10.0, 8.0);
    s.button_padding = Vec2::new(12.0, 5.0);
    s.interact_size.y = CONTROL;
    s.window_margin = Margin::same(14);
    s.menu_margin = Margin::same(8);
    s.combo_width = COMBO;
    s.text_edit_width = 260.0;

    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(SMALL, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(BODY, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(BODY, FontFamily::Proportional),
        ),
        (
            TextStyle::Heading,
            FontId::new(TITLE, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(13.5, FontFamily::Monospace),
        ),
    ]
    .into();
}

// Type scale: descriptions, body text, section titles, page titles.
pub const SMALL: f32 = 12.5;
pub const BODY: f32 = 14.0;
const SECTION: f32 = 15.0;
const TITLE: f32 = 22.0;
// Spacing: around the page, between sections, and inside cards and rows.
const SECTION_GAP: f32 = 24.0;
// The same on all four sides of a card; rows add space only around the
// line between them.
const CARD_PAD: i8 = 18;
const ROW_PAD: f32 = 12.0;

thread_local! {
    /// Rows drawn so far in the card being built, so rows after the first
    /// get a line above them.
    static CARD_ROWS: Cell<Option<usize>> = const { Cell::new(None) };
}

/// The padding around page content, smaller on narrow windows.
pub fn page_margin(width: f32) -> Margin {
    if width < 560.0 {
        Margin::symmetric(16, 16)
    } else {
        Margin::symmetric(32, 28)
    }
}

/// A page title with a short description and a line under them.
pub fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).strong().size(TITLE));
    if !subtitle.is_empty() {
        ui.label(RichText::new(subtitle).weak().size(BODY));
    }
    ui.add_space(14.0);
    line(ui);
    ui.add_space(SECTION_GAP - 6.0);
}

/// A section: an optional title over a bordered card. Rows inside it get a
/// line between them.
pub fn card<R>(ui: &mut egui::Ui, title: Option<&str>, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if let Some(title) = title {
        ui.label(RichText::new(title).strong().size(SECTION));
        ui.add_space(8.0);
    }
    let dark = ui.visuals().dark_mode;
    let outer = CARD_ROWS.with(|c| c.replace(Some(0)));
    let inner = egui::Frame::new()
        .fill(card_fill(dark))
        .stroke(Stroke::new(1.0, card_stroke(dark)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(CARD_PAD))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    CARD_ROWS.with(|c| c.set(outer));
    ui.add_space(SECTION_GAP);
    inner.inner
}

/// A muted note inside a card, such as what a section is for.
pub fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).weak().size(SMALL));
    ui.add_space(6.0);
}

/// Below this width, rows and split views stack vertically.
const NARROW: f32 = 520.0;

pub fn is_narrow(ui: &egui::Ui) -> bool {
    ui.available_width() < NARROW
}

/// Side by side when there is room, stacked otherwise.
/// The width of the list side of a split view: its own column beside the
/// details, or the whole card when the two are stacked, so names are not
/// cut short while there is room.
pub fn split_side(ui: &egui::Ui, min_width: f32) -> f32 {
    if ui.available_width() < min_width {
        ui.available_width()
    } else {
        260.0
    }
}

pub fn split_layout(ui: &egui::Ui, min_width: f32) -> egui::Layout {
    if ui.available_width() < min_width {
        egui::Layout::top_down(egui::Align::Min)
    } else {
        egui::Layout::left_to_right(egui::Align::Min)
    }
}

thread_local! {
    /// Settings the profile on screen sets itself instead of following the
    /// default profile; `None` when the page shows the default profile.
    static OWN: RefCell<Option<BTreeSet<String>>> = const { RefCell::new(None) };
    /// The setting the next row edits.
    static ROW_KEY: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The setting whose mark was clicked, to follow the default again.
    static RESET: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Says which settings the profile on screen sets itself, for `own_mark`.
pub fn set_own(keys: Option<BTreeSet<String>>) {
    OWN.with(|o| *o.borrow_mut() = keys);
}

/// The setting whose mark was clicked since the last call.
pub fn take_reset() -> Option<String> {
    RESET.with(|r| r.borrow_mut().take())
}

/// A mark next to a setting this profile sets itself (`section.key`, or
/// `section.` for any key of a section). Clicking it follows the default
/// profile again.
pub fn own_mark(ui: &mut egui::Ui, key: &str) {
    let own = OWN.with(|o| {
        o.borrow().as_ref().is_some_and(|keys| {
            keys.contains(key) || (key.ends_with('.') && keys.iter().any(|k| k.starts_with(key)))
        })
    });
    if !own {
        return;
    }
    let text = RichText::new(format!("● {}", crate::i18n::t("Changed here")))
        .size(SMALL)
        .color(accent(ui));
    let clicked = ui
        .add(egui::Button::new(text).frame(false))
        .on_hover_text(crate::i18n::t(
            "This profile sets this itself. Click to follow the default profile again.",
        ))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked();
    if clicked {
        RESET.with(|r| *r.borrow_mut() = Some(key.to_string()));
    }
}

/// A row for a profile setting (`section.key`), marked when the profile
/// sets it itself.
pub fn row_for<R>(
    ui: &mut egui::Ui,
    key: &str,
    label: &str,
    description: Option<&str>,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ROW_KEY.with(|k| *k.borrow_mut() = Some(key.to_string()));
    row(ui, label, description, control)
}

/// A row for a setting that only counts while another is on (`on`). It
/// sits right under that setting, dimmed and locked while it is off.
pub fn row_when<R>(
    ui: &mut egui::Ui,
    on: bool,
    key: &str,
    label: &str,
    description: Option<&str>,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.add_enabled_ui(on, |ui| row_for(ui, key, label, description, control))
        .inner
}

/// A setting: label and description on the left, the control on the right.
/// On narrow screens the control goes below the label. Rows after the first
/// in a card get a line above them.
pub fn row<R>(
    ui: &mut egui::Ui,
    label: &str,
    description: Option<&str>,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let index = CARD_ROWS.with(|c| {
        let n = c.get();
        c.set(n.map(|n| n + 1));
        n
    });
    if index.is_some_and(|n| n > 0) {
        ui.add_space(ROW_PAD);
        line(ui);
        ui.add_space(ROW_PAD);
    }
    let key = ROW_KEY.with(|k| k.borrow_mut().take());
    let text = |ui: &mut egui::Ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(label).size(BODY));
            if let Some(key) = &key {
                own_mark(ui, key);
            }
        });
        if let Some(d) = description {
            ui.label(RichText::new(d).weak().size(SMALL));
        }
    };
    if is_narrow(ui) {
        ui.vertical(|ui| {
            text(ui);
            ui.add_space(4.0);
            ui.horizontal_wrapped(control).inner
        })
        .inner
    } else {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width((ui.available_width() * 0.55).max(200.0));
                text(ui);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control)
                .inner
        })
        .inner
    }
}

/// A thin line across a card or page.
fn line(ui: &mut egui::Ui) {
    let dark = ui.visuals().dark_mode;
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        rect.x_range(),
        rect.top(),
        Stroke::new(1.0, card_stroke(dark)),
    );
    ui.add_space(1.0);
}

/// A line between parts of a card that are not rows.
pub fn divider(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    line(ui);
    ui.add_space(6.0);
}

/// An on/off switch.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool) -> Response {
    let size = Vec2::new(40.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, ""));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(response.id, *on);
        let off = ui.visuals().widgets.inactive.bg_fill;
        let fill = if *on {
            accent(ui)
        } else if response.hovered() {
            ui.visuals().widgets.hovered.bg_fill
        } else {
            off
        };
        let fill = if ui.is_enabled() {
            fill
        } else {
            fill.gamma_multiply(0.5)
        };
        let radius = rect.height() / 2.0;
        ui.painter().rect_filled(rect, radius, fill);
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        ui.painter()
            .circle_filled(egui::pos2(x, rect.center().y), radius - 3.0, Color32::WHITE);
    }
    response
}

/// An entry of a list the user orders: its name, cut short where it would
/// reach the arrows, and the arrows. Returns the name's response and the
/// move asked for: down (`true`) or up.
pub fn ordered_item(ui: &mut egui::Ui, selected: bool, name: &str) -> (Response, Option<bool>) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut moved = None;
            if icon_button(ui, "↓").clicked() {
                moved = Some(true);
            }
            if icon_button(ui, "↑").clicked() {
                moved = Some(false);
            }
            let item = ui
                .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Button::selectable(selected, name).truncate())
                })
                .inner;
            (item, moved)
        })
        .inner
    })
    .inner
}

/// A scrolling list of things kept for the user, such as learned words.
/// `add` draws the entries with `list_row`.
pub fn list(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    const HEIGHT: f32 = 220.0;
    // Without the minimum, a list near the window's bottom shrinks to
    // egui's 64 px and cuts its second row.
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(HEIGHT)
        .min_scrolled_height(HEIGHT)
        .auto_shrink([false, true])
        .show(ui, add);
}

/// One entry of a `list`: the text, a muted detail, and a button that
/// removes it. True when the button was clicked.
pub fn list_row(ui: &mut egui::Ui, text: &str, detail: &str) -> bool {
    list_row_with(ui, text, detail, remove_button)
}

/// One entry of a `list` with its own controls at the right end. The
/// detail is cut short before the controls are pushed out of the card.
pub fn list_row_with<R>(
    ui: &mut egui::Ui,
    text: &str,
    detail: &str,
    controls: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let size = Vec2::new(ui.available_width(), CONTROL);
    let right = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(size, right, |ui| {
        ui.add_space(8.0);
        let result = controls(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(text).size(BODY)).truncate());
            if !detail.is_empty() {
                ui.add(egui::Label::new(RichText::new(detail).weak().size(SMALL)).truncate());
            }
        });
        result
    })
    .inner
}

/// The button that removes one entry, the same in every list.
pub fn remove_button(ui: &mut egui::Ui) -> bool {
    icon_button(ui, "×")
        .on_hover_text(crate::i18n::t("Remove"))
        .clicked()
}

// Components. Every button and picker of the windows is one of these, so
// they share one height and padding; change them here, not at a call.

/// The height of every button, picker, and text field.
pub const CONTROL: f32 = 30.0;
/// The usual width of a picker.
pub const COMBO: f32 = 160.0;

/// A button with a label.
pub fn button(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) -> Response {
    ui.add(egui::Button::new(text))
}

/// A button that may be locked.
pub fn button_enabled(
    ui: &mut egui::Ui,
    enabled: bool,
    text: impl Into<egui::WidgetText>,
) -> Response {
    ui.add_enabled(enabled, egui::Button::new(text))
}

/// A square button with one symbol (↑, ↓, ×, +).
pub fn icon_button(ui: &mut egui::Ui, icon: &str) -> Response {
    // No child ui: it could not wrap to the next line of a wrapped row.
    let padding = std::mem::replace(&mut ui.spacing_mut().button_padding.x, 0.0);
    let response = ui.add(egui::Button::new(icon).min_size(Vec2::splat(CONTROL)));
    ui.spacing_mut().button_padding.x = padding;
    response
}

/// A value shown as a button that removes it when clicked (a key of a rule).
pub fn chip(ui: &mut egui::Ui, text: &str) -> Response {
    ui.add(egui::Button::new(
        egui::RichText::new(format!("{text} ×")).monospace(),
    ))
    .on_hover_text(crate::i18n::t("Remove"))
}

/// A picker: `shown` is the current choice and `add` lists the choices.
pub fn combo<R>(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    shown: impl Into<egui::WidgetText>,
    width: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    // A choice longer than `width` is cut short.
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(width)
        .truncate()
        .show_ui(ui, add)
        .inner
}

/// A file or folder path, small and wrapped so it never widens a card.
pub fn path(ui: &mut egui::Ui, path: &std::path::Path) {
    ui.add(
        egui::Label::new(
            RichText::new(path.display().to_string())
                .monospace()
                .weak()
                .size(SMALL),
        )
        .wrap(),
    );
}
