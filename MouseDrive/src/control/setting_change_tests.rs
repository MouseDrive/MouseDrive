//! Settings that change while driving, through the whole control tick.

use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use super::engine::Engine;
use super::io::ControlIo;
use super::{Command, Options, Shared};
use crate::config::Config;
use crate::input::{DeviceFilter, InputCounters, Motion, MouseButton};
use crate::output::{OutputBackend, OutputFrame, WriteError};
use crate::platform::{CursorHold, ForegroundWindow, WindowId};
use crate::priority::Priorities;
use crate::setup::SetupReport;
use crate::status::{Cue, SessionState};

const TICK_MS: f64 = 4.0;

struct Device(Arc<Mutex<Vec<f64>>>);

impl OutputBackend for Device {
    fn write(&mut self, frame: &OutputFrame) -> Result<(), WriteError> {
        self.0.lock().unwrap().push(frame.steering);
        Ok(())
    }

    fn describe(&self) -> String {
        "test".to_string()
    }
}

#[derive(Default)]
pub(super) struct FakeIo {
    pub(super) counts: i64,
    /// The left mouse button is held down.
    pub(super) left: bool,
    /// The one key that is held down.
    pub(super) key: Option<i32>,
    pub(super) foreground: bool,
    /// The window in front, when it is not one of ours.
    pub(super) window: Option<ForegroundWindow>,
    pub(super) cursor_hidden: bool,
    pub(super) cursor_lock: Option<(WindowId, CursorHold)>,
    written: Arc<Mutex<Vec<f64>>>,
}

impl ControlIo for FakeIo {
    fn wait_input(&mut self, _sleep_ms: f64) -> bool {
        false
    }
    fn take_motion(&mut self) -> Motion {
        Motion {
            counts: std::mem::take(&mut self.counts),
            oldest_ns: None,
        }
    }
    fn now_ns(&self) -> u64 {
        0
    }
    fn buttons(&self) -> (bool, bool) {
        (self.left, false)
    }
    fn take_buttons(&mut self) -> (bool, bool) {
        (self.left, false)
    }
    fn take_middle_click(&mut self) -> bool {
        false
    }
    fn force_release(&mut self, _button: MouseButton) -> bool {
        false
    }
    fn clear_input(&mut self) {
        self.counts = 0;
    }
    fn input_counters(&self) -> InputCounters {
        InputCounters::default()
    }
    fn device_filter(&self) -> DeviceFilter {
        DeviceFilter::AllMice
    }
    fn registration_ok(&self) -> bool {
        true
    }
    fn request_register(&mut self) {}
    fn refresh_filter(&mut self) {}
    fn apply_input_settings(&mut self, _input_sink: bool, _device_path: &str) {}
    fn key_down(&self, vk: i32) -> bool {
        self.key == Some(vk)
    }
    fn buttons_swapped(&self) -> bool {
        false
    }
    fn app_foreground(&self) -> bool {
        self.foreground
    }
    fn foreground_window(&self) -> Option<ForegroundWindow> {
        self.window.clone()
    }
    fn foreground_window_id(&self) -> Option<WindowId> {
        self.window.as_ref().map(|w| w.id)
    }
    fn window_exists(&self, _id: WindowId) -> bool {
        true
    }
    fn input_desktop_active(&self) -> bool {
        true
    }
    fn session(&self) -> SessionState {
        SessionState::Active
    }
    fn priorities(&self) -> Priorities {
        Priorities::default()
    }
    fn keep_cpu_budget(&mut self) {}
    fn device_events(&self) -> (u64, u64) {
        (0, 0)
    }
    fn connect(
        &mut self,
        _device_id: u32,
        _buttons_required: i32,
        _clutch_required: bool,
        _handbrake_required: bool,
    ) -> (SetupReport, Option<Box<dyn OutputBackend>>) {
        let device = Device(Arc::clone(&self.written));
        (SetupReport::default(), Some(Box::new(device)))
    }
    fn cursor_hidden(&self) -> bool {
        self.cursor_hidden
    }
    fn set_cursor_lock(&mut self, target: Option<(WindowId, CursorHold)>) {
        self.cursor_lock = target;
    }
    fn play(&mut self, _cue: Cue, _volume_pct: u8) {}
}

pub(super) struct Rig {
    pub(super) engine: Engine,
    pub(super) io: FakeIo,
    pub(super) shared: Arc<Shared>,
    commands: Receiver<Command>,
    pub(super) now_ms: f64,
}

impl Rig {
    /// The wheel is held at 60% of its range.
    pub(super) fn new(config: &Config) -> Self {
        Self::with_options(config, Options::default())
    }

    pub(super) fn with_options(config: &Config, options: Options) -> Self {
        let (shared, commands) = Shared::new(config.clone());
        let mut rig = Self {
            engine: Engine::new(config.clone(), 0, options),
            io: FakeIo::default(),
            shared,
            commands,
            now_ms: 0.0,
        };
        rig.tick();
        rig.io.counts = (0.6 * crate::logic::STEERING_RANGE / config.tuning.mouse_sens) as i64;
        rig.tick();
        rig
    }

    pub(super) fn tick(&mut self) -> f64 {
        self.tick_after(TICK_MS);
        self.output()
    }

    pub(super) fn tick_after(&mut self, ms: f64) {
        self.now_ms += ms;
        self.engine
            .tick(self.now_ms, &mut self.io, &self.shared, &self.commands);
    }

    /// The next tick when the engine itself asks for it.
    pub(super) fn paced_tick(&mut self) {
        self.tick_after(self.engine.interval_ms());
    }

    /// The largest step within `ticks`.
    fn largest_step(&mut self, ticks: usize) -> f64 {
        let mut previous = self.shared.snapshot().frame.steering;
        (0..ticks).fold(0.0, |largest, _| {
            let next = self.tick();
            let step = (next - previous).abs();
            previous = next;
            step.max(largest)
        })
    }

    fn output(&self) -> f64 {
        self.shared.snapshot().frame.steering
    }
}

fn soft_and_sharp() -> (Config, Config) {
    let mut soft = Config::default();
    soft.tuning.steering_layers.expo = true;
    let mut sharp = soft.clone();
    sharp.tuning.steering_expo = 3.0;
    (soft, sharp)
}

/// Output for the held wheel once the settings have been used for a while.
fn settled(config: &Config) -> f64 {
    Rig::new(config).output()
}

#[test]
fn profile_ab_and_slider_changes_reach_the_device_without_a_jump() {
    let (soft, sharp) = soft_and_sharp();
    let (from, to) = (settled(&soft), settled(&sharp));
    let largest = (from - to).abs() * TICK_MS / 100.0 + 1e-9;
    assert!(from - to > 0.2);

    let mut rig = Rig::new(&soft);
    let epoch = rig.shared.config_epoch();
    rig.shared.publish_config(&sharp, epoch).unwrap();
    assert!(rig.largest_step(26) <= largest);
    assert_eq!(rig.output(), to);

    rig.shared.send(Command::StartAb);
    rig.tick();
    let epoch = rig.shared.config_epoch();
    rig.shared.publish_config(&soft, epoch).unwrap();
    assert!(rig.largest_step(26) <= largest);
    assert_eq!(rig.output(), from);

    rig.shared.send(Command::ToggleAb);
    assert!(rig.largest_step(26) <= largest);
    assert_eq!(rig.output(), to);

    rig.shared.send(Command::ApplyProfile {
        name: "Soft".to_string(),
        tuning: Box::new(soft.tuning.clone()),
    });
    assert!(rig.largest_step(26) <= largest);
    assert_eq!(rig.output(), from);
}

#[test]
fn a_reconnect_during_the_fade_continues_from_the_current_position() {
    let (soft, sharp) = soft_and_sharp();
    let mut rig = Rig::new(&soft);
    let mut undisturbed = Rig::new(&soft);
    for rig in [&mut rig, &mut undisturbed] {
        let epoch = rig.shared.config_epoch();
        rig.shared.publish_config(&sharp, epoch).unwrap();
        (0..10).for_each(|_| {
            rig.tick();
        });
    }
    let before = rig.output();
    rig.io.written.lock().unwrap().clear();
    rig.shared.send(Command::Reconnect);
    for _ in 0..20 {
        assert_eq!(rig.tick(), undisturbed.tick());
    }
    let written = rig.io.written.lock().unwrap();
    assert!((written[0] - before).abs() < 0.02);
    assert_eq!(written.last(), Some(&settled(&sharp)));
}

#[test]
fn a_pause_ends_the_fade_and_driving_starts_at_the_center() {
    let (soft, sharp) = soft_and_sharp();
    let mut rig = Rig::new(&soft);
    let epoch = rig.shared.config_epoch();
    rig.shared.publish_config(&sharp, epoch).unwrap();
    rig.largest_step(5);
    rig.shared.send(Command::SetCapture(false));
    assert_eq!(rig.tick(), 0.0);
    // A profile change while paused must not show up afterwards.
    let epoch = rig.shared.config_epoch();
    rig.shared.publish_config(&soft, epoch).unwrap();
    rig.tick();
    rig.shared.send(Command::SetCapture(true));
    assert_eq!(rig.largest_step(30), 0.0);
}
