//! Exercise the actual egui panels without opening a window or starting the control loop.
use super::*;
use eframe::egui::{Event, FullOutput, PointerButton, Pos2, RawInput, Rect, Shape, Vec2, vec2};
use mousedrive::status::{AppStatus, Connection};

fn app(language: i32) -> App {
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
        store: None,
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

fn draw(ctx: &Context, app: &mut App, size: Vec2, events: Vec<Event>) -> FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..Default::default()
    };
    app.apply_view(ctx);
    let cx = app.cx();
    let mut output = ctx.run_ui(input, |ui| app.render_panels(ui, &cx, 0.));
    // Headless tests inspect shapes and have no renderer to consume texture updates.
    output.textures_delta.clear();
    output
}

fn visible(output: &FullOutput, label: &str) -> Pos2 {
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

fn click(ctx: &Context, app: &mut App, size: Vec2, pos: Pos2) {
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

#[test]
fn brake_assist_displays_live_and_missing_speed_in_both_languages() {
    for language in [0, 1] {
        let ctx = Context::default();
        let mut app = app(language);
        app.tab = Tab::Brake;
        app.session.config_mut().tuning.brake_speed_assist = true;
        let size = vec2(1180., 680.);
        let _ = draw(&ctx, &mut app, size, vec![]);
        let output = draw(&ctx, &mut app, size, vec![]);
        let s = app.cx().s;
        visible(&output, s.brake_speed_assist);
        visible(&output, s.brake_speed_min);
        visible(&output, s.brake_speed_full);
        visible(&output, s.brake_speed_missing);
        app.snap.speed_kmh = Some(100.);
        let output = draw(&ctx, &mut app, size, vec![]);
        let expected = crate::lang::fill(
            s.brake_speed_live,
            &[("speed", "100"), ("limit", &app.cx().lang.pct(0.825, 1))],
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
    visible(&output, app.cx().s.live_title);
    assert_eq!(&cfg, app.session.config());
}
