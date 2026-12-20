#![deny(unsafe_code)]

//! A small fixed graph from 0 to 100 % that shows what the settings of a page do.

use std::ops::RangeInclusive;

use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui,
    WidgetInfo, pos2, vec2,
};

use super::theme;

pub const HEIGHT: f32 = 158.0;
const LEFT: f32 = 44.0;
const RIGHT: f32 = 8.0;
const TOP: f32 = 10.0;
const BOTTOM: f32 = 26.0;
const TEXT_SIZE: f32 = 12.0;
const TICKS: f64 = 6.0;

pub struct Graph {
    painter: Painter,
    plot: Rect,
    x: RangeInclusive<f64>,
    pub response: Response,
}

impl Graph {
    /// `levels` are the texts for 0 and 100 %.
    pub fn new(ui: &mut Ui, name: &str, x: RangeInclusive<f64>, levels: [String; 2]) -> Self {
        let size = vec2(ui.available_width(), HEIGHT);
        let (response, painter) = ui.allocate_painter(size, Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, name));
        let r = response.rect;
        let plot = Rect::from_min_max(
            pos2(r.left() + LEFT, r.top() + TOP),
            pos2(r.right() - RIGHT, r.bottom() - BOTTOM),
        );
        let graph = Self {
            painter,
            plot,
            x,
            response,
        };
        for (level, text) in [0.0, 1.0].into_iter().zip(&levels) {
            let pos = pos2(plot.left() - 10.0, graph.y(level));
            graph.text(pos, Align2::RIGHT_CENTER, text);
        }
        graph
    }

    fn x(&self, v: f64) -> f32 {
        let (from, to) = (*self.x.start(), *self.x.end());
        self.plot.left() + self.plot.width() * ((v - from) / (to - from)) as f32
    }

    fn y(&self, v: f64) -> f32 {
        self.plot.bottom() - self.plot.height() * v.clamp(0.0, 1.0) as f32
    }

    fn at(&self, [x, y]: [f64; 2]) -> Pos2 {
        pos2(self.x(x), self.y(y))
    }

    fn text(&self, pos: Pos2, align: Align2, text: &str) {
        let font = FontId::proportional(TEXT_SIZE);
        self.painter.text(pos, align, text, font, theme::MUTED);
    }

    /// Fills a stretch when it is the selected one and names it when the name fits.
    pub fn stretch(&self, from: f64, to: f64, name: &str, selected: bool) {
        let left = self.x(from).max(self.plot.left());
        let right = self.x(to).min(self.plot.right());
        if right <= left {
            return;
        }
        let area = Rect::from_x_y_ranges(left..=right, self.plot.y_range());
        if selected {
            self.painter.rect_filled(area, 0.0, theme::ELEVATED);
        }
        let ink = if selected { theme::TEXT } else { theme::MUTED };
        let font = FontId::proportional(TEXT_SIZE);
        let text = self.painter.layout_no_wrap(name.to_owned(), font, ink);
        let size = text.size();
        if size.x + 12.0 <= area.width() {
            let x = area.center().x - size.x * 0.5;
            let y = area.bottom() - size.y - 5.0;
            self.painter.galley(pos2(x, y), text, ink);
        }
    }

    /// The 0 % and 100 % lines, and round values along the bottom.
    pub fn scale(&self, label: impl Fn(f64) -> String) {
        let line = Stroke::new(1.0, theme::BORDER);
        for level in [0.0, 1.0] {
            self.painter.hline(self.plot.x_range(), self.y(level), line);
        }
        let bottom = self.plot.bottom();
        for v in ticks(&self.x) {
            let x = self.x(v);
            self.painter.vline(x, bottom..=bottom + 4.0, line);
            let font = FontId::proportional(TEXT_SIZE);
            let text = self.painter.layout_no_wrap(label(v), font, theme::MUTED);
            // The last value may stand right at the edge.
            let left = (x - text.size().x * 0.5).min(self.response.rect.right() - text.size().x);
            let pos = pos2(left, bottom + 7.0);
            self.painter.galley(pos, text, theme::MUTED);
        }
    }

    /// Says what an axis stands for, inside the plot.
    pub fn axis_name(&self, align: Align2, text: &str) {
        let pos = align.pos_in_rect(&self.plot.shrink2(vec2(8.0, 5.0)));
        self.text(pos, align, text);
    }

    pub fn line(&self, points: &[[f64; 2]], color: Color32) {
        let points = points.iter().map(|&p| self.at(p)).collect();
        let inside = self.plot.expand(2.0).intersect(self.painter.clip_rect());
        self.painter
            .with_clip_rect(inside)
            .add(Shape::line(points, Stroke::new(2.0, color)));
    }

    /// Where the output is right now.
    pub fn marker(&self, point: [f64; 2]) {
        if self.x.contains(&point[0]) {
            let ring = Stroke::new(2.0, theme::BACKGROUND);
            self.painter.circle(self.at(point), 5.0, theme::TEXT, ring);
        }
    }
}

/// Round values inside the range, at most one more than `TICKS`.
fn ticks(range: &RangeInclusive<f64>) -> Vec<f64> {
    let span = range.end() - range.start();
    if !span.is_finite() || span <= 0.0 {
        return Vec::new();
    }
    let rough = span / TICKS;
    let decade = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * decade)
        .find(|step| *step >= rough * 0.999)
        .unwrap_or(10.0 * decade);
    let first = (range.start() / step - 1e-9).ceil() as i64;
    let last = (range.end() / step + 1e-9).floor() as i64;
    (first..=last).map(|i| i as f64 * step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_are_round_and_stay_inside_the_range() {
        assert_eq!(
            ticks(&(0.0..=4600.0)),
            [0.0, 1000.0, 2000.0, 3000.0, 4000.0]
        );
        assert_eq!(ticks(&(-20.0..=150.0)), [0.0, 50.0, 100.0, 150.0]);
        assert!(ticks(&(5.0..=5.0)).is_empty());
        for end in [0.1, 0.35, 7.0, 90.0, 8300.0] {
            let n = ticks(&(0.0..=end)).len();
            assert!((3..=7).contains(&n), "{end}: {n}");
        }
    }
}
