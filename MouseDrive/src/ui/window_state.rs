#![deny(unsafe_code)]

use eframe::egui::{Context, Vec2, ViewportBuilder};
use mousedrive::config::UiState;
use mousedrive::platform;

use super::{App, Tab};

const TABS: [(Tab, &str); 6] = [
    (Tab::Overview, "overview"),
    (Tab::Steering, "steering"),
    (Tab::Throttle, "throttle"),
    (Tab::Brake, "brake"),
    (Tab::General, "general"),
    (Tab::Monitor, "monitor"),
];

pub(super) fn tab_from_name(name: &str) -> Tab {
    TABS.iter()
        .find(|(_, known)| *known == name)
        .map_or(Tab::Overview, |(tab, _)| *tab)
}

fn tab_name(tab: Tab) -> &'static str {
    TABS.iter()
        .find(|(known, _)| *known == tab)
        .map_or("", |(_, name)| name)
}

pub fn restore(viewport: ViewportBuilder, state: &UiState, min_size: [f32; 2]) -> ViewportBuilder {
    let Some(size) = state.size() else {
        return viewport;
    };
    let size = [size[0].max(min_size[0]), size[1].max(min_size[1])];
    let viewport = viewport.with_inner_size(size);
    match state.pos() {
        Some(pos) if platform::window_on_screen(pos, size) => viewport.with_position(pos),
        _ => viewport,
    }
}

fn floating(ctx: &Context) -> bool {
    ctx.input(|i| {
        let viewport = i.viewport();
        let any = |flag: Option<bool>| flag.unwrap_or(false);
        !any(viewport.minimized) && !any(viewport.maximized) && !any(viewport.fullscreen)
    })
}

fn usable(size: &Vec2) -> bool {
    size.x >= 1.0 && size.y >= 1.0
}

impl App {
    pub(super) fn track_window(&mut self, ctx: &Context) {
        self.ui_state.last_tab = tab_name(self.tab).to_owned();
        if !floating(ctx) {
            return;
        }
        let zoom = ctx.zoom_factor();
        let (inner, outer) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect));
        if let Some(size) = inner.map(|rect| rect.size() * zoom).filter(usable) {
            self.ui_state.window_size = vec![size.x.round(), size.y.round()];
        }
        if let Some(at) = outer.map(|rect| rect.min.to_vec2() * zoom) {
            self.ui_state.window_pos = vec![at.x.round(), at.y.round()];
        }
    }

    pub(super) fn keep_window_state(&mut self) {
        if self.session.config().ui != self.ui_state {
            self.session.config_mut().ui = self.ui_state.clone();
        }
    }
}
