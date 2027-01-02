//! Exercise the actual egui panels without opening a window or starting the control loop.
use super::*;
use eframe::egui::{Event, FullOutput, PointerButton, Pos2, RawInput, Rect, Shape, Vec2, vec2};
use mousedrive::profiles::ProfileStore;
use mousedrive::status::{AppStatus, Connection};

pub(super) fn app(language: i32) -> App {
    app_with(language, None)
}

pub(super) fn app_with(language: i32, store: Option<ProfileStore>) -> App {
    let config = Config {
        language,
        auto_check_updates: false,
        ..Default::default()
    };
    let (shared, _) = Shared::new(config.clone());
    let startup = Startup {
        disk: Some(config.clone()),
        config,
        config_path: None,
        store,
        notices: Vec::new(),
    };
    let mut app = App::new(
        startup,
        shared,
        Arc::new(DiskWriter::start()),
        Arc::new(AtomicBool::new(false)),
        ExitRequest::new(),
    );
    app.snap.status = AppStatus::Active;
    app.snap.connection = Connection::Connected;
    app.snap.capture = true;
    app.snap.registration_ok = true;
    app
}

pub(super) fn draw(ctx: &Context, app: &mut App, size: Vec2, events: Vec<Event>) -> FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..Default::default()
    };
    install_fonts(ctx);
    app.apply_view(ctx);
    let cx = app.cx();
    let mut output = ctx.run_ui(input, |ui| app.render_panels(ui, &cx, 0.));
    // Headless tests inspect shapes and have no renderer to consume texture updates.
    output.textures_delta.clear();
    output
}

/// A whole frame in the order `App::ui` uses, at a chosen time.
fn frame(ctx: &Context, app: &mut App, now_ms: f64, events: Vec<Event>) -> FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180., 680.))),
        time: Some(now_ms / 1000.),
        events,
        ..Default::default()
    };
    install_fonts(ctx);
    app.apply_view(ctx);
    let cx = app.cx();
    let mut output = ctx.run_ui(input, |ui| {
        let ctx = ui.ctx().clone();
        app.shortcuts(&ctx, &cx);
        app.render_panels(ui, &cx, now_ms);
        app.push(&ctx, now_ms);
    });
    output.textures_delta.clear();
    output
}

pub(super) fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

pub(super) fn visible(output: &FullOutput, label: &str) -> Pos2 {
    output
        .shapes
        .iter()
        .rev()
        .find_map(|item| {
            let Shape::Text(text) = &item.shape else {
                return None;
            };
            let rect = Rect::from_min_size(text.pos, text.galley.size());
            (text.galley.text() == label && item.clip_rect.expand(1.).contains_rect(rect))
                .then_some(rect.center())
        })
        .unwrap_or_else(|| panic!("Missing or clipped label {label}"))
}

pub(super) fn click(ctx: &Context, app: &mut App, size: Vec2, pos: Pos2) {
    for pressed in [true, false] {
        let click = Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let _ = draw(ctx, app, size, vec![Event::PointerMoved(pos), click]);
    }
}

#[test]
fn quick_tuning_opens_the_axis_for_the_displayed_value() {
    for language in [0, 1] {
        let ctx = Context::default();
        let mut app = app(language);
        let size = vec2(1180., 680.);
        app.session.config_mut().tuning.throttle_ramp_ms = 235;
        let _ = draw(&ctx, &mut app, size, vec![]);
        let output = draw(&ctx, &mut app, size, vec![]);
        let pos = visible(&output, &format!("{} · 235 ms", app.cx().s.quick_rise));
        click(&ctx, &mut app, size, pos);
        assert_eq!(app.tab, Tab::Throttle);
        assert_eq!(app.session.config().tuning.throttle_ramp_ms, 235);
    }
}

#[test]
fn dashboard_actions_fit_and_monitor_opens_in_both_layouts() {
    for language in [0, 1] {
        for size in [vec2(1180., 680.), vec2(760., 560.)] {
            let ctx = Context::default();
            let mut app = app(language);
            let s = app.cx().s;
            let _ = draw(&ctx, &mut app, size, vec![]);
            let output = draw(&ctx, &mut app, size, vec![]);
            visible(&output, s.btn_reset_steering);
            visible(&output, s.g_brake);
            visible(&output, s.g_throttle);
            let pos = visible(&output, s.monitor);
            click(&ctx, &mut app, size, pos);
            assert_eq!(app.tab, Tab::Monitor);
        }
    }
}

#[test]
fn optional_pedals_and_key_conflicts_are_visible_in_both_languages() {
    use super::keybind::{KeyField, conflicts_for};
    for language in [0, 1] {
        let ctx = Context::default();
        let mut app = app(language);
        let size = vec2(1180., 820.);
        let s = app.cx().s;
        assert_eq!(
            widgets::key_text(s, mousedrive::keys::VK_LBUTTON),
            s.pill_lmb
        );
        assert_eq!(
            widgets::key_text(s, mousedrive::keys::VK_RBUTTON),
            s.pill_rmb
        );
        let cfg = app.session.config_mut();
        cfg.clutch_key = 65;
        cfg.handbrake_key = 66;
        cfg.throttle_key = 65;
        cfg.gear_keys_enabled = false;
        cfg.gear_up_key = 65;
        assert_eq!(conflicts_for(cfg, KeyField::Throttle), [KeyField::Clutch]);
        assert!(conflicts_for(cfg, KeyField::ClutchBite).is_empty());
        let _ = draw(&ctx, &mut app, size, vec![]);
        let output = draw(&ctx, &mut app, size, vec![]);
        visible(&output, s.g_clutch);
        visible(&output, s.g_handbrake);
        app.tab = Tab::General;
        app.section = general_tab::Section::Keys;
        let _ = draw(&ctx, &mut app, size, vec![]);
        let output = draw(&ctx, &mut app, size, vec![]);
        visible(&output, s.key_recenter);
        let pos = visible(&output, s.sec_extra_axes);
        click(&ctx, &mut app, size, pos);
        for _ in 0..15 {
            let _ = draw(&ctx, &mut app, size, vec![]);
        }
        let output = draw(&ctx, &mut app, size, vec![]);
        visible(&output, s.key_clutch_bite);
    }
}

/// The rows of the brake assist as on a system that can read the ACC speed.
fn draw_available_assist(ctx: &Context, app: &mut App) -> FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180., 680.))),
        ..Default::default()
    };
    install_fonts(ctx);
    app.apply_view(ctx);
    let cx = app.cx();
    let defaults = mousedrive::config::Tuning::default();
    let tuning = &mut app.session.config_mut().tuning;
    let snap = &app.snap;
    let mut output = ctx.run_ui(input, |ui| {
        page::rows(ui, |ui| {
            brake_tab::assist_rows(ui, &cx, tuning, &defaults, snap, true);
        });
    });
    output.textures_delta.clear();
    output
}

fn shows(output: &FullOutput, label: &str) -> bool {
    output
        .shapes
        .iter()
        .any(|item| matches!(&item.shape, Shape::Text(text) if text.galley.text() == label))
}

#[cfg(not(windows))]
#[test]
fn brake_assist_is_locked_and_says_why_outside_windows() {
    const ROW_WIDTH: f32 = page::MAX_WIDTH;
    for (language, stored) in [(0, false), (0, true), (1, false), (1, true)] {
        let ctx = Context::default();
        let mut app = app(language);
        app.tab = Tab::Brake;
        app.session.config_mut().tuning.brake_speed_assist = stored;
        let size = vec2(1180., 680.);
        let _ = draw(&ctx, &mut app, size, vec![]);
        let output = draw(&ctx, &mut app, size, vec![]);
        let s = app.cx().s;
        visible(&output, s.brake_speed_windows_only);
        assert!(!shows(&output, s.brake_speed_min));
        assert!(!shows(&output, s.brake_speed_missing));
        // The label, the switch and the way back all lie on this line.
        let label = visible(&output, s.brake_speed_assist);
        let mut x = 0.;
        while x < ROW_WIDTH {
            click(&ctx, &mut app, size, label + vec2(x, 0.));
            assert_eq!(app.session.config().tuning.brake_speed_assist, stored);
            x += 15.;
        }
    }
}

#[test]
fn brake_assist_displays_live_and_missing_speed_in_both_languages() {
    for language in [0, 1] {
        let ctx = Context::default();
        let mut app = app(language);
        app.session.config_mut().tuning.brake_speed_assist = true;
        let _ = draw_available_assist(&ctx, &mut app);
        let output = draw_available_assist(&ctx, &mut app);
        let s = app.cx().s;
        assert!(!shows(&output, s.brake_speed_windows_only));
        visible(&output, s.brake_speed_assist);
        visible(&output, s.brake_speed_min);
        visible(&output, s.brake_speed_full);
        visible(&output, s.brake_speed_missing);
        app.snap.speed_kmh = Some(100.);
        let output = draw_available_assist(&ctx, &mut app);
        let expected = crate::lang::fill(
            s.brake_speed_live,
            &[("speed", "100"), ("limit", &app.cx().lang.pct(0.965, 1))],
        );
        visible(&output, &expected);
        let reset = brake_tab::brake_defaults(&app.session.config().tuning);
        assert!(!reset.brake_speed_assist);
    }
}

#[test]
fn setup_request_is_consumed_once_and_keeps_the_profile() {
    let mut app = app(0);
    let cfg = app.session.config().clone();
    let ctx = Context::default();
    app.setup.open = true;
    let size = vec2(1180., 680.);
    let _ = draw(&ctx, &mut app, size, vec![]);
    assert_eq!(app.tab, Tab::Setup);
    assert!(!app.setup.open);
    app.tab = Tab::Steering;
    let output = draw(&ctx, &mut app, size, vec![]);
    assert_eq!(app.tab, Tab::Steering);
    visible(&output, app.cx().s.sens);
    assert_eq!(&cfg, app.session.config());
}

/// Tabs to the first control that is not a text field.
fn focus_a_control(ctx: &Context, app: &mut App) {
    for _ in 0..12 {
        let _ = frame(ctx, app, 0., vec![key(Key::Tab, Modifiers::NONE)]);
        let _ = frame(ctx, app, 0., vec![]);
        if ctx.egui_wants_keyboard_input() && !ctx.text_edit_focused() {
            return;
        }
    }
    panic!("No control took the focus");
}

#[test]
fn a_focused_control_leaves_undo_and_the_driving_keys_alone() {
    let ctx = Context::default();
    let mut app = app(0);
    app.tab = Tab::Steering;
    focus_a_control(&ctx, &mut app);
    assert_eq!(app.keyboard_state(&ctx), 0);

    app.session.config_mut().tuning.mouse_sens = 4.;
    let _ = frame(&ctx, &mut app, 1000., vec![]);
    let undo = key(Key::Z, Modifiers::COMMAND);
    let _ = frame(&ctx, &mut app, 2000., vec![undo]);
    assert_eq!(app.session.config().tuning.mouse_sens, 3.);

    // The same key must not step a setting and shift a gear at once.
    app.session.config_mut().gear_up_key = 0x26;
    assert_eq!(app.keyboard_state(&ctx), KEYBOARD_TEXT);
}

#[test]
fn quick_steps_share_one_undo_entry_and_a_pause_starts_another() {
    let ctx = Context::default();
    let mut app = app(0);
    let _ = frame(&ctx, &mut app, 0., vec![]);
    for (now_ms, sens) in [(100., 3.1), (300., 3.2), (500., 3.3)] {
        app.session.config_mut().tuning.mouse_sens = sens;
        let _ = frame(&ctx, &mut app, now_ms, vec![]);
    }
    let _ = frame(&ctx, &mut app, 1200., vec![]);
    app.session.config_mut().tuning.mouse_sens = 3.4;
    let _ = frame(&ctx, &mut app, 1300., vec![]);
    let _ = frame(&ctx, &mut app, 2000., vec![]);

    app.session.undo();
    assert_eq!(app.session.config().tuning.mouse_sens, 3.3);
    app.session.undo();
    assert_eq!(app.session.config().tuning.mouse_sens, 3.);
}
