#![deny(unsafe_code)]

use serde::{Deserialize, Serialize};

const MAX_WINDOW_SIDE: f32 = 16384.0;
const MAX_WINDOW_OFFSET: f32 = 65536.0;
const MAX_TAB_NAME: usize = 16;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    pub window_size: Vec<f32>,
    pub window_pos: Vec<f32>,
    pub last_tab: String,
    pub show_help: bool,
}

fn pair(values: &[f32]) -> Option<[f32; 2]> {
    match values {
        [x, y] if x.is_finite() && y.is_finite() => Some([*x, *y]),
        _ => None,
    }
}

impl UiState {
    pub fn size(&self) -> Option<[f32; 2]> {
        pair(&self.window_size).filter(|size| {
            size.iter()
                .all(|side| (1.0..=MAX_WINDOW_SIDE).contains(side))
        })
    }

    pub fn pos(&self) -> Option<[f32; 2]> {
        pair(&self.window_pos).filter(|pos| pos.iter().all(|at| at.abs() <= MAX_WINDOW_OFFSET))
    }

    pub(super) fn sanitize(&mut self) -> bool {
        let mut changed = false;
        if !self.window_size.is_empty() && self.size().is_none() {
            self.window_size.clear();
            changed = true;
        }
        if !self.window_pos.is_empty() && self.pos().is_none() {
            self.window_pos.clear();
            changed = true;
        }
        if self.last_tab.len() > MAX_TAB_NAME {
            self.last_tab.clear();
            changed = true;
        }
        changed
    }
}
