#![deny(unsafe_code)]

use eframe::egui::{
    Atom, Button, Color32, IdSalt, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke,
    TextStyle, Ui, Vec2, WidgetAtomResponse, WidgetInfo, vec2,
};

const STROKE_RATIO: f32 = 0.13;
const MIN_STROKE: f32 = 1.2;
const INSET_RATIO: f32 = 0.1;
const RING_RADIUS: f32 = 0.4;
const TURN_CENTER: (f32, f32) = (0.5, 0.52);
const TURN_RADIUS: f32 = 0.32;
const TURN_START_DEG: f32 = 200.0;
const TURN_SWEEP_DEG: f32 = 270.0;
const TURN_STEPS: usize = 16;
const HEAD_LENGTH: f32 = 0.26;
const HEAD_SPREAD_DEG: f32 = 38.0;
const SLOT: &str = "icon_slot";
const ICON_BUTTON_SCALE: f32 = 1.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Check,
    Cross,
    Warning,
    Info,
    Blocked,
    Pending,
    Undo,
    Redo,
    Reset,
    #[cfg_attr(not(feature = "updater"), allow(dead_code))]
    Up,
}

struct Pen<'a> {
    painter: &'a Painter,
    rect: Rect,
    stroke: Stroke,
}

impl Pen<'_> {
    fn at(&self, (x, y): (f32, f32)) -> Pos2 {
        self.rect.lerp_inside(vec2(x, y))
    }

    fn line(&self, points: &[(f32, f32)]) {
        let points = points.iter().map(|&p| self.at(p)).collect();
        self.painter.line(points, self.stroke);
    }

    fn closed(&self, points: &[(f32, f32)]) {
        let points = points.iter().map(|&p| self.at(p)).collect();
        self.painter.add(Shape::closed_line(points, self.stroke));
    }

    fn dot(&self, point: (f32, f32)) {
        self.painter
            .circle_filled(self.at(point), self.stroke.width * 0.8, self.stroke.color);
    }

    fn ring(&self) {
        self.painter.circle_stroke(
            self.rect.center(),
            self.rect.width() * RING_RADIUS,
            self.stroke,
        );
    }

    fn turn(&self, mirrored: bool) {
        let flip = |(x, y): (f32, f32)| if mirrored { (1.0 - x, y) } else { (x, y) };
        let on_arc = |deg: f32| {
            let (sin, cos) = deg.to_radians().sin_cos();
            (
                TURN_CENTER.0 + TURN_RADIUS * cos,
                TURN_CENTER.1 + TURN_RADIUS * sin,
            )
        };
        let arc: Vec<(f32, f32)> = (0..=TURN_STEPS)
            .map(|i| {
                let t = i as f32 / TURN_STEPS as f32;
                flip(on_arc(TURN_START_DEG + TURN_SWEEP_DEG * t))
            })
            .collect();
        self.line(&arc);
        let tip = on_arc(TURN_START_DEG);
        let back = TURN_START_DEG + 90.0;
        let barb = |spread: f32| {
            let (sin, cos) = (back + spread).to_radians().sin_cos();
            flip((tip.0 + HEAD_LENGTH * cos, tip.1 + HEAD_LENGTH * sin))
        };
        self.line(&[barb(-HEAD_SPREAD_DEG), flip(tip), barb(HEAD_SPREAD_DEG)]);
    }
}

pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let pen = Pen {
        painter,
        rect: Rect::from_center_size(rect.center(), Vec2::splat(side)),
        stroke: Stroke::new((side * STROKE_RATIO).max(MIN_STROKE), color),
    };
    match icon {
        Icon::Check => pen.line(&[(0.14, 0.54), (0.4, 0.8), (0.86, 0.22)]),
        Icon::Cross => {
            pen.line(&[(0.2, 0.2), (0.8, 0.8)]);
            pen.line(&[(0.8, 0.2), (0.2, 0.8)]);
        }
        Icon::Warning => {
            pen.closed(&[(0.5, 0.1), (0.95, 0.88), (0.05, 0.88)]);
            pen.line(&[(0.5, 0.38), (0.5, 0.6)]);
            pen.dot((0.5, 0.74));
        }
        Icon::Info => {
            pen.ring();
            pen.dot((0.5, 0.3));
            pen.line(&[(0.5, 0.46), (0.5, 0.72)]);
        }
        Icon::Blocked => {
            pen.ring();
            pen.line(&[(0.3, 0.5), (0.7, 0.5)]);
        }
        Icon::Pending => pen.ring(),
        Icon::Undo => pen.turn(false),
        Icon::Redo => pen.turn(true),
        Icon::Reset => {
            pen.turn(false);
            pen.dot(TURN_CENTER);
        }
        Icon::Up => {
            pen.line(&[(0.5, 0.86), (0.5, 0.16)]);
            pen.line(&[(0.2, 0.46), (0.5, 0.16), (0.8, 0.46)]);
        }
    }
}

fn side(ui: &Ui, style: &TextStyle) -> f32 {
    ui.text_style_height(style)
}

pub fn show(ui: &mut Ui, icon: Icon, color: Color32, label: &str) -> Response {
    let side = side(ui, &TextStyle::Body);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect.shrink(side * INSET_RATIO), icon, color);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, label));
    response
}

fn sized_slot(side: f32) -> Atom<'static> {
    Atom::custom(IdSalt::new(SLOT), Vec2::splat(side))
}

#[cfg_attr(not(feature = "updater"), allow(dead_code))]
pub fn slot(ui: &Ui) -> Atom<'static> {
    sized_slot(side(ui, &TextStyle::Button))
}

pub fn fill_slot(ui: &Ui, shown: &WidgetAtomResponse, icon: Icon, color: Color32) {
    if let Some(rect) = shown.rect(IdSalt::new(SLOT)) {
        let inset = rect.width() * INSET_RATIO;
        paint(ui.painter(), rect.shrink(inset), icon, color);
    }
}

pub fn button(ui: &mut Ui, icon: Icon, label: &str, enabled: bool, small: bool) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let side = side(ui, &TextStyle::Button);
        let shown = if small {
            Button::new(sized_slot(side)).small()
        } else {
            Button::new(sized_slot(side * ICON_BUTTON_SCALE))
        }
        .atom_ui(ui);
        let color = ui.style().interact(&shown.response).text_color();
        fill_slot(ui, &shown, icon, color);
        shown
            .response
            .widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
        shown.response
    })
    .inner
    .on_hover_text(label)
}
