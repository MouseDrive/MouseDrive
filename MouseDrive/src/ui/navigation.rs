#![deny(unsafe_code)]

use eframe::egui::{
    Align2, ComboBox, FontId, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use std::f32::consts::TAU;

use super::{App, Tab, logo, theme, widgets::Cx};

impl Tab {
    pub(super) fn label(self, cx: &Cx) -> &'static str {
        let s = cx.s;
        match self {
            Self::Overview => s.nav_home,
            Self::Steering => s.tab_steering,
            Self::Throttle => s.tab_throttle,
            Self::Brake => s.tab_brake,
            Self::Monitor => s.nav_monitor,
            Self::General => s.nav_settings,
            Self::Setup => s.setup_title,
        }
    }

    pub(super) fn tuning(self) -> bool {
        matches!(self, Self::Steering | Self::Throttle | Self::Brake)
    }

    // Icons use the same 20-point grid at all application scales.
    pub(super) fn icon(
        self,
        p: &eframe::egui::Painter,
        center: eframe::egui::Pos2,
        stroke: Stroke,
    ) {
        let at = |x, y| center + vec2(x, y);
        let line = |a, b| {
            p.line_segment([a, b], stroke);
        };
        let circle = |r| {
            p.circle_stroke(center, r, stroke);
        };
        match self {
            Self::Overview => {
                for x in [-8., 1.5] {
                    for y in [-8., 1.5] {
                        p.rect_stroke(
                            eframe::egui::Rect::from_min_size(at(x, y), vec2(6.5, 6.5)),
                            1.5,
                            stroke,
                            StrokeKind::Middle,
                        );
                    }
                }
            }
            Self::Steering => {
                circle(8.2);
                circle(2.6);
                for i in [0., 0.5, 1.] {
                    let v = eframe::egui::Vec2::angled(i * TAU / 2.);
                    line(center + v * 2.6, center + v * 8.);
                }
            }
            Self::Throttle => {
                p.add(Shape::line(
                    vec![
                        at(-7., 5.),
                        at(-3., -7.),
                        at(3., -7.),
                        at(7., 5.),
                        at(5., 8.),
                        at(-5., 8.),
                        at(-7., 5.),
                    ],
                    stroke,
                ));
                for y in [-3., 0., 3.] {
                    line(at(-2., y), at(2., y));
                }
            }
            Self::Brake => {
                circle(6.);
                line(at(0., -3.), at(0., 0.));
                p.circle_filled(at(0., 2.8), 1., stroke.color);
                for sign in [-1., 1.] {
                    p.add(Shape::line(
                        (0..=10)
                            .map(|i| {
                                let a = (i as f32 - 5.) * 0.133;
                                at(sign * 9.5 * a.cos(), 9.5 * a.sin())
                            })
                            .collect(),
                        stroke,
                    ));
                }
            }
            Self::Monitor => {
                p.add(Shape::line(
                    vec![
                        at(-9., 1.),
                        at(-5., 1.),
                        at(-2., -7.),
                        at(2., 7.),
                        at(5., -2.),
                        at(7., 1.),
                        at(9., 1.),
                    ],
                    stroke,
                ));
            }
            Self::General => {
                for (x, y) in [(-3., -5.), (4., 0.), (-1., 5.)] {
                    line(at(-8., y), at(x - 2., y));
                    line(at(x + 2., y), at(8., y));
                    p.circle_stroke(at(x, y), 1.8, stroke);
                }
            }
            Self::Setup => {
                circle(8.);
                p.add(Shape::line(
                    vec![at(-4., 0.), at(-1., 3.), at(4., -3.)],
                    stroke,
                ));
            }
        }
    }
}

const TABS: [Tab; 7] = [
    Tab::Overview,
    Tab::Steering,
    Tab::Throttle,
    Tab::Brake,
    Tab::Monitor,
    Tab::Setup,
    Tab::General,
];

impl App {
    pub(super) fn navigation(&mut self, ui: &mut Ui, cx: &Cx, compact: bool) {
        if compact {
            ui.horizontal_wrapped(|ui| {
                if ui.available_width() > 470. {
                    logo::lockup(ui, theme::BACKGROUND);
                }
                ComboBox::from_id_salt("page_picker")
                    .width(165.)
                    .selected_text(self.tab.label(cx))
                    .show_ui(ui, |ui| {
                        for t in TABS {
                            ui.selectable_value(&mut self.tab, t, t.label(cx));
                        }
                    });
            });
            return;
        }
        ui.add_space(1.);
        logo::lockup(ui, theme::RAIL);
        ui.add_space(30.);
        for tab in TABS {
            if tab == Tab::Setup {
                // Keep setup and settings together at the bottom when there is room.
                ui.add_space((ui.available_height() - 138.).max(0.));
            }
            if matches!(tab, Tab::Steering | Tab::Setup) {
                ui.add_space(10.);
                ui.separator();
                ui.add_space(10.);
            }
            if tab == Tab::Steering {
                ui.label(
                    eframe::egui::RichText::new(cx.s.nav_hint)
                        .small()
                        .color(theme::MUTED),
                );
            }
            let active = self.tab == tab;
            let label = tab.label(cx);
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));
            let p = ui.painter();
            if active || response.hovered() || response.has_focus() {
                p.rect_filled(
                    rect,
                    8.,
                    if active {
                        theme::SELECTED
                    } else {
                        theme::ELEVATED
                    },
                );
            }
            if active {
                p.rect_filled(
                    eframe::egui::Rect::from_center_size(
                        pos2(rect.left() + 1.5, rect.center().y),
                        vec2(3., 21.),
                    ),
                    1.5,
                    theme::ACCENT,
                );
            }
            if response.has_focus() {
                p.rect_stroke(
                    rect,
                    8.,
                    Stroke::new(1.5, theme::ACCENT),
                    StrokeKind::Inside,
                );
            }
            let color = if active {
                theme::ACCENT
            } else if response.hovered() {
                theme::TEXT
            } else {
                theme::MUTED
            };
            tab.icon(
                p,
                pos2(rect.left() + 21., rect.center().y),
                Stroke::new(1.65, color),
            );
            p.text(
                pos2(rect.left() + 43., rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(15.),
                color,
            );
            if response
                .on_hover_cursor(eframe::egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.tab = tab;
            }
        }
    }
}
