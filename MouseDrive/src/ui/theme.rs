#![deny(unsafe_code)]

use eframe::egui::gui_zoom::kb_shortcuts;
use eframe::egui::style::HandleShape;
use eframe::egui::{
    Button, Color32, Context, CornerRadius, FontId, Frame, KeyboardShortcut, Margin, Response,
    RichText, Stroke, Style, TextStyle, Theme, Ui, Vec2, Visuals, vec2,
};
use mousedrive::config::{Config, UI_ZOOM_RANGE};
use mousedrive::status::AppStatus;

pub const ACCENT: Color32 = Color32::from_rgb(255, 143, 81);
pub const PRIMARY: Color32 = ACCENT;
pub const BACKGROUND: Color32 = Color32::from_rgb(13, 16, 21);
pub const RAIL: Color32 = Color32::from_rgb(18, 22, 29);
pub const SURFACE: Color32 = Color32::from_rgb(24, 29, 38);
pub const ELEVATED: Color32 = Color32::from_rgb(38, 46, 59);
pub const BORDER: Color32 = Color32::from_rgb(47, 56, 70);
pub const TEXT: Color32 = Color32::from_rgb(241, 245, 250);
pub const MUTED: Color32 = Color32::from_rgb(169, 182, 201);
pub const SELECTED: Color32 = Color32::from_rgb(57, 39, 32);
pub const WARN: Color32 = Color32::from_rgb(255, 196, 106);
pub const MINT: Color32 = Color32::from_rgb(80, 220, 174);
pub const CORAL: Color32 = Color32::from_rgb(255, 114, 130);
pub const SKY: Color32 = Color32::from_rgb(122, 191, 255);

const STROKE_WIDTH: f32 = 1.0;
const CORNER: u8 = 8;
const WINDOW_CORNER: u8 = 12;
const ITEM_GAP: f32 = 8.0;
const BUTTON_PADDING: Vec2 = vec2(13.0, 7.0);
const INTERACT_SIZE: f32 = 34.0;
const SLIDER_WIDTH: f32 = 180.0;
const SLIDER_RAIL: f32 = 5.0;
const TEXT_SIZES: [(TextStyle, f32); 4] = [
    (TextStyle::Body, 15.0),
    (TextStyle::Button, 14.0),
    (TextStyle::Small, 12.0),
    (TextStyle::Heading, 25.0),
];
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
            (MINT, CORAL)
        };
        Self {
            accent: ACCENT,
            throttle,
            brake,
            clutch: Color32::from_rgb(0x00, 0x9E, 0x73),
            handbrake: Color32::from_rgb(0xE6, 0x9F, 0x00),
            ok: MINT,
            update: SKY,
        }
    }
}

pub fn status_color(status: AppStatus) -> Color32 {
    match status {
        AppStatus::Active => MINT,
        AppStatus::Lost => CORAL,
        AppStatus::Binding => SKY,
        AppStatus::Paused => MUTED,
        _ => WARN,
    }
}

pub fn apply(ctx: &Context, zoom: f64) {
    ctx.options_mut(|o| {
        o.zoom_with_keyboard = false;
        o.quit_shortcuts = Vec::new();
        o.sync_window_theme = cfg!(target_os = "linux");
    });
    ctx.set_theme(APP_THEME);
    ctx.set_visuals(visuals());
    ctx.global_style_mut(spacing_and_text);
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
    v.selection.bg_fill = Color32::from_rgb(130, 61, 31);
    v.hyperlink_color = ACCENT;
    v.selection.stroke.color = TEXT;
    v.slider_trailing_fill = true;
    v.interact_cursor = Some(eframe::egui::CursorIcon::PointingHand);
    v.handle_shape = HandleShape::Circle;
    v.warn_fg_color = WARN;
    v.error_fg_color = CORAL;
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
    w.inactive.bg_stroke = line(Color32::from_rgb(57, 69, 86));
    w.inactive.fg_stroke = line(TEXT);
    w.hovered.bg_fill = Color32::from_rgb(55, 65, 81);
    w.hovered.weak_bg_fill = Color32::from_rgb(55, 65, 81);
    w.hovered.bg_stroke = line(ACCENT);
    w.hovered.fg_stroke = line(TEXT);
    w.active.bg_fill = SELECTED;
    w.active.weak_bg_fill = SELECTED;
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
    style.animation_time = ANIMATION_S;
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let result = Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(12.0)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width((width - 34.0).max(0.0));
            add(ui)
        });
    result.inner
}

pub fn primary_button(ui: &mut Ui, label: impl Into<String>) -> Response {
    ui.add(
        Button::new(RichText::new(label.into()).strong().color(BACKGROUND))
            .fill(if ui.is_enabled() { PRIMARY } else { MUTED })
            .stroke(Stroke::new(1.0_f32, ACCENT)),
    )
}

pub fn heading(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(28.0).strong().color(TEXT));
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(14.).color(MUTED));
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
