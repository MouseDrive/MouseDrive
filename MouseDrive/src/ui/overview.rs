#![deny(unsafe_code)]

use eframe::egui::{
    Align2, FontId, RichText, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use super::widgets::{Cx, MouseButton, mouse_icon};
use super::{App, Tab, dashboard, theme};

impl App {
    pub(super) fn overview(&mut self, ui: &mut Ui, cx: &Cx) {
        if let Some(action) = dashboard::show(ui, cx, &self.snap, self.session.config()) {
            self.run_dashboard_action(action);
        }
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(cx.s.step_tune).size(17.).strong())
                .on_hover_text(cx.s.step_tune_desc);
            ui.with_layout(
                eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
                |ui| {
                    if ui.link(cx.s.getting_started).clicked() {
                        self.tab = Tab::Setup;
                    }
                },
            );
        });
        let t = &self.session.config().tuning;
        let items = [
            (
                Tab::Steering,
                cx.pal.steering,
                cx.s.mode_names
                    [mousedrive::logic::SteeringMode::from_i32(t.steering_mode).to_i32() as usize]
                    .to_owned(),
                cx.s.mode,
            ),
            (
                Tab::Throttle,
                cx.pal.throttle,
                format!("{} · {} ms", cx.s.quick_rise, t.throttle_ramp_ms),
                cx.s.tip_ramp,
            ),
            (
                Tab::Brake,
                cx.pal.brake,
                format!(
                    "{} · {}",
                    cx.s.quick_limit,
                    cx.lang.pct(t.brake_max_output, 0)
                ),
                cx.s.tip_brake_ceiling,
            ),
        ];
        let mut tile = |ui: &mut Ui, index: usize| {
            let (tab, color, metric, tip) = &items[index];
            let label = tab.label(cx);
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 76.), Sense::click());
            response.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, format!("{label} {metric}"))
            });
            let hovered = response.hovered() || response.has_focus();
            let p = ui.painter();
            p.rect_filled(
                rect,
                11.,
                if hovered {
                    theme::ELEVATED
                } else {
                    theme::SURFACE
                },
            );
            p.rect_stroke(
                rect,
                11.,
                Stroke::new(1., if hovered { *color } else { theme::BORDER }),
                StrokeKind::Inside,
            );
            let center = pos2(rect.left() + 28., rect.center().y);
            p.rect_filled(
                eframe::egui::Rect::from_center_size(center, vec2(36., 36.)),
                10.,
                color.gamma_multiply(0.10),
            );
            tab.icon(p, center, Stroke::new(1.7, *color));
            let start = rect.left() + 56.;
            p.text(
                pos2(start, rect.top() + 26.),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(16.),
                theme::TEXT,
            );
            p.text(
                pos2(start, rect.bottom() - 25.),
                Align2::LEFT_CENTER,
                metric,
                FontId::proportional(13.),
                theme::MUTED,
            );
            let arrow = pos2(rect.right() - 16., center.y);
            p.add(eframe::egui::Shape::line(
                vec![arrow - vec2(4., 4.), arrow, arrow + vec2(-4., 4.)],
                Stroke::new(1.6, if hovered { *color } else { theme::MUTED }),
            ));
            if response
                .on_hover_cursor(eframe::egui::CursorIcon::PointingHand)
                .on_hover_text(*tip)
                .clicked()
            {
                self.tab = *tab;
            }
        };
        if ui.available_width() >= 628. {
            ui.columns(3, |cols| {
                for (i, col) in cols.iter_mut().enumerate() {
                    tile(col, i);
                }
            });
        } else {
            for i in 0..3 {
                tile(ui, i);
            }
        }
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            mouse_icon(ui, MouseButton::Middle, theme::MUTED);
            theme::hint(ui, cx.s.live_shortcuts);
        });
    }
}
