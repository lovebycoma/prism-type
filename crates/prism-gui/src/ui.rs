//! The design system: the one place a color, a size, or a component's look
//! is set. Pages put these components together and style nothing themselves.

use std::cell::Cell;
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer,
};
use iced::widget::{
    self, Button, Column, PickList, Scrollable, Svg, Text, TextEditor, TextInput, Toggler, column,
    container, opaque, pick_list, progress_bar, scrollable, space, stack, svg, text, text_editor,
    text_input, toggler, tooltip,
};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow, font};
use iced::{Event, Rectangle, Size, Vector};

use crate::i18n::t;

/// The type scale.
pub const TITLE: f32 = 22.0;
pub const HEADING: f32 = 13.0;
pub const BODY: f32 = 14.0;
pub const SMALL: f32 = 12.5;
/// The monospace face, which looks larger than the text around it.
pub const CODE: f32 = 13.0;
/// The text of buttons, tabs, and pickers.
const CONTROL_TEXT: f32 = 13.0;

/// Spacing: between sections, and inside a card.
pub const SECTION_GAP: f32 = 28.0;
pub const PAD_X: f32 = 16.0;
pub const PAD_Y: f32 = 12.0;

/// The room between things, by what they are to each other: entries of a
/// list, what belongs to one field (its name, its hint), controls next to
/// each other, things of their own, and groups of things.
pub const GAP_LIST: f32 = 2.0;
pub const GAP_CLOSE: f32 = 6.0;
pub const GAP: f32 = 8.0;
pub const GAP_PART: f32 = 12.0;
pub const GAP_GROUP: f32 = 16.0;

/// The room above a group of the sidebar.
pub const NAV_GAP: f32 = 18.0;

/// The height buttons, pickers, and one-line fields share.
pub const CONTROL: f32 = 32.0;
/// The room above and below a control's text, whose line is 17 high.
const CONTROL_PAD: f32 = (CONTROL - 17.0) / 2.0;
pub const RADIUS: f32 = 8.0;
pub const CARD_RADIUS: f32 = 12.0;

/// The widest a page gets, the same for every page, so that nothing
/// moves between them; the width under which the sidebar becomes a bar on
/// top, and the sidebar's own width.
pub const PAGE_WIDTH: f32 = 960.0;
pub const NARROW: f32 = 720.0;
pub const SIDEBAR: f32 = 232.0;

/// The narrowest page a split view still fits side by side in, and the
/// narrowest one a wide control still fits next to its row's text in.
pub const SPLIT_WIDTH: f32 = 600.0;
pub const ROW_WIDTH: f32 = 520.0;

/// The width of the list on the side of a split card.
const SPLIT_SIDE: f32 = 260.0;

/// The colors of one appearance.
#[derive(Clone, Copy)]
pub struct Palette {
    pub page: Color,
    pub card: Color,
    pub sidebar: Color,
    pub line: Color,
    pub ink: Color,
    pub muted: Color,
    pub faint: Color,
    pub hover: Color,
    pub selected: Color,
    pub accent: Color,
    pub accent_ink: Color,
    pub accent_soft: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub success: Color,
    pub added: Color,
    pub added_soft: Color,
}

const fn rgb(hex: u32) -> Color {
    rgba(hex, 1.0)
}

const fn rgba(hex: u32, alpha: f32) -> Color {
    Color {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: alpha,
    }
}

const LIGHT: Palette = Palette {
    page: rgb(0xfafafa),
    card: rgb(0xffffff),
    sidebar: rgb(0xf3f3f5),
    line: rgb(0xe4e4e8),
    ink: rgb(0x17171a),
    muted: rgb(0x62626c),
    faint: rgb(0x9a9aa4),
    hover: rgba(0x17171a, 0.045),
    selected: rgba(0x17171a, 0.08),
    accent: rgb(0x4655d4),
    accent_ink: rgb(0xffffff),
    accent_soft: rgba(0x4655d4, 0.10),
    danger: rgb(0xc93a3a),
    danger_soft: rgba(0xc93a3a, 0.09),
    success: rgb(0x1f8a4c),
    added: rgb(0x1f8a4c),
    added_soft: rgba(0x1f8a4c, 0.13),
};

const DARK: Palette = Palette {
    page: rgb(0x121214),
    card: rgb(0x1a1a1d),
    sidebar: rgb(0x0d0d0f),
    line: rgb(0x2b2b31),
    ink: rgb(0xededf0),
    muted: rgb(0xa2a2ad),
    faint: rgb(0x6e6e78),
    hover: rgba(0xffffff, 0.05),
    selected: rgba(0xffffff, 0.10),
    accent: rgb(0x8d97ff),
    accent_ink: rgb(0x101018),
    accent_soft: rgba(0x8d97ff, 0.15),
    danger: rgb(0xf07575),
    danger_soft: rgba(0xf07575, 0.15),
    success: rgb(0x5fce8b),
    added: rgb(0x5fce8b),
    added_soft: rgba(0x5fce8b, 0.15),
};

/// What a window sets before it draws: its appearance and how wide the
/// page's column is.
#[derive(Clone, Copy)]
pub struct Look {
    pub dark: bool,
    pub room: f32,
}

thread_local! {
    static LOOK: Cell<Look> = const { Cell::new(Look { dark: false, room: PAGE_WIDTH }) };
}

pub fn set_look(look: Look) {
    LOOK.with(|l| l.set(look));
}

fn look() -> Look {
    LOOK.with(Cell::get)
}

/// The colors in use.
pub fn palette() -> Palette {
    if look().dark { DARK } else { LIGHT }
}

/// Split views put their list above what is selected in it.
pub fn stacked() -> bool {
    look().room < SPLIT_WIDTH
}

/// Wide controls go under their row's text.
fn tight() -> bool {
    look().room < ROW_WIDTH
}

pub fn alpha(color: Color, alpha: f32) -> Color {
    Color {
        a: color.a * alpha,
        ..color
    }
}

/// The faces the window is set in, best first: Pretendard JP has Latin,
/// Hangul, and Japanese glyphs drawn to go together. The static families
/// come first: a variable font is drawn at its default weight only, and
/// medium and semibold text would come out regular. Without any of them
/// the system's own face is used.
const FONTS: [&str; 4] = [
    "Pretendard JP",
    "Pretendard JP Variable",
    "Pretendard",
    "Pretendard Variable",
];

static FAMILY: OnceLock<Option<&'static str>> = OnceLock::new();

fn family() -> Option<&'static str> {
    *FAMILY.get_or_init(|| {
        // PRISM_GUI_FONT=Family, for screenshots in another face.
        if let Ok(family) = std::env::var("PRISM_GUI_FONT") {
            return Some(&*family.leak());
        }
        let system = iced::advanced::graphics::text::font_system();
        let mut system = system.write().ok()?;
        let installed: Vec<String> = system
            .raw()
            .db()
            .faces()
            .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
            .collect();
        FONTS
            .into_iter()
            .find(|family| installed.iter().any(|name| name == family))
    })
}

fn face(weight: font::Weight) -> Font {
    Font {
        family: family().map_or(font::Family::SansSerif, font::Family::Name),
        weight,
        ..Font::DEFAULT
    }
}

pub fn regular() -> Font {
    face(font::Weight::Normal)
}

pub fn medium() -> Font {
    face(font::Weight::Medium)
}

pub fn semibold() -> Font {
    face(font::Weight::Semibold)
}

pub fn mono_font() -> Font {
    Font::MONOSPACE
}

/// The iced theme under the components, for the few things they don't
/// style themselves.
pub fn theme(dark: bool) -> iced::Theme {
    let p = if dark { DARK } else { LIGHT };
    iced::Theme::custom(
        "Prism Type",
        iced::theme::Palette {
            background: p.page,
            text: p.ink,
            primary: p.accent,
            success: p.success,
            warning: p.danger,
            danger: p.danger,
        },
    )
}

/// PRISM_GUI_THEME=dark or light, for screenshots of one appearance.
pub fn forced_dark() -> Option<bool> {
    match std::env::var("PRISM_GUI_THEME").ok()?.as_str() {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    }
}

/// A symbol from Lucide (ISC, see `assets/icons/LICENSE`).
#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Alert,
    ArrowDown,
    ArrowLeft,
    ArrowUp,
    Boxes,
    Check,
    ChevronDown,
    ChevronRight,
    Close,
    Copy,
    Database,
    Ellipsis,
    GraduationCap,
    Grip,
    Info,
    Keyboard,
    Languages,
    Lightbulb,
    Minus,
    Overview,
    PanelLeft,
    Plus,
    Route,
    Settings,
    Trash,
    Zap,
}

macro_rules! icons {
    ($($icon:ident => $file:literal),* $(,)?) => {
        const ICONS: &[(Icon, &[u8])] = &[
            $((Icon::$icon, include_bytes!(concat!("../assets/icons/", $file, ".svg")))),*
        ];
    };
}

icons! {
    Alert => "circle-alert",
    ArrowDown => "arrow-down",
    ArrowLeft => "arrow-left",
    ArrowUp => "arrow-up",
    Boxes => "boxes",
    Check => "check",
    ChevronDown => "chevron-down",
    ChevronRight => "chevron-right",
    Close => "x",
    Copy => "copy",
    Database => "database",
    Ellipsis => "ellipsis",
    GraduationCap => "graduation-cap",
    Grip => "grip-vertical",
    Info => "info",
    Keyboard => "keyboard",
    Languages => "languages",
    Lightbulb => "lightbulb",
    Minus => "minus",
    Overview => "layout-dashboard",
    PanelLeft => "panel-left",
    Plus => "plus",
    Route => "route",
    Settings => "settings",
    Trash => "trash",
    Zap => "zap",
}

/// The menu's icons filled in, for the page that is open. Lucide has no
/// such set: these are its shapes filled, with their inner lines cut out
/// (`*-filled.svg`).
macro_rules! filled_icons {
    ($($icon:ident => $file:literal),* $(,)?) => {
        const FILLED: &[(Icon, &[u8])] = &[
            $((Icon::$icon, include_bytes!(concat!("../assets/icons/", $file, "-filled.svg")))),*
        ];
    };
}

filled_icons! {
    Boxes => "boxes",
    Database => "database",
    GraduationCap => "graduation-cap",
    Info => "info",
    Keyboard => "keyboard",
    Languages => "languages",
    Overview => "layout-dashboard",
    Route => "route",
    Settings => "settings",
    Zap => "zap",
}

/// An icon of `size`, in `color`.
pub fn icon<'a>(icon: Icon, size: f32, color: Color) -> Svg<'a> {
    drawn(icon, false, size, color)
}

/// The icon filled in, or as it is when it has no such form.
pub fn icon_filled<'a>(icon: Icon, size: f32, color: Color) -> Svg<'a> {
    drawn(icon, true, size, color)
}

fn drawn<'a>(icon: Icon, filled: bool, size: f32, color: Color) -> Svg<'a> {
    static HANDLES: OnceLock<[Vec<(Icon, svg::Handle)>; 2]> = OnceLock::new();
    let [outlined, solid_ones] = HANDLES.get_or_init(|| {
        [ICONS, FILLED].map(|files| {
            files
                .iter()
                .map(|(icon, bytes)| (*icon, svg::Handle::from_memory(*bytes)))
                .collect()
        })
    });
    let find = |handles: &Vec<(Icon, svg::Handle)>| {
        let found = handles.iter().find(|(known, _)| *known == icon);
        found.map(|(_, handle)| handle.clone())
    };
    let handle = filled
        .then(|| find(solid_ones))
        .flatten()
        .or_else(|| find(outlined))
        .expect("every icon has its file");
    // The software renderer ignores a color's alpha, so it is the icon's
    // opacity instead.
    let solid = Color { a: 1.0, ..color };
    svg(handle)
        .width(size)
        .height(size)
        .opacity(color.a)
        .style(move |_, _| svg::Style { color: Some(solid) })
}

fn label_text<'a>(content: impl text::IntoFragment<'a>, size: f32, color: Color) -> Text<'a> {
    text(content).size(size).color(color)
}

fn filled(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A line between rows.
pub fn divider<'a, M: 'a>() -> Element<'a, M> {
    let color = palette().line;
    container(space().width(Length::Fill).height(1))
        .style(move |_| filled(color, 0.0))
        .into()
}

/// A page: its title, what it is for, and its sections.
pub struct Page<'a, M> {
    title: String,
    subtitle: Option<String>,
    crumbs: Option<Element<'a, M>>,
    children: Vec<Element<'a, M>>,
}

pub fn page<'a, M>(title: impl Into<String>) -> Page<'a, M> {
    Page {
        title: title.into(),
        subtitle: None,
        crumbs: None,
        children: Vec::new(),
    }
}

/// A screen inside a page: the way back to the page stands for its title.
pub fn subpage<'a, M>(crumbs: impl Into<Element<'a, M>>) -> Page<'a, M> {
    Page {
        crumbs: Some(crumbs.into()),
        ..page("")
    }
}

impl<'a, M: 'a> Page<'a, M> {
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.subtitle = (!text.is_empty()).then_some(text);
        self
    }

    pub fn push(mut self, child: impl Into<Element<'a, M>>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn push_maybe(self, child: Option<impl Into<Element<'a, M>>>) -> Self {
        match child {
            Some(child) => self.push(child),
            None => self,
        }
    }
}

impl<'a, M: 'a> From<Page<'a, M>> for Element<'a, M> {
    fn from(page: Page<'a, M>) -> Self {
        let p = palette();
        // A screen's path stands where a page's title does, in its type.
        let title = match page.crumbs {
            Some(crumbs) => crumbs,
            None => label_text(page.title, TITLE, p.ink).font(semibold()).into(),
        };
        let mut head = column![title].spacing(6);
        if let Some(subtitle) = page.subtitle {
            head = head.push(label_text(subtitle, BODY, p.muted).line_height(1.5));
        }
        let mut all = Column::new()
            .spacing(SECTION_GAP)
            .width(Length::Fill)
            .push(head);
        for child in page.children {
            all = all.push(child);
        }
        all.into()
    }
}

/// A titled group of rows in one card, with a line between the rows.
pub struct Section<'a, M> {
    title: Option<String>,
    description: Option<String>,
    trailing: Option<Element<'a, M>>,
    rows: Vec<Element<'a, M>>,
}

pub fn section<'a, M>() -> Section<'a, M> {
    Section {
        title: None,
        description: None,
        trailing: None,
        rows: Vec::new(),
    }
}

impl<'a, M: 'a> Section<'a, M> {
    pub fn title(mut self, text: impl Into<String>) -> Self {
        self.title = Some(text.into());
        self
    }

    /// What the section is about, under its title.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// A control at the end of the title line.
    pub fn trailing(mut self, element: impl Into<Element<'a, M>>) -> Self {
        self.trailing = Some(element.into());
        self
    }

    pub fn push(mut self, row: impl Into<Element<'a, M>>) -> Self {
        self.rows.push(row.into());
        self
    }

    pub fn push_maybe(self, row: Option<impl Into<Element<'a, M>>>) -> Self {
        match row {
            Some(row) => self.push(row),
            None => self,
        }
    }
}

impl<'a, M: 'a> From<Section<'a, M>> for Element<'a, M> {
    fn from(section: Section<'a, M>) -> Self {
        let p = palette();
        let mut rows = Column::new().width(Length::Fill);
        for (i, row) in section.rows.into_iter().enumerate() {
            if i > 0 {
                rows = rows.push(divider());
            }
            rows = rows.push(row);
        }
        let card = container(rows)
            .width(Length::Fill)
            .padding(1)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(Background::Color(p.card)),
                border: Border {
                    color: p.line,
                    width: 1.0,
                    radius: CARD_RADIUS.into(),
                },
                ..container::Style::default()
            });
        if section.title.is_none() && section.description.is_none() && section.trailing.is_none() {
            return card.into();
        }
        let mut head = Column::new().spacing(3).width(Length::Fill);
        if let Some(title) = section.title {
            head = head.push(label_text(title, HEADING, p.ink).font(semibold()));
        }
        if let Some(description) = section.description {
            head = head.push(label_text(description, SMALL, p.muted).line_height(1.5));
        }
        let mut header = widget::row![head].spacing(12).align_y(Alignment::End);
        if let Some(trailing) = section.trailing {
            header = header.push(trailing);
        }
        column![container(header).padding([0, 4]), card]
            .spacing(10)
            .width(Length::Fill)
            .into()
    }
}

/// A setting: its name and what it does on the left, its control on the
/// right.
pub struct Row<'a, M> {
    label: String,
    description: Option<String>,
    control: Option<Element<'a, M>>,
    wide: bool,
    below: Vec<Element<'a, M>>,
    mark: Option<M>,
    locked: bool,
}

pub fn row<'a, M>(label: impl Into<String>) -> Row<'a, M> {
    Row {
        label: label.into(),
        description: None,
        control: None,
        wide: false,
        below: Vec::new(),
        mark: None,
        locked: false,
    }
}

impl<'a, M: Clone + 'a> Row<'a, M> {
    pub fn description(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.description = (!text.is_empty()).then_some(text);
        self
    }

    /// A small control: a switch, a number, a picker, a button.
    pub fn control(mut self, element: impl Into<Element<'a, M>>) -> Self {
        self.control = Some(element.into());
        self
    }

    /// A control that needs room, such as a text field: it goes under the
    /// text when the page is narrow.
    pub fn wide(mut self, element: impl Into<Element<'a, M>>) -> Self {
        self.wide = true;
        self.control(element)
    }

    /// Content under the text and the control, as wide as the card.
    pub fn below(mut self, element: impl Into<Element<'a, M>>) -> Self {
        self.below.push(element.into());
        self
    }

    /// Marks a setting this profile sets itself; a click follows the
    /// default profile again.
    pub fn mark(mut self, reset: Option<M>) -> Self {
        self.mark = reset;
        self
    }

    /// A setting that only counts while another is on: dimmed and locked
    /// while that one is off, never hidden.
    pub fn when_on(mut self, on: bool) -> Self {
        self.locked = !on;
        self
    }
}

impl<'a, M: Clone + 'a> From<Row<'a, M>> for Element<'a, M> {
    fn from(setting: Row<'a, M>) -> Self {
        let p = palette();
        let mut name = widget::row![label_text(setting.label, BODY, p.ink).font(medium())]
            .spacing(8)
            .align_y(Alignment::Center);
        if let Some(reset) = setting.mark {
            let mark =
                widget::button(label_text(t("common.changed_here"), 11.0, p.accent).font(medium()))
                    .padding([2, 7])
                    .on_press(reset)
                    .style(move |_, status| widget::button::Style {
                        background: Some(Background::Color(match status {
                            widget::button::Status::Hovered | widget::button::Status::Pressed => {
                                alpha(p.accent, 0.22)
                            }
                            _ => p.accent_soft,
                        })),
                        text_color: p.accent,
                        border: Border {
                            radius: 9.0.into(),
                            ..Border::default()
                        },
                        ..widget::button::Style::default()
                    });
            name = name.push(tip(mark, t("common.changed_here_about")));
        }
        let mut head = column![name].spacing(3).width(Length::Fill);
        if let Some(description) = setting.description {
            head = head.push(label_text(description, SMALL, p.muted).line_height(1.5));
        }
        let mut body = Column::new().spacing(10).width(Length::Fill);
        body = match setting.control {
            Some(control) if setting.wide && tight() => body.push(head).push(control),
            Some(control) => body.push(
                widget::row![head, control]
                    .spacing(20)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            ),
            None => body.push(head),
        };
        for below in setting.below {
            body = body.push(below);
        }
        let content = container(body).padding([PAD_Y, PAD_X]).width(Length::Fill);
        if setting.locked {
            locked(content)
        } else {
            content.into()
        }
    }
}

/// Dims content and keeps clicks from it.
pub fn locked<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let veil = alpha(palette().card, 0.6);
    stack![
        content.into(),
        opaque(
            container(space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| filled(veil, 0.0))
        )
    ]
    .into()
}

/// Dims and locks content unless `on`.
pub fn when_on<'a, M: 'a>(on: bool, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    if on { content.into() } else { locked(content) }
}

/// Free content in a card, padded like a row.
pub fn block<'a, M: 'a>() -> Column<'a, M> {
    Column::new()
        .padding([PAD_Y, PAD_X])
        .spacing(10)
        .width(Length::Fill)
}

/// A small heading inside a card.
pub fn label<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    label_text(content, BODY, palette().ink).font(medium())
}

/// Plain text in the page's ink.
pub fn body<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    label_text(content, BODY, palette().ink).line_height(1.5)
}

/// Explaining text: small and muted, wrapping.
pub fn note<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    label_text(content, SMALL, palette().muted).line_height(1.55)
}

/// A problem with what was typed, under its field.
pub fn error<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    label_text(content, SMALL, palette().danger).line_height(1.5)
}

/// Text in the monospace face: names typed, commands, keys.
pub fn mono<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    label_text(content, CODE, palette().ink).font(mono_font())
}

/// What a callout says.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Info,
    Danger,
}

/// A boxed message that must not be missed.
pub fn callout<'a, M: 'a>(tone: Tone, content: impl text::IntoFragment<'a>) -> Element<'a, M> {
    let p = palette();
    let (fill, ink) = match tone {
        Tone::Info => (p.accent_soft, p.accent),
        Tone::Danger => (p.danger_soft, p.danger),
    };
    container(label_text(content, SMALL, ink).line_height(1.5))
        .padding([9, 12])
        .width(Length::Fill)
        .style(move |_| filled(fill, RADIUS))
        .into()
}

/// A state in a word or two.
pub fn badge<'a, M: 'a>(content: impl text::IntoFragment<'a>, accent: bool) -> Element<'a, M> {
    let p = palette();
    let (fill, ink) = if accent {
        (p.accent_soft, p.accent)
    } else {
        (p.selected, p.muted)
    };
    container(label_text(content, 11.5, ink).font(medium()))
        .padding([3, 8])
        .style(move |_| filled(fill, 10.0))
        .into()
}

/// Text standing in for content that isn't there yet.
pub fn empty<'a, M: 'a>(content: impl text::IntoFragment<'a>) -> Element<'a, M> {
    container(label_text(content, BODY, palette().faint))
        .padding([18.0, PAD_X])
        .width(Length::Fill)
        .into()
}

/// Shows `hint` while the pointer rests on `content`.
pub fn tip<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    hint: impl text::IntoFragment<'a>,
) -> Element<'a, M> {
    let p = palette();
    tooltip(
        content,
        container(label_text(hint, 12.0, p.page))
            .padding([5, 9])
            .max_width(320)
            .style(move |_| filled(p.ink, 6.0)),
        tooltip::Position::Top,
    )
    .gap(4)
    .into()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Primary,
    Danger,
    Ghost,
}

fn button_style(
    kind: Kind,
) -> impl Fn(&iced::Theme, widget::button::Status) -> widget::button::Style {
    let p = palette();
    move |_, status| {
        let over = matches!(
            status,
            widget::button::Status::Hovered | widget::button::Status::Pressed
        );
        let (fill, ink, line) = match kind {
            Kind::Plain => (if over { p.hover } else { p.card }, p.ink, p.line),
            Kind::Primary => (
                if over { alpha(p.accent, 0.9) } else { p.accent },
                p.accent_ink,
                Color::TRANSPARENT,
            ),
            Kind::Danger => (
                if over { alpha(p.danger, 0.9) } else { p.danger },
                p.accent_ink,
                Color::TRANSPARENT,
            ),
            Kind::Ghost => (
                if over { p.hover } else { Color::TRANSPARENT },
                p.ink,
                Color::TRANSPARENT,
            ),
        };
        let off = status == widget::button::Status::Disabled;
        let fade = |color: Color| if off { alpha(color, 0.45) } else { color };
        widget::button::Style {
            background: Some(Background::Color(fade(fill))),
            text_color: fade(ink),
            border: Border {
                color: fade(line),
                width: 1.0,
                radius: RADIUS.into(),
            },
            ..widget::button::Style::default()
        }
    }
}

fn text_button<'a, M: Clone + 'a>(
    content: impl text::IntoFragment<'a>,
    kind: Kind,
) -> Button<'a, M> {
    widget::button(
        text(content)
            .size(CONTROL_TEXT)
            .font(medium())
            .wrapping(text::Wrapping::None),
    )
    .padding([CONTROL_PAD, 12.0])
    .style(button_style(kind))
}

/// The plain button. It is off until it gets `on_press`.
pub fn button<'a, M: Clone + 'a>(content: impl text::IntoFragment<'a>) -> Button<'a, M> {
    text_button(content, Kind::Plain)
}

/// The one button a card or a bar is about.
pub fn primary_button<'a, M: Clone + 'a>(content: impl text::IntoFragment<'a>) -> Button<'a, M> {
    text_button(content, Kind::Primary)
}

/// A button that destroys something.
pub fn danger_button<'a, M: Clone + 'a>(content: impl text::IntoFragment<'a>) -> Button<'a, M> {
    text_button(content, Kind::Danger)
}

/// A button of one symbol, named by its tooltip. Off without a message.
pub fn icon_button<'a, M: Clone + 'a>(
    symbol: Icon,
    hint: impl text::IntoFragment<'a>,
    press: Option<M>,
) -> Element<'a, M> {
    let p = palette();
    let color = if press.is_some() {
        p.ink
    } else {
        alpha(p.ink, 0.35)
    };
    tip(
        widget::button(icon(symbol, 16.0, color))
            .padding(7)
            .style(button_style(Kind::Ghost))
            .on_press_maybe(press),
        hint,
    )
}

/// The remove button at the end of a list's row.
pub fn remove_button<'a, M: Clone + 'a>(press: M) -> Element<'a, M> {
    icon_button(Icon::Trash, t("common.remove"), Some(press))
}

fn toggle_style(on: bool, off: bool) -> toggler::Style {
    let p = palette();
    let track = if on { p.accent } else { alpha(p.faint, 0.55) };
    toggler::Style {
        background: Background::Color(if off { alpha(track, 0.45) } else { track }),
        background_border_width: 0.0,
        background_border_color: Color::TRANSPARENT,
        foreground: Background::Color(Color::WHITE),
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        text_color: None,
        border_radius: None,
        padding_ratio: 0.12,
    }
}

/// An on/off switch; one without `change` can't be flipped.
pub fn toggle<'a, M: 'a>(on: bool, change: Option<impl Fn(bool) -> M + 'a>) -> Toggler<'a, M> {
    let off = change.is_none();
    toggler(on)
        .on_toggle_maybe(change)
        .size(20)
        .style(move |_, _| toggle_style(on, off))
}

/// The field a shortcut is recorded in: what it holds, or what to do.
pub fn key_field<'a, M: Clone + 'a>(shown: String, recording: bool, empty: bool) -> Button<'a, M> {
    let p = palette();
    let ink = if recording {
        p.accent
    } else if empty {
        p.faint
    } else {
        p.ink
    };
    widget::button(
        container(
            text(shown)
                .size(CONTROL_TEXT)
                .font(if recording || empty {
                    regular()
                } else {
                    medium()
                })
                .wrapping(text::Wrapping::None),
        )
        .center_x(Length::Fill),
    )
    .width(Length::Shrink)
    .padding([CONTROL_PAD, 12.0])
    .style(move |_, status| {
        let over = matches!(
            status,
            widget::button::Status::Hovered | widget::button::Status::Pressed
        );
        widget::button::Style {
            background: Some(Background::Color(if recording {
                p.accent_soft
            } else {
                p.card
            })),
            text_color: ink,
            border: Border {
                color: if recording || over { p.accent } else { p.line },
                width: 1.0,
                radius: RADIUS.into(),
            },
            ..widget::button::Style::default()
        }
    })
}

/// A value that a click removes.
pub fn chip<'a, M: Clone + 'a>(content: impl text::IntoFragment<'a>, remove: M) -> Element<'a, M> {
    let p = palette();
    let inside = widget::row![
        text(content).size(CODE).font(mono_font()),
        icon(Icon::Close, 12.0, p.muted)
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    tip(
        widget::button(inside)
            .padding(Padding::from([4, 6]).left(10))
            .on_press(remove)
            .style(move |_, status| {
                let over = matches!(
                    status,
                    widget::button::Status::Hovered | widget::button::Status::Pressed
                );
                widget::button::Style {
                    background: Some(Background::Color(p.card)),
                    text_color: if over { p.danger } else { p.ink },
                    border: Border {
                        color: if over { p.danger } else { p.line },
                        width: 1.0,
                        radius: 13.0.into(),
                    },
                    ..widget::button::Style::default()
                }
            }),
        t("common.remove"),
    )
}

/// One of the choices in a bar, with the key that picks it.
pub fn tab<'a, M: Clone + 'a>(
    content: impl text::IntoFragment<'a>,
    key: Option<String>,
    selected: bool,
) -> Button<'a, M> {
    let p = palette();
    let mut inside = widget::row![
        text(content)
            .size(CONTROL_TEXT)
            .font(if selected { medium() } else { regular() })
            .wrapping(text::Wrapping::None)
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if let Some(key) = key {
        inside = inside.push(label_text(
            key,
            11.0,
            if selected { p.accent } else { p.faint },
        ));
    }
    widget::button(inside)
        .padding([5.5, 10.0])
        .style(move |_, status| {
            let over = matches!(
                status,
                widget::button::Status::Hovered | widget::button::Status::Pressed
            );
            let (fill, ink) = if selected {
                (p.accent_soft, p.accent)
            } else if over {
                (p.hover, p.ink)
            } else {
                (Color::TRANSPARENT, p.muted)
            };
            widget::button::Style {
                background: Some(Background::Color(fill)),
                text_color: ink,
                border: Border {
                    radius: RADIUS.into(),
                    ..Border::default()
                },
                ..widget::button::Style::default()
            }
        })
}

/// One of a few choices, all of them in view.
pub fn segmented<'a, T: Clone + PartialEq + 'a, M: Clone + 'a>(
    current: &T,
    choices: &[(T, String)],
    pick: impl Fn(T) -> M,
) -> Element<'a, M> {
    let p = palette();
    let choices = choices.iter().map(|(value, name)| {
        let selected = value == current;
        widget::button(
            text(name.clone())
                .size(CONTROL_TEXT)
                .font(if selected { medium() } else { regular() })
                .wrapping(text::Wrapping::None),
        )
        .padding([4.5, 12.0])
        .on_press(pick(value.clone()))
        .style(move |_, status| {
            let over = matches!(
                status,
                widget::button::Status::Hovered | widget::button::Status::Pressed
            );
            widget::button::Style {
                background: selected.then_some(Background::Color(p.card)),
                text_color: if selected || over { p.ink } else { p.muted },
                border: Border {
                    radius: (RADIUS - 2.0).into(),
                    ..Border::default()
                },
                shadow: if selected {
                    Shadow {
                        color: alpha(Color::BLACK, 0.12),
                        offset: iced::Vector::new(0.0, 1.0),
                        blur_radius: 2.0,
                    }
                } else {
                    Shadow::default()
                },
                ..widget::button::Style::default()
            }
        })
        .into()
    });
    container(widget::Row::with_children(choices).spacing(2))
        .padding(3)
        .style(move |_| filled(p.selected, RADIUS + 1.0))
        .into()
}

/// A choice of a picker, shown by its name.
#[derive(Clone)]
pub struct Choice<T> {
    pub value: T,
    name: String,
}

impl<T: PartialEq> PartialEq for Choice<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T> fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// The picker `select` makes.
pub type Select<'a, T, M> = PickList<'a, Choice<T>, Vec<Choice<T>>, Choice<T>, M>;

/// One of many choices, in a menu. `shown` is the text on the button when
/// `current` is none of the choices.
pub fn select<'a, T: Clone + PartialEq + 'a, M: Clone + 'a>(
    shown: impl Into<String>,
    current: Option<T>,
    choices: Vec<(T, String)>,
    pick: impl Fn(T) -> M + 'a,
) -> Select<'a, T, M> {
    let p = palette();
    let choices: Vec<Choice<T>> = choices
        .into_iter()
        .map(|(value, name)| Choice { value, name })
        .collect();
    let selected = current.and_then(|current| choices.iter().find(|c| c.value == current).cloned());
    pick_list(choices, selected, move |choice: Choice<T>| {
        pick(choice.value)
    })
    .placeholder(shown)
    .text_size(13)
    .font(medium())
    .padding([CONTROL_PAD, 12.0])
    .style(move |_, status| {
        let active = !matches!(status, pick_list::Status::Active);
        pick_list::Style {
            text_color: p.ink,
            placeholder_color: p.ink,
            handle_color: p.muted,
            background: Background::Color(if active { p.hover } else { p.card }),
            border: Border {
                color: p.line,
                width: 1.0,
                radius: RADIUS.into(),
            },
        }
    })
    .menu_style(move |_| iced::overlay::menu::Style {
        background: Background::Color(p.card),
        border: Border {
            color: p.line,
            width: 1.0,
            radius: RADIUS.into(),
        },
        text_color: p.ink,
        selected_text_color: p.accent,
        selected_background: Background::Color(p.accent_soft),
        shadow: Shadow {
            color: alpha(Color::BLACK, 0.18),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
    })
}

fn field_border(focused: bool, hovered: bool) -> Border {
    let p = palette();
    Border {
        color: if focused {
            p.accent
        } else if hovered {
            p.faint
        } else {
            p.line
        },
        width: 1.0,
        radius: RADIUS.into(),
    }
}

/// A one-line text field.
pub fn input<'a, M: Clone + 'a>(hint: &str, value: &str) -> TextInput<'a, M> {
    let p = palette();
    text_input(hint, value)
        .size(BODY)
        .padding([6.5, 10.0])
        .style(move |_, status| text_input::Style {
            background: Background::Color(p.page),
            border: field_border(
                matches!(status, text_input::Status::Focused { .. }),
                matches!(status, text_input::Status::Hovered),
            ),
            icon: p.muted,
            placeholder: p.faint,
            value: if matches!(status, text_input::Status::Disabled) {
                p.faint
            } else {
                p.ink
            },
            selection: alpha(p.accent, 0.28),
        })
}

/// A text field of several lines.
pub fn editor<'a, M: Clone + 'a>(
    content: &'a text_editor::Content,
) -> TextEditor<'a, iced::advanced::text::highlighter::PlainText, M> {
    let p = palette();
    text_editor(content)
        .size(BODY)
        .padding([8, 10])
        .style(move |_, status| text_editor::Style {
            background: Background::Color(p.page),
            border: field_border(
                matches!(status, text_editor::Status::Focused { .. }),
                matches!(status, text_editor::Status::Hovered),
            ),
            placeholder: p.faint,
            value: p.ink,
            selection: alpha(p.accent, 0.28),
        })
}

/// Content that scrolls, with a thin bar.
pub fn scroll<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Scrollable<'a, M> {
    let p = palette();
    scrollable(content)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(6)
                .scroller_width(6)
                .margin(2),
        ))
        .style(move |theme, status| {
            let active = !matches!(status, scrollable::Status::Active { .. });
            let rail = scrollable::Rail {
                background: None,
                border: Border::default(),
                scroller: scrollable::Scroller {
                    background: Background::Color(alpha(p.faint, if active { 0.7 } else { 0.35 })),
                    border: Border {
                        radius: 3.0.into(),
                        ..Border::default()
                    },
                },
            };
            scrollable::Style {
                vertical_rail: rail,
                horizontal_rail: rail,
                ..scrollable::default(theme, status)
            }
        })
}

/// The height a list scrolls past, and the height of its rows.
pub const LIST_TEXT: f32 = 13.0;
pub const LIST_HEIGHT: f32 = 262.0;
pub const LIST_ROW: f32 = 34.0;

/// A picker in a list's row: smaller than the row, and without a frame
/// until the pointer is over it, so the rows keep their air.
pub fn in_list<'a, T: Clone + PartialEq + 'a, M: Clone + 'a>(
    select: Select<'a, T, M>,
) -> Select<'a, T, M> {
    let p = palette();
    select
        .text_size(SMALL)
        .padding([4.0, 8.0])
        .style(move |_, status| {
            let active = !matches!(status, pick_list::Status::Active);
            pick_list::Style {
                text_color: p.ink,
                placeholder_color: p.ink,
                handle_color: p.muted,
                background: Background::Color(if active { p.hover } else { Color::TRANSPARENT }),
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
            }
        })
}

/// What sets a list apart from the settings around it: a box of its own
/// in the card, a shade apart, with rows closer together than settings.
fn list_box<'a, M: 'a>(caption: String, rows: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let p = palette();
    // The line on top says what the rows are, as a table's head does.
    let head = container(label_text(caption, 11.5, p.muted).font(medium()))
        .padding(Padding::from([5.0, 6.0]).left(12))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.hover)),
            ..container::Style::default()
        });
    container(column![head, divider(), rows.into()])
        .width(Length::Fill)
        .padding(1)
        .clip(true)
        .style(move |_| container::Style {
            border: Border {
                color: p.line,
                width: 1.0,
                radius: RADIUS.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A list inside a card: rows with a line between them in a box of their
/// own, scrolling past a height.
pub fn list<'a, M: 'a>(caption: impl Into<String>, rows: Vec<Element<'a, M>>) -> Element<'a, M> {
    let caption = caption.into();
    let count = rows.len();
    let faint = alpha(palette().line, 0.6);
    let mut lines = Column::new().width(Length::Fill);
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            lines = lines.push(
                container(space().width(Length::Fill).height(1)).style(move |_| filled(faint, 0.0)),
            );
        }
        lines = lines.push(row);
    }
    if count as f32 * (LIST_ROW + 1.0) <= LIST_HEIGHT {
        list_box(caption, lines)
    } else {
        list_box(caption, scroll(lines).height(LIST_HEIGHT))
    }
}

/// A list's row: a name, a muted detail, and controls at its end.
pub struct ListRow<'a, M> {
    name: String,
    detail: Option<String>,
    trailing: Vec<Element<'a, M>>,
}

pub fn list_row<'a, M>(name: impl Into<String>) -> ListRow<'a, M> {
    ListRow {
        name: name.into(),
        detail: None,
        trailing: Vec::new(),
    }
}

impl<'a, M: 'a> ListRow<'a, M> {
    pub fn detail(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.detail = (!text.is_empty()).then_some(text);
        self
    }

    pub fn trailing(mut self, element: impl Into<Element<'a, M>>) -> Self {
        self.trailing.push(element.into());
        self
    }
}

impl<'a, M: 'a> From<ListRow<'a, M>> for Element<'a, M> {
    fn from(item: ListRow<'a, M>) -> Self {
        let p = palette();
        let mut line = widget::row![
            container(label_text(item.name, LIST_TEXT, p.ink).wrapping(text::Wrapping::None))
                .width(Length::Fill)
                .clip(true)
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if let Some(detail) = item.detail {
            line = line.push(label_text(detail, SMALL, p.muted).wrapping(text::Wrapping::None));
        }
        for trailing in item.trailing {
            line = line.push(trailing);
        }
        container(line)
            .padding(Padding::from([1.0, 6.0]).left(12))
            .height(LIST_ROW)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .clip(true)
            .into()
    }
}

/// A file's or folder's path, with a button that copies it.
pub fn path<'a, M: Clone + 'a>(
    path: &std::path::Path,
    copy: impl Fn(String) -> M,
) -> Element<'a, M> {
    let p = palette();
    let shown = path.display().to_string();
    widget::row![
        label_text(shown.clone(), 12.0, p.muted)
            .font(mono_font())
            .wrapping(text::Wrapping::Glyph)
            .width(Length::Fill),
        icon_button(Icon::Copy, t("common.copy"), Some(copy(shown)))
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .into()
}

fn item_style(
    selected: Color,
    on: bool,
) -> impl Fn(&iced::Theme, widget::button::Status) -> widget::button::Style {
    let p = palette();
    move |_, status| {
        let over = matches!(
            status,
            widget::button::Status::Hovered | widget::button::Status::Pressed
        );
        widget::button::Style {
            background: Some(Background::Color(if on {
                selected
            } else if over {
                p.hover
            } else {
                Color::TRANSPARENT
            })),
            text_color: if on || over { p.ink } else { p.muted },
            border: Border {
                radius: RADIUS.into(),
                ..Border::default()
            },
            ..widget::button::Style::default()
        }
    }
}

/// An entry of the sidebar.
pub fn nav_item<'a, M: Clone + 'a>(
    symbol: Icon,
    content: impl text::IntoFragment<'a>,
    selected: bool,
) -> Button<'a, M> {
    let p = palette();
    let ink = if selected { p.ink } else { p.muted };
    widget::button(
        widget::row![
            if selected {
                icon_filled(symbol, 16.0, ink)
            } else {
                icon(symbol, 16.0, ink)
            },
            text(content)
                .size(BODY)
                .font(if selected { medium() } else { regular() })
                .wrapping(text::Wrapping::None)
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([8, 10])
    .width(Length::Fill)
    .clip(true)
    .style(item_style(p.selected, selected))
}

/// The shade over a page while something is open over it.
pub fn scrim<'a, M: 'a>() -> Element<'a, M> {
    container(space().width(Length::Fill).height(Length::Fill))
        .style(|_| filled(alpha(Color::BLACK, 0.28), 0.0))
        .into()
}

/// The top of the sidebar: the program's name and the button that closes it.
pub fn nav_head<'a, M: 'a>(name: &'a str, button: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let name = text(name)
        .size(16)
        .font(semibold())
        .color(palette().ink)
        .width(Length::Fill);
    container(widget::row![name, button.into()].align_y(Alignment::Center))
        .padding(Padding::from([0, 2]).left(10).bottom(8))
        .into()
}

/// A control among the sidebar's items.
pub fn nav_control<'a, M: 'a>(control: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(control)
        .padding(Padding::from([0, 2]).bottom(6))
        .width(Length::Fill)
        .into()
}

/// The room around a page; `beside` is with the sidebar next to it.
pub fn page_padding(side: f32, beside: bool) -> Padding {
    Padding::from([0.0, side])
        .top(if beside { 32 } else { 12 })
        .bottom(48)
}

/// The button above a page that brings the sidebar back.
pub fn page_opener<'a, M: 'a>(button: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(button)
        .padding(Padding::from([8, 10]).bottom(0))
        .into()
}

/// A group's heading in the sidebar or in a list on a card's side.
pub fn nav_heading<'a, M: 'a>(content: impl text::IntoFragment<'a>) -> Element<'a, M> {
    container(label_text(content, 11.5, palette().faint).font(medium()))
        .padding(Padding::from([0, 10]).top(NAV_GAP).bottom(6))
        .into()
}

/// An entry of a list a card splits off on its side (actions, models).
pub fn side_item<'a, M: Clone + 'a>(
    content: impl text::IntoFragment<'a>,
    detail: impl Into<String>,
    selected: bool,
) -> Button<'a, M> {
    let p = palette();
    let detail = detail.into();
    let mut line = widget::row![
        container(
            text(content)
                .size(BODY)
                .color(p.ink)
                .font(if selected { medium() } else { regular() })
                .wrapping(text::Wrapping::None)
        )
        .width(Length::Fill)
        .clip(true)
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if !detail.is_empty() {
        line = line.push(label_text(detail, 12.0, p.muted).wrapping(text::Wrapping::None));
    }
    widget::button(line)
        .padding([8, 10])
        .width(Length::Fill)
        .clip(true)
        .style(item_style(p.accent_soft, selected))
}

/// A card split into a list on its side and what is selected in it; the
/// two stack when they don't fit next to each other.
pub fn split<'a, M: 'a>(
    side: impl Into<Element<'a, M>>,
    main: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let p = palette();
    let side = container(side).padding(8);
    let main = container(main).padding(PAD_X).width(Length::Fill);
    if stacked() {
        column![side.width(Length::Fill), divider(), main].into()
    } else {
        // The line is drawn over the two, so it is as tall as the card.
        let rule =
            container(space().width(1).height(Length::Fill)).style(move |_| filled(p.line, 0.0));
        stack![
            widget::row![side.width(SPLIT_SIDE), space().width(1), main],
            widget::row![space().width(SPLIT_SIDE), rule]
        ]
        .into()
    }
}

/// A field with its name above it, for forms inside a card.
pub fn field<'a, M: 'a>(
    name: impl text::IntoFragment<'a>,
    control: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    column![
        label_text(name, SMALL, palette().muted).font(medium()),
        control.into()
    ]
    .spacing(GAP_CLOSE)
    .width(Length::Fill)
    .into()
}

/// Controls in a line that wraps.
pub fn line<'a, M: 'a>(children: Vec<Element<'a, M>>) -> Element<'a, M> {
    widget::Row::with_children(children)
        .spacing(GAP)
        .align_y(Alignment::Center)
        .wrap()
        .into()
}

/// How far something has come, from 0 to 1.
pub fn progress<'a, M: 'a>(done: f32) -> Element<'a, M> {
    let p = palette();
    progress_bar(0.0..=1.0, done.clamp(0.0, 1.0))
        .girth(6)
        .style(move |_| progress_bar::Style {
            background: Background::Color(p.selected),
            bar: Background::Color(p.accent),
            border: Border {
                radius: 3.0.into(),
                ..Border::default()
            },
        })
        .into()
}

/// What floats over the page: a few words about the settings' state and
/// the buttons for it.
pub fn floating<'a, M: 'a>(
    state: impl Into<Element<'a, M>>,
    buttons: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let p = palette();
    // Buttons sit as far from the edge on every side; words alone get
    // the same room left and right.
    let padding = if buttons.is_empty() {
        Padding::from([12.0, 18.0])
    } else {
        Padding::from(10.0).left(16)
    };
    let content = widget::Row::new()
        .spacing(12)
        .align_y(Alignment::Center)
        .push(state)
        .extend(buttons);
    container(content)
        .padding(padding)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.card)),
            border: Border {
                radius: CARD_RADIUS.into(),
                width: 1.0,
                color: p.line,
            },
            shadow: Shadow {
                color: alpha(Color::BLACK, 0.18),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 20.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// How wide the menu of a `more` button is.
const MENU_WIDTH: f32 = 168.0;

/// A square button that opens a short menu of what else can be done.
pub fn more<'a, T: Clone + PartialEq + 'a, M: Clone + 'a>(
    choices: Vec<(T, String)>,
    pick: impl Fn(T) -> M + 'a,
) -> Element<'a, M> {
    let choices = choices
        .into_iter()
        .map(|(value, name)| Choice { value, name })
        .collect();
    let symbol = container(icon(Icon::Ellipsis, 16.0, palette().ink))
        .center_x(CONTROL)
        .center_y(CONTROL);
    tip(
        Element::new(More {
            symbol: symbol.into(),
            choices,
            pick: Box::new(move |choice: Choice<T>| pick(choice.value)),
            menu: Box::new(|_| menu_style()),
        }),
        t("common.more"),
    )
}

fn menu_style() -> iced::overlay::menu::Style {
    let p = palette();
    iced::overlay::menu::Style {
        background: Background::Color(p.card),
        border: Border {
            color: p.line,
            width: 1.0,
            radius: RADIUS.into(),
        },
        text_color: p.ink,
        selected_text_color: p.accent,
        selected_background: Background::Color(p.accent_soft),
        shadow: Shadow {
            color: alpha(Color::BLACK, 0.18),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
    }
}

struct More<'a, T, M> {
    symbol: Element<'a, M>,
    choices: Vec<Choice<T>>,
    pick: Box<dyn Fn(Choice<T>) -> M + 'a>,
    menu: iced::overlay::menu::StyleFn<'a, iced::Theme>,
}

struct MoreState {
    menu: iced::overlay::menu::State,
    open: bool,
    hovered: Option<usize>,
    over: bool,
}

impl<T: Clone, M: Clone> Widget<M, iced::Theme, iced::Renderer> for More<'_, T, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<MoreState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(MoreState {
            menu: iced::overlay::menu::State::new(),
            open: false,
            hovered: None,
            over: false,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.symbol)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.symbol));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(CONTROL), Length::Fixed(CONTROL))
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let symbol = (self.symbol.as_widget_mut()).layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(Size::new(CONTROL, CONTROL), vec![symbol])
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<MoreState>();
        let over = cursor.is_over(layout.bounds());
        if over != state.over {
            state.over = over;
            shell.request_redraw();
        }
        let pressed = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                | Event::Touch(iced::touch::Event::FingerPressed { .. })
        );
        if pressed && (state.open || over) {
            // A press the menu didn't take was beside it, or on the button.
            state.open = !state.open;
            state.hovered = None;
            shell.capture_event();
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let p = palette();
        let state = tree.state.downcast_ref::<MoreState>();
        renderer.fill_quad(
            renderer::Quad {
                bounds: layout.bounds(),
                border: Border {
                    color: p.line,
                    width: 1.0,
                    radius: RADIUS.into(),
                },
                ..renderer::Quad::default()
            },
            if state.open || state.over {
                p.hover
            } else {
                p.card
            },
        );
        if let Some(place) = layout.children().next() {
            self.symbol.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                place,
                cursor,
                viewport,
            );
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        let state = tree.state.downcast_mut::<MoreState>();
        if !state.open {
            return None;
        }
        let MoreState {
            menu,
            open,
            hovered,
            ..
        } = state;
        let pick = &self.pick;
        let bounds = layout.bounds();
        let menu = iced::overlay::menu::Menu::new(
            menu,
            &self.choices,
            hovered,
            move |choice| {
                *open = false;
                pick(choice)
            },
            None,
            &self.menu,
        )
        .width(MENU_WIDTH)
        .padding([CONTROL_PAD, 12.0])
        .font(medium())
        .text_size(13);
        // The menu ends where the button does, so it stays in the window.
        let start = Vector::new(bounds.width - MENU_WIDTH, 0.0);
        Some(menu.overlay(
            layout.position() + translation + start,
            *viewport,
            bounds.height,
            Length::Shrink,
        ))
    }
}

/// A filled area along an edge of the window.
pub fn bar<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    fill: Color,
) -> container::Container<'a, M> {
    container(content).style(move |_| filled(fill, 0.0))
}

/// A `path` as a row's wide control: next to the text it is only as wide
/// as the path, up to a limit that leaves room for the text.
pub fn path_control<'a, M: Clone + 'a>(
    file: &std::path::Path,
    copy: impl Fn(String) -> M,
) -> Element<'a, M> {
    if tight() {
        return path(file, copy);
    }
    let shown = file.display().to_string();
    widget::row![
        container(
            label_text(shown.clone(), 12.0, palette().muted)
                .font(mono_font())
                .wrapping(text::Wrapping::Glyph)
        )
        .max_width(420),
        icon_button(Icon::Copy, t("common.copy"), Some(copy(shown)))
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .into()
}

/// Two things at the ends of a line; the second goes under the first when
/// they don't fit next to each other.
pub fn ends<'a, M: 'a>(
    start: impl Into<Element<'a, M>>,
    end: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    if tight() {
        return column![start.into(), end.into()].spacing(12).into();
    }
    widget::row![start.into(), space().width(Length::Fill), end.into()]
        .align_y(Alignment::Center)
        .into()
}

/// A box to tick, with what it says next to it.
pub fn checkbox<'a, M: 'a>(
    content: impl text::IntoFragment<'a>,
    on: bool,
    change: impl Fn(bool) -> M + 'a,
) -> Element<'a, M> {
    let p = palette();
    widget::checkbox(on)
        .label(content)
        .on_toggle(change)
        .text_size(BODY)
        .style(move |_, status| {
            let over = matches!(status, widget::checkbox::Status::Hovered { .. });
            widget::checkbox::Style {
                background: Background::Color(if on { p.accent } else { p.page }),
                icon_color: p.accent_ink,
                border: Border {
                    color: if on {
                        p.accent
                    } else if over {
                        p.faint
                    } else {
                        p.line
                    },
                    width: 1.0,
                    radius: 4.0.into(),
                },
                text_color: Some(p.ink),
            }
        })
        .into()
}

/// A `list` that builds only the rows in view: there can be 30,000.
pub fn long_list<'a, M: 'a>(
    caption: impl Into<String>,
    count: usize,
    row: impl Fn(usize) -> Element<'a, M> + 'a,
) -> Element<'a, M> {
    let rows = Element::new(Rows {
        count,
        row: Box::new(row),
        built: Vec::new(),
    });
    if count as f32 * ROW_STEP <= LIST_HEIGHT {
        list_box(caption.into(), rows)
    } else {
        list_box(caption.into(), scroll(rows).height(LIST_HEIGHT))
    }
}

/// From the top of one row to the next: a row and the line under it.
const ROW_STEP: f32 = LIST_ROW + 1.0;

/// The rows built above and below the ones in view.
const SPARE_ROWS: usize = 8;

struct Rows<'a, M> {
    count: usize,
    row: Box<dyn Fn(usize) -> Element<'a, M> + 'a>,
    built: Vec<Element<'a, M>>,
}

/// The rows that are built, kept between frames.
struct Built(Range<usize>);

impl<M> Widget<M, iced::Theme, iced::Renderer> for Rows<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Built>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Built(0..(LIST_HEIGHT / ROW_STEP) as usize + SPARE_ROWS))
    }

    fn diff(&self, _: &mut Tree) {
        // The rows are built in `layout`.
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let Built(range) = tree.state.downcast_ref();
        let first = range.start.min(self.count);
        self.built = (first..range.end.min(self.count)).map(&self.row).collect();
        tree.diff_children(&self.built);
        let width = limits.max().width;
        let row = layout::Limits::new(Size::ZERO, Size::new(width, LIST_ROW));
        let nodes = self
            .built
            .iter_mut()
            .zip(&mut tree.children)
            .enumerate()
            .map(|(i, (child, tree))| {
                child
                    .as_widget_mut()
                    .layout(tree, renderer, &row)
                    .move_to((0.0, (first + i) as f32 * ROW_STEP))
            })
            .collect();
        let height = (self.count as f32 * ROW_STEP - 1.0).max(0.0);
        layout::Node::with_children(Size::new(width, height), nodes)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        for ((child, tree), layout) in self
            .built
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            child.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
        // A frame starts with an event, so rows scrolled into view are
        // built before they are drawn.
        let top = viewport.y - layout.bounds().y;
        let first = ((top / ROW_STEP).max(0.0) as usize).min(self.count);
        let end = ((top + viewport.height) / ROW_STEP).ceil().max(0.0) as usize;
        let end = end.clamp(first, self.count);
        let Built(range) = tree.state.downcast_mut();
        if first < range.start || end > range.end {
            *range = first.saturating_sub(SPARE_ROWS)..end + SPARE_ROWS;
            shell.invalidate_layout();
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let faint = alpha(palette().line, 0.6);
        for ((child, tree), row) in self.built.iter().zip(&tree.children).zip(layout.children()) {
            let bounds = row.bounds();
            if !bounds.intersects(viewport) {
                continue;
            }
            if bounds.y > layout.bounds().y {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            y: bounds.y - 1.0,
                            height: 1.0,
                            ..bounds
                        },
                        ..renderer::Quad::default()
                    },
                    faint,
                );
            }
            child
                .as_widget()
                .draw(tree, renderer, theme, style, row, cursor, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.built
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((child, tree), layout)| {
                child
                    .as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((child, tree), layout) in self
                .built
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                child
                    .as_widget_mut()
                    .operate(tree, layout, renderer, operation);
            }
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        overlay::from_children(
            &mut self.built,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// Text of the user's own or a model's, which may hold long unbroken words.
pub fn prose<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    body(content).wrapping(text::Wrapping::WordOrGlyph)
}

/// Text set apart by a line on its left: what something was before.
pub fn quote<'a, M: 'a>(content: impl text::IntoFragment<'a>) -> Element<'a, M> {
    let p = palette();
    stack![
        container(prose(content).color(p.muted))
            .padding(Padding::ZERO.left(14))
            .width(Length::Fill),
        container(space().width(2).height(Length::Fill)).style(move |_| filled(p.line, 0.0)),
    ]
    .into()
}

/// A small heading that a click opens and closes.
pub fn disclosure<'a, M: Clone + 'a>(
    content: impl text::IntoFragment<'a>,
    open: bool,
    press: M,
) -> Element<'a, M> {
    let p = palette();
    let chevron = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    widget::button(
        widget::row![icon(chevron, 12.0, p.muted), text(content).size(SMALL)]
            .spacing(4)
            .align_y(Alignment::Center),
    )
    .padding(0)
    .on_press(press)
    .style(move |_, status| widget::button::Style {
        text_color: match status {
            widget::button::Status::Hovered | widget::button::Status::Pressed => p.ink,
            _ => p.muted,
        },
        ..widget::button::Style::default()
    })
    .into()
}

/// Something that went well.
pub fn success<'a, M: 'a>(content: impl text::IntoFragment<'a>) -> Element<'a, M> {
    let p = palette();
    widget::row![
        icon(Icon::Check, 14.0, p.success),
        label_text(content, BODY, p.success).font(medium())
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// Work going on, `turn` of the way through the symbol's rotation.
pub fn working<'a, M: 'a>(content: impl text::IntoFragment<'a>, turn: f32) -> Element<'a, M> {
    const STEPS: usize = 16;
    static LOADER: OnceLock<Vec<svg::Handle>> = OnceLock::new();
    let p = palette();
    // Lucide's loader-circle, turned in the picture itself: the software
    // renderer draws a rotated `Svg` in the wrong place on a scaled display.
    let steps = LOADER.get_or_init(|| {
        (0..STEPS)
            .map(|i| {
                let angle = i * 360 / STEPS;
                svg::Handle::from_memory(
                    format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path transform="rotate({angle} 12 12)" d="M21 12a9 9 0 1 1-6.219-8.56"/></svg>"#
                    )
                    .into_bytes(),
                )
            })
            .collect()
    });
    let step = (turn * STEPS as f32) as usize % STEPS;
    widget::row![
        svg(steps[step].clone())
            .width(14)
            .height(14)
            .style(move |_, _| svg::Style {
                color: Some(p.accent)
            }),
        label_text(content, BODY, p.muted)
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// The changes in the text itself: what goes is struck out. A click on a
/// change sends its place in `pieces`.
pub fn diff<'a, M: Clone + 'a>(
    pieces: &'a [prism_diff::Piece],
    press: impl Fn(usize) -> M + 'a,
) -> Element<'a, M> {
    use prism_diff::Piece;
    use widget::span;

    let p = palette();
    let mut spans: Vec<text::Span<'a, usize, Font>> = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Same(same) => spans.push(span(same.as_str())),
            Piece::Change { old, new, accepted } => {
                let strike = |text: &'a str, color| span(text).color(color).strikethrough(true);
                let kept = |text: &'a str, color, fill: Color| {
                    span(text)
                        .color(color)
                        .background(fill)
                        .border(iced::border::rounded(3))
                };
                let (before, after) = if *accepted {
                    (strike(old, p.danger), kept(new, p.added, p.added_soft))
                } else {
                    (kept(old, p.ink, p.selected), strike(new, p.faint))
                };
                if !old.is_empty() {
                    spans.push(before.link(i));
                }
                if !new.is_empty() {
                    spans.push(after.link(i));
                }
            }
        }
    }
    widget::rich_text(spans)
        .size(BODY)
        .line_height(iced::Pixels(24.0))
        .color(p.ink)
        .wrapping(text::Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .on_link_click(press)
        .into()
}

/// One line of quiet text that is cut off where its room ends.
pub fn status_line<'a, M: 'a>(content: impl text::IntoFragment<'a>) -> Element<'a, M> {
    container(label_text(content, SMALL, palette().faint).wrapping(text::Wrapping::None))
        .width(Length::Fill)
        .clip(true)
        .into()
}

/// Shows `content` and sees each key press before the field typed in does.
/// `press` gives the message for a key, and whether the key ends here
/// instead of going on to the content.
pub fn keys<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    press: impl Fn(&iced::keyboard::Event) -> Option<(M, bool)> + 'a,
) -> Element<'a, M> {
    Element::new(Keys {
        content: content.into(),
        press: Box::new(press),
    })
}

type Press<'a, M> = Box<dyn Fn(&iced::keyboard::Event) -> Option<(M, bool)> + 'a>;

struct Keys<'a, M> {
    content: Element<'a, M>,
    press: Press<'a, M>,
}

impl<M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for Keys<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> iced::Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, M>,
        viewport: &iced::Rectangle,
    ) {
        if let iced::Event::Keyboard(key @ iced::keyboard::Event::KeyPressed { .. }) = event
            && let Some((message, ends)) = (self.press)(key)
        {
            shell.publish(message);
            if ends {
                shell.capture_event();
                return;
            }
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &iced::Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

/// The way to a screen, set like a page's title: each level above it
/// goes back there.
pub fn crumbs<'a, M: Clone + 'a>(
    levels: Vec<(String, M)>,
    here: impl text::IntoFragment<'a>,
) -> Element<'a, M> {
    let p = palette();
    let mut path = widget::Row::new().spacing(8).align_y(Alignment::Center);
    for (name, press) in levels {
        let level = widget::button(text(name).size(TITLE).font(semibold()))
            .padding(0)
            .on_press(press)
            .style(|_, status| {
                let p = palette();
                widget::button::Style {
                    text_color: match status {
                        widget::button::Status::Hovered | widget::button::Status::Pressed => p.ink,
                        _ => p.muted,
                    },
                    ..Default::default()
                }
            });
        path = path
            .push(level)
            .push(icon(Icon::ChevronRight, 18.0, p.faint));
    }
    path.push(label_text(here, TITLE, p.ink).font(semibold()))
        .wrap()
        .into()
}

/// An entry that a click opens or selects: its name, what it holds, and
/// marks and controls at its end.
pub struct Entry<'a, M> {
    title: String,
    detail: String,
    press: M,
    number: Option<usize>,
    trailing: Vec<Element<'a, M>>,
    grip: Option<M>,
    opens: bool,
    selected: bool,
    lifted: bool,
}

pub fn entry<'a, M>(title: impl Into<String>, detail: impl Into<String>, press: M) -> Entry<'a, M> {
    Entry {
        title: title.into(),
        detail: detail.into(),
        press,
        number: None,
        trailing: Vec::new(),
        grip: None,
        opens: false,
        selected: false,
        lifted: false,
    }
}

impl<'a, M: Clone + 'a> Entry<'a, M> {
    /// Its place among the others.
    pub fn number(mut self, number: usize) -> Self {
        self.number = Some(number);
        self
    }

    /// A row of a section's card that opens a screen of its own.
    pub fn opens(mut self) -> Self {
        self.opens = true;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// A grip to drag it by to another place; `press` starts the drag.
    pub fn grip(mut self, press: M) -> Self {
        self.grip = Some(press);
        self
    }

    /// It is being dragged.
    pub fn lifted(mut self, lifted: bool) -> Self {
        self.lifted = lifted;
        self
    }

    pub fn trailing(mut self, element: impl Into<Element<'a, M>>) -> Self {
        self.trailing.push(element.into());
        self
    }

    /// A sign at its end that something in it is wrong.
    pub fn problem(self, why: Option<String>) -> Self {
        match why {
            Some(why) => self.sign(Icon::Alert, palette().danger, why),
            None => self,
        }
    }

    /// A sign at its end that it has conditions.
    pub fn conditions(self, what: Option<String>) -> Self {
        match what {
            Some(what) => self.sign(Icon::Route, palette().muted, what),
            None => self,
        }
    }

    fn sign(self, symbol: Icon, color: Color, hint: String) -> Self {
        self.trailing(tip(icon(symbol, 15.0, color), hint))
    }
}

impl<'a, M: Clone + 'a> From<Entry<'a, M>> for Element<'a, M> {
    fn from(entry: Entry<'a, M>) -> Self {
        let p = palette();
        let lifted = entry.lifted;
        let mut line = widget::Row::new()
            .spacing(if entry.opens { 12 } else { 8 })
            .align_y(Alignment::Center);
        if let Some(press) = entry.grip {
            let grip = container(icon(Icon::Grip, 16.0, p.faint)).padding([8, 2]);
            line = line.push(
                widget::mouse_area(grip)
                    .on_press(press)
                    .interaction(mouse::Interaction::Grab),
            );
        }
        if let Some(number) = entry.number {
            // As wide for every digit, so that the names line up.
            let number = badge(number.to_string(), true);
            line = line.push(container(number).center_x(24));
        }
        let title = label_text(entry.title, BODY, p.ink).font(medium());
        let mut names = Column::new().width(Length::Fill);
        if entry.opens {
            names = names.spacing(3).push(title);
            if !entry.detail.is_empty() {
                names = names.push(
                    label_text(entry.detail, SMALL, p.muted)
                        .line_height(1.5)
                        .wrapping(text::Wrapping::WordOrGlyph),
                );
            }
        } else {
            let one_line = |text: Text<'a>| {
                container(text.wrapping(text::Wrapping::None))
                    .width(Length::Fill)
                    .clip(true)
            };
            names = names.spacing(2).push(one_line(title));
            if !entry.detail.is_empty() {
                names = names.push(one_line(label_text(entry.detail, 12.0, p.muted)));
            }
        }
        line = line.push(names);
        for trailing in entry.trailing {
            line = line.push(trailing);
        }
        if entry.opens {
            line = line.push(icon(Icon::ChevronRight, 16.0, p.faint));
        }
        let look = item_style(p.accent_soft, entry.selected || lifted);
        // Inside a section's card the text lines up with the other rows'.
        let inset = if entry.opens { 4.0 } else { 0.0 };
        let padding = if entry.opens {
            Padding::from([PAD_Y - inset, PAD_X - inset])
        } else {
            Padding::from([6, 8])
        };
        container(
            widget::button(line)
                .padding(padding)
                .width(Length::Fill)
                .on_press(entry.press)
                .style(move |theme, status| {
                    let mut style = look(theme, status);
                    if lifted {
                        style.border.color = p.accent;
                        style.border.width = 1.0;
                    }
                    style
                }),
        )
        .padding(inset)
        .into()
    }
}

/// The edge of an entry where something dragged lands.
#[derive(Clone, Copy, PartialEq)]
pub enum Edge {
    Top,
    Bottom,
}

/// A place something dragged can be let go over; `enter` says the pointer
/// came over it, and a line shows at the edge where it would land.
pub fn drop_place<'a, M: Clone + 'a>(
    content: impl Into<Element<'a, M>>,
    lands: Option<Edge>,
    enter: M,
) -> Element<'a, M> {
    let p = palette();
    let line = lands.map(|edge| {
        container(
            container(space().width(Length::Fill).height(3)).style(move |_| filled(p.accent, 1.5)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(match edge {
            Edge::Top => Alignment::Start,
            Edge::Bottom => Alignment::End,
        })
    });
    widget::mouse_area(stack![content.into()].push(line))
        .on_enter(enter.clone())
        .on_move(move |_| enter.clone())
        .interaction(mouse::Interaction::Grabbing)
        .into()
}

/// The side of a split card alone, where it has a screen of its own.
pub fn side<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content).padding(8).width(Length::Fill).into()
}

/// A list on a card's side: its heading, its entries, and what adds one.
pub fn side_list<'a, M: 'a>(
    title: impl text::IntoFragment<'a>,
    about: impl text::IntoFragment<'a>,
    entries: Vec<Element<'a, M>>,
    add: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let head = column![label(title), note(about)].spacing(3);
    let mut all = Column::new()
        .spacing(8)
        .width(Length::Fill)
        .push(container(head).padding([6, 8]));
    if !entries.is_empty() {
        all = all.push(Column::with_children(entries).spacing(2));
    }
    all.push(add).into()
}

/// The properties of what is selected: a head with its place, its name,
/// and its buttons, and its fields under it.
pub struct Panel<'a, M> {
    number: Option<usize>,
    title: String,
    trailing: Vec<Element<'a, M>>,
    rows: Vec<Element<'a, M>>,
}

pub fn panel<'a, M>(title: impl Into<String>) -> Panel<'a, M> {
    Panel {
        number: None,
        title: title.into(),
        trailing: Vec::new(),
        rows: Vec::new(),
    }
}

impl<'a, M: 'a> Panel<'a, M> {
    pub fn number(mut self, number: usize) -> Self {
        self.number = Some(number);
        self
    }

    pub fn trailing(mut self, element: impl Into<Element<'a, M>>) -> Self {
        self.trailing.push(element.into());
        self
    }

    pub fn push(mut self, row: impl Into<Element<'a, M>>) -> Self {
        self.rows.push(row.into());
        self
    }
}

impl<'a, M: 'a> From<Panel<'a, M>> for Element<'a, M> {
    fn from(panel: Panel<'a, M>) -> Self {
        let mut head = widget::Row::new().spacing(8).align_y(Alignment::Center);
        if let Some(number) = panel.number {
            head = head.push(badge(number.to_string(), true));
        }
        head = head.push(label(panel.title).width(Length::Fill));
        head = head.push(widget::Row::with_children(panel.trailing));
        let mut all = column![head].spacing(16).width(Length::Fill);
        for row in panel.rows {
            all = all.push(row);
        }
        all.into()
    }
}

/// A variable's name as it is written, which a click does something with.
pub fn variable<'a, M: Clone + 'a>(
    content: impl text::IntoFragment<'a>,
    press: M,
) -> Element<'a, M> {
    let p = palette();
    widget::button(
        text(content)
            .size(12)
            .font(mono_font())
            .wrapping(text::Wrapping::None),
    )
    .padding([3, 8])
    .on_press(press)
    .style(move |_, status| widget::button::Style {
        background: Some(Background::Color(match status {
            widget::button::Status::Hovered | widget::button::Status::Pressed => {
                alpha(p.accent, 0.22)
            }
            _ => p.accent_soft,
        })),
        text_color: p.accent,
        border: Border {
            radius: 6.0.into(),
            ..Border::default()
        },
        ..widget::button::Style::default()
    })
    .into()
}

/// What something is set to, as a badge, in gray when it is off, with a
/// mark before it that says more (an input method and its keyboard).
pub fn state<'a, M: 'a>(
    content: impl text::IntoFragment<'a>,
    mark: Option<String>,
    on: bool,
) -> Element<'a, M> {
    let p = palette();
    let (fill, ink) = if on {
        (p.selected, p.ink)
    } else {
        (alpha(p.selected, 0.5), p.faint)
    };
    let name = container(label_text(content, 12.0, ink).font(medium()))
        .padding([3, 8])
        .style(move |_| filled(fill, 10.0));
    match mark {
        Some(mark) => widget::row![label_text(mark, SMALL, p.muted), name]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        None => name.into(),
    }
}
