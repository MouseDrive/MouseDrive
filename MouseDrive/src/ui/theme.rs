#![deny(unsafe_code)]

use eframe::egui::gui_zoom::kb_shortcuts;
use eframe::egui::style::HandleShape;
use std::sync::Arc;

use eframe::egui::{
    Button, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    KeyboardShortcut, Margin, Response, RichText, Stroke, Style, TextStyle, Theme, Ui, Vec2,
    Visuals, pos2, vec2,
};
use mousedrive::config::{Config, UI_ZOOM_RANGE};
use mousedrive::status::{AppStatus, status_rgb};

pub const ACCENT: Color32 = Color32::from_rgb(255, 40, 0);
pub const PRIMARY: Color32 = Color32::from_rgb(197, 30, 22);
pub const BACKGROUND: Color32 = Color32::from_rgb(12, 13, 13);
pub const SURFACE: Color32 = Color32::from_rgb(21, 22, 22);
pub const ELEVATED: Color32 = Color32::from_rgb(33, 33, 32);
pub const BORDER: Color32 = Color32::from_rgb(65, 62, 58);
pub const TEXT: Color32 = Color32::from_rgb(244, 237, 225);
pub const MUTED: Color32 = Color32::from_rgb(193, 185, 173);
pub const SELECTED: Color32 = Color32::from_rgb(102, 18, 14);
pub const SELECTION: Color32 = Color32::from_rgb(210, 34, 24);
pub const CONTROL_BORDER: Color32 = Color32::from_rgb(112, 108, 101);
pub const WARN: Color32 = Color32::from_rgb(0xE6, 0x9F, 0x00);

const STROKE_WIDTH: f32 = 1.0;
pub const CORNER: u8 = 2;
const WINDOW_CORNER: u8 = 3;
const CARD_MARGIN: i8 = 16;
const CARD_CHROME: f32 = 2.0 * (CARD_MARGIN as f32 + STROKE_WIDTH);
const HANDLE_ASPECT: f32 = 0.38;
const ITEM_GAP: f32 = 10.0;
const BUTTON_PADDING: Vec2 = vec2(12.0, 8.0);
const INTERACT_SIZE: f32 = 36.0;
const SLIDER_WIDTH: f32 = 180.0;
const SLIDER_RAIL: f32 = 7.0;
const BOLD_FAMILY: &str = "bold";
const BOLD_FONT: &str = "Ubuntu-Medium";
const BOLD_FONT_BYTES: &[u8] = include_bytes!("../../fonts/Ubuntu-Medium.ttf");
const TEXT_SIZES: [(TextStyle, f32); 3] = [
    (TextStyle::Body, 15.0),
    (TextStyle::Button, 14.0),
    (TextStyle::Small, 12.0),
];
const HEADING_SIZE: f32 = 25.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    Title,
    Section,
    Caption,
    Display,
    Tag,
}

impl Text {
    const ALL: [Text; 5] = [
        Text::Title,
        Text::Section,
        Text::Caption,
        Text::Display,
        Text::Tag,
    ];

    fn name(self) -> &'static str {
        match self {
            Text::Title => "Title",
            Text::Section => "Section",
            Text::Caption => "Caption",
            Text::Display => "Display",
            Text::Tag => "Tag",
        }
    }

    fn font(self) -> FontId {
        match self {
            Text::Title => FontId::new(18.0, bold_family()),
            Text::Section => FontId::new(15.0, bold_family()),
            Text::Caption => FontId::new(14.0, bold_family()),
            Text::Display => FontId::monospace(34.0),
            Text::Tag => FontId::monospace(12.0),
        }
    }

    pub fn style(self) -> TextStyle {
        TextStyle::Name(self.name().into())
    }
}

fn bold_family() -> FontFamily {
    FontFamily::Name(BOLD_FAMILY.into())
}

pub fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(bold_family())
}

pub fn styled(text: impl Into<String>, style: Text) -> RichText {
    RichText::new(text).text_style(style.style())
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        BOLD_FONT.to_owned(),
        Arc::new(FontData::from_static(BOLD_FONT_BYTES)),
    );
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let family = std::iter::once(BOLD_FONT.to_owned())
        .chain(fallback)
        .collect();
    fonts.families.insert(bold_family(), family);
    fonts
}

pub fn install(ctx: &Context, zoom: f64) {
    ctx.set_fonts(fonts());
    apply(ctx, zoom);
}
const ANIMATION_S: f32 = 0.12;
const APP_THEME: Theme = Theme::Dark;
const ZOOM_STEP: f64 = 0.1;
const ZOOM_KEYS: [(KeyboardShortcut, ZoomKey); 4] = [
    (kb_shortcuts::ZOOM_RESET, ZoomKey::Reset),
    (kb_shortcuts::ZOOM_IN, ZoomKey::In),
    (kb_shortcuts::ZOOM_IN_SECONDARY, ZoomKey::In),
    (kb_shortcuts::ZOOM_OUT, ZoomKey::Out),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomKey {
    In,
    Out,
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub accent: Color32,
    pub throttle: Color32,
    pub brake: Color32,
    pub clutch: Color32,
    pub handbrake: Color32,
    pub ok: Color32,
    pub update: Color32,
}

impl Palette {
    pub fn new(colorblind: bool) -> Self {
        let (throttle, brake) = if colorblind {
            (
                Color32::from_rgb(0x56, 0xB4, 0xE9),
                Color32::from_rgb(0xD5, 0x5E, 0x00),
            )
        } else {
            (TEXT, WARN)
        };
        Self {
            accent: ACCENT,
            throttle,
            brake,
            clutch: Color32::from_rgb(0x00, 0x9E, 0x73),
            handbrake: Color32::from_rgb(0xE6, 0x9F, 0x00),
            ok: TEXT,
            update: PRIMARY,
        }
    }
}

pub fn status_color(status: AppStatus) -> Color32 {
    let [r, g, b] = status_rgb(status);
    Color32::from_rgb(r, g, b)
}

pub fn apply(ctx: &Context, zoom: f64) {
    ctx.options_mut(|o| {
        o.zoom_with_keyboard = false;
        o.quit_shortcuts = Vec::new();
        o.sync_window_theme = cfg!(target_os = "linux");
    });
    ctx.set_theme(APP_THEME);
    ctx.set_visuals_of(APP_THEME, visuals());
    ctx.all_styles_mut(spacing_and_text);
    ctx.set_zoom_factor(zoom as f32);
}

pub fn zoom_shortcut(ctx: &Context) -> Option<ZoomKey> {
    ctx.input_mut(|i| {
        ZOOM_KEYS
            .iter()
            .find(|(shortcut, _)| i.consume_shortcut(shortcut))
            .map(|(_, key)| *key)
    })
}

pub fn zoomed(current: f64, key: ZoomKey) -> f64 {
    let next = match key {
        ZoomKey::In => current + ZOOM_STEP,
        ZoomKey::Out => current - ZOOM_STEP,
        ZoomKey::Reset => Config::default().ui_zoom,
    };
    ((next * 100.0).round() / 100.0).clamp(*UI_ZOOM_RANGE.start(), *UI_ZOOM_RANGE.end())
}

fn visuals() -> Visuals {
    let line = |color: Color32| Stroke::new(STROKE_WIDTH, color);
    let mut v = Visuals::dark();
    v.panel_fill = BACKGROUND;
    v.window_fill = SURFACE;
    v.extreme_bg_color = BACKGROUND;
    v.faint_bg_color = ELEVATED;
    v.override_text_color = Some(TEXT);
    v.window_stroke = line(BORDER);
    v.window_corner_radius = CornerRadius::same(WINDOW_CORNER);
    v.menu_corner_radius = CornerRadius::same(CORNER);
    v.selection.bg_fill = SELECTION;
    v.selection.stroke.color = TEXT;
    v.slider_trailing_fill = true;
    v.handle_shape = HandleShape::Rect {
        aspect_ratio: HANDLE_ASPECT,
    };
    v.warn_fg_color = WARN;
    v.error_fg_color = ACCENT;
    let w = &mut v.widgets;
    for widget in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        widget.corner_radius = CornerRadius::same(CORNER);
    }
    w.noninteractive.bg_stroke = line(BORDER);
    w.noninteractive.fg_stroke = line(TEXT);
    w.inactive.bg_fill = ELEVATED;
    w.inactive.weak_bg_fill = ELEVATED;
    w.inactive.bg_stroke = line(CONTROL_BORDER);
    w.inactive.fg_stroke = line(TEXT);
    w.hovered.bg_fill = SELECTED;
    w.hovered.weak_bg_fill = SELECTED;
    w.hovered.bg_stroke = line(ACCENT);
    w.hovered.fg_stroke = line(TEXT);
    w.active.bg_fill = PRIMARY;
    w.active.weak_bg_fill = PRIMARY;
    w.active.bg_stroke = line(ACCENT);
    w.active.fg_stroke = line(TEXT);
    v
}

fn spacing_and_text(style: &mut Style) {
    style.spacing.item_spacing = vec2(ITEM_GAP, ITEM_GAP);
    style.spacing.button_padding = BUTTON_PADDING;
    style.spacing.interact_size = vec2(INTERACT_SIZE, INTERACT_SIZE);
    style.spacing.slider_width = SLIDER_WIDTH;
    style.spacing.slider_rail_height = SLIDER_RAIL;
    for (text_style, size) in TEXT_SIZES {
        style
            .text_styles
            .insert(text_style, FontId::proportional(size));
    }
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::new(HEADING_SIZE, bold_family()));
    for text in Text::ALL {
        style.text_styles.insert(text.style(), text.font());
    }
    style.animation_time = ANIMATION_S;
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let result = Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(STROKE_WIDTH, BORDER))
        .corner_radius(CORNER)
        .inner_margin(Margin::same(CARD_MARGIN))
        .show(ui, |ui| {
            ui.set_width((width - CARD_CHROME).max(0.0));
            add(ui)
        });
    let r = result.response.rect;
    ui.painter().line_segment(
        [
            pos2(r.left() + 1.0, r.top()),
            pos2(r.left() + 45.0, r.top()),
        ],
        Stroke::new(2.0_f32, ACCENT),
    );
    result.inner
}

pub fn nav_button(ui: &mut Ui, label: &str, selected: bool, width: f32) -> Response {
    let response = ui.add_sized([width, 40.0], Button::new(bold(label)).selected(selected));
    if selected {
        let r = response.rect;
        ui.painter().line_segment(
            [
                pos2(r.left() + 1.0, r.top() + 1.0),
                pos2(r.left() + 1.0, r.bottom() - 1.0),
            ],
            Stroke::new(3.0_f32, TEXT),
        );
    }
    response
}

pub fn primary_button(ui: &mut Ui, label: impl Into<String>) -> Response {
    ui.add(
        Button::new(bold(label).color(TEXT))
            .fill(PRIMARY)
            .stroke(Stroke::new(1.0_f32, ACCENT)),
    )
}

pub fn heading(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).heading().color(TEXT));
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(MUTED));
}

fn channel(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.039_28 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(c: Color32) -> f64 {
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

pub fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn text_on(bg: Color32) -> Color32 {
    if contrast(bg, BACKGROUND) >= contrast(bg, TEXT) {
        BACKGROUND
    } else {
        TEXT
    }
}
