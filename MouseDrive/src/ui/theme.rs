#![deny(unsafe_code)]

use eframe::egui::gui_zoom::kb_shortcuts;
use eframe::egui::style::HandleShape;
use eframe::egui::{
    Button, Color32, Context, CornerRadius, FontId, Frame, KeyboardShortcut, Margin, Response,
    RichText, Stroke, Style, TextStyle, Theme, Ui, Vec2, Visuals, vec2,
};
use mousedrive::config::{Config, UI_ZOOM_RANGE};
use mousedrive::status::AppStatus;

pub const BACKGROUND: Color32 = Color32::from_rgb(0x0F, 0x11, 0x13);
pub const RAIL: Color32 = Color32::from_rgb(0x15, 0x18, 0x1B);
pub const SURFACE: Color32 = Color32::from_rgb(0x1C, 0x20, 0x24);
pub const ELEVATED: Color32 = Color32::from_rgb(0x2B, 0x31, 0x37);
const HOVER: Color32 = Color32::from_rgb(0x3A, 0x42, 0x4B);
/// Decorative lines only; use [`OUTLINE`] where the edge itself has to be seen.
pub const BORDER: Color32 = Color32::from_rgb(0x39, 0x41, 0x4A);
pub const OUTLINE: Color32 = Color32::from_rgb(0x6F, 0x7A, 0x87);
pub const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF5, 0xF7);
pub const MUTED: Color32 = Color32::from_rgb(0xB2, 0xBA, 0xC3);

/// Logo inks, the same as in the files in `image/`.
pub const LOGO_RED: Color32 = Color32::from_rgb(0xFF, 0x28, 0x00);
pub const LOGO_CREAM: Color32 = Color32::from_rgb(0xF4, 0xED, 0xE1);

pub const ACCENT: Color32 = Color32::from_rgb(0x46, 0xE5, 0xF8);
pub const PRIMARY: Color32 = ACCENT;
pub const SELECTED: Color32 = Color32::from_rgb(0x12, 0x32, 0x3A);
const SELECTION: Color32 = Color32::from_rgb(0x0E, 0x56, 0x62);

pub const OK: Color32 = Color32::from_rgb(0x52, 0xD9, 0x82);
pub const ERROR: Color32 = Color32::from_rgb(0xFF, 0x64, 0x59);
pub const WARN: Color32 = Color32::from_rgb(0xFB, 0xB0, 0x34);
pub const INFO: Color32 = Color32::from_rgb(0x4D, 0x9D, 0xFF);
const ORANGE: Color32 = Color32::from_rgb(0xFA, 0x7B, 0x26);
const YELLOW: Color32 = Color32::from_rgb(0xEB, 0xD9, 0x2B);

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
        let (throttle, brake, clutch) = if colorblind {
            (INFO, ORANGE, YELLOW)
        } else {
            (OK, ERROR, INFO)
        };
        Self {
            accent: ACCENT,
            throttle,
            brake,
            clutch,
            handbrake: TEXT,
            ok: OK,
            update: INFO,
        }
    }
}

pub fn status_color(status: AppStatus) -> Color32 {
    match status {
        AppStatus::Active => OK,
        AppStatus::Lost => ERROR,
        AppStatus::Binding => INFO,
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
    v.selection.bg_fill = SELECTION;
    v.hyperlink_color = ACCENT;
    v.selection.stroke.color = TEXT;
    v.text_cursor.stroke.color = ACCENT;
    v.slider_trailing_fill = true;
    v.interact_cursor = Some(eframe::egui::CursorIcon::PointingHand);
    v.handle_shape = HandleShape::Circle;
    v.warn_fg_color = WARN;
    v.error_fg_color = ERROR;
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
    w.inactive.bg_stroke = line(OUTLINE);
    w.inactive.fg_stroke = line(TEXT);
    w.hovered.bg_fill = HOVER;
    w.hovered.weak_bg_fill = HOVER;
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

#[cfg(test)]
mod tests {
    use super::*;

    type Matrix = [[f64; 3]; 3];

    const SURFACES: [Color32; 4] = [BACKGROUND, RAIL, SURFACE, ELEVATED];
    const TEXT_CONTRAST: f64 = 4.5;
    const GRAPHIC_CONTRAST: f64 = 3.0;

    const NORMAL_VISION: Matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    // Machado, Oliveira and Fernandes (2009), severity 1.0, linear RGB.
    const PROTANOPIA: Matrix = [
        [0.152286, 1.052583, -0.204868],
        [0.114503, 0.786281, 0.099216],
        [-0.003882, -0.048116, 1.051998],
    ];
    const DEUTERANOPIA: Matrix = [
        [0.367322, 0.860646, -0.227968],
        [0.280085, 0.672501, 0.047413],
        [-0.011820, 0.042940, 0.968881],
    ];

    fn apply_matrix(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
        m.map(|row| row.iter().zip(v).map(|(k, x)| k * x).sum())
    }

    fn oklab(color: Color32, vision: &Matrix) -> [f64; 3] {
        let linear = [color.r(), color.g(), color.b()].map(channel);
        let seen = apply_matrix(vision, linear).map(|c| c.clamp(0.0, 1.0));
        let cones = apply_matrix(
            &[
                [0.412_221, 0.536_333, 0.051_446],
                [0.211_903, 0.680_700, 0.107_397],
                [0.088_302, 0.281_719, 0.629_979],
            ],
            seen,
        );
        apply_matrix(
            &[
                [0.210_454, 0.793_618, -0.004_072],
                [1.977_998, -2.428_592, 0.450_594],
                [0.025_904, 0.782_772, -0.808_676],
            ],
            cones.map(f64::cbrt),
        )
    }

    fn difference(a: Color32, b: Color32, vision: &Matrix) -> f64 {
        let (a, b) = (oklab(a, vision), oklab(b, vision));
        let sum: f64 = a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum();
        100.0 * sum.sqrt()
    }

    fn signals(p: &Palette) -> [Color32; 5] {
        [p.accent, p.throttle, p.brake, p.clutch, p.handbrake]
    }

    #[test]
    fn text_and_signal_colors_are_readable_on_every_surface() {
        let palettes = [Palette::new(false), Palette::new(true)];
        let colors = palettes
            .iter()
            .flat_map(signals)
            .chain([TEXT, MUTED, OK, ERROR, WARN, INFO]);
        for color in colors {
            for surface in SURFACES {
                let ratio = contrast(color, surface);
                assert!(ratio >= TEXT_CONTRAST, "{color:?} {surface:?} {ratio:.2}");
            }
            assert!(contrast(color, text_on(color)) >= TEXT_CONTRAST);
        }
        assert!(contrast(TEXT, SELECTION) >= TEXT_CONTRAST);
        assert!(contrast(TEXT, HOVER) >= TEXT_CONTRAST);
        assert!(contrast(ACCENT, SELECTED) >= TEXT_CONTRAST);
    }

    #[test]
    fn outlines_and_gauge_fills_stand_out() {
        for surface in SURFACES {
            assert!(contrast(OUTLINE, surface) >= GRAPHIC_CONTRAST);
        }
        for color in [false, true]
            .iter()
            .flat_map(|&cvd| signals(&Palette::new(cvd)))
        {
            assert!(contrast(color, BORDER) >= GRAPHIC_CONTRAST);
        }
    }

    #[test]
    fn axis_colors_stay_distinct_with_color_blindness() {
        for colorblind in [false, true] {
            let colors = signals(&Palette::new(colorblind));
            for (i, &a) in colors.iter().enumerate() {
                for &b in &colors[i + 1..] {
                    assert!(difference(a, b, &NORMAL_VISION) >= 15.0, "{a:?} {b:?}");
                    for vision in [PROTANOPIA, DEUTERANOPIA] {
                        assert!(difference(a, b, &vision) >= 8.0, "{a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn colorblind_palette_separates_throttle_from_brake_further() {
        let gap = |colorblind| {
            let p = Palette::new(colorblind);
            [PROTANOPIA, DEUTERANOPIA]
                .iter()
                .map(|vision| difference(p.throttle, p.brake, vision))
                .fold(f64::INFINITY, f64::min)
        };
        assert!(gap(true) >= 25.0);
        assert!(gap(true) > gap(false));
    }
}
