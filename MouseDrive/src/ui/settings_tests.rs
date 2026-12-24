//! The setting rows as a user handles them, and every settings page in both languages.
use eframe::egui::accesskit::{Node, Role as NodeRole};
use eframe::egui::{
    Event, FontFamily, FullOutput, Galley, MouseWheelUnit, PointerButton, Pos2, Shape, TouchPhase,
};
use eframe::egui::{MouseWheelSource, Rect, Vec2, vec2};

use mousedrive::control::AbSide;
use mousedrive::profiles::ProfileStore;

use super::layout_tests::{app, app_with, click, draw, key, visible};
use super::*;

const DESK: Vec2 = vec2(1180., 680.);
const SLIDER: NodeRole = NodeRole::Slider;

/// The steering page after it has settled, with the screen reader on.
fn steering_page() -> (Context, App) {
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut app = app(0);
    app.tab = Tab::Steering;
    settle(&ctx, &mut app, DESK);
    (ctx, app)
}

fn settle(ctx: &Context, app: &mut App, size: Vec2) -> FullOutput {
    for _ in 0..15 {
        let _ = draw(ctx, app, size, vec![]);
    }
    draw(ctx, app, size, vec![])
}

fn nodes(output: &FullOutput) -> Vec<&Node> {
    let update = output.platform_output.accesskit_update.as_ref();
    let nodes = &update.expect("accesskit is on").nodes;
    nodes.iter().map(|(_, node)| node).collect()
}

/// What a screen reader says for a control: its own name or that of the label it points to.
fn name(output: &FullOutput, node: &Node) -> Option<String> {
    let update = output.platform_output.accesskit_update.as_ref()?;
    let label = || {
        let id = node.labelled_by().first()?;
        let (_, label) = update.nodes.iter().find(|(other, _)| other == id)?;
        label.label().or_else(|| label.value())
    };
    let own = node.label().or_else(label)?;
    (!own.is_empty()).then(|| own.to_owned())
}

fn center(output: &FullOutput, role: NodeRole, label: &str) -> Pos2 {
    let node = nodes(output)
        .into_iter()
        .find(|node| node.role() == role && name(output, node).as_deref() == Some(label))
        .unwrap_or_else(|| panic!("No {role:?} named {label}"));
    let r = node.bounds().expect("a drawn control has bounds");
    let mid = |a: f64, b: f64| ((a + b) * 0.5) as f32;
    Pos2::new(mid(r.x0, r.x1), mid(r.y0, r.y1))
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn wheel(lines: f32) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0., lines),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    }
}

fn sens(app: &App) -> f64 {
    app.session.config().tuning.mouse_sens
}

/// Presses the middle of the speed slider's rail, which moves the handle there and selects it.
fn take_speed(ctx: &Context, app: &mut App) -> Pos2 {
    let output = draw(ctx, app, DESK, vec![]);
    let middle = center(&output, SLIDER, app.cx().s.sens);
    let press = vec![Event::PointerMoved(middle), button(middle, true)];
    let _ = draw(ctx, app, DESK, press);
    let _ = draw(ctx, app, DESK, vec![button(middle, false)]);
    middle
}

#[test]
fn a_slider_goes_where_it_is_pressed_but_holds_still_when_grabbed_off_centre() {
    let (ctx, mut app) = steering_page();
    let handle = take_speed(&ctx, &mut app);
    let pressed = sens(&app);
    // The rail is logarithmic from 0.5 to 10, so its middle is their geometric mean.
    assert!((pressed - 5f64.sqrt()).abs() < 0.03, "{pressed}");

    let edge = handle + vec2(6., 0.);
    let grab = vec![Event::PointerMoved(edge), button(edge, true)];
    let _ = draw(&ctx, &mut app, DESK, grab);
    let _ = draw(&ctx, &mut app, DESK, vec![]);
    assert_eq!(sens(&app), pressed);

    let to = edge + vec2(40., 0.);
    let _ = draw(&ctx, &mut app, DESK, vec![Event::PointerMoved(to)]);
    assert!(sens(&app) > pressed);
    let back = vec![Event::PointerMoved(edge), button(edge, false)];
    let _ = draw(&ctx, &mut app, DESK, vec![Event::PointerMoved(edge)]);
    let _ = draw(&ctx, &mut app, DESK, back);
    assert!((sens(&app) - pressed).abs() < 0.02);
}

#[test]
fn the_keyboard_steps_the_selected_slider_and_delete_restores_the_default() {
    let (ctx, mut app) = steering_page();
    let _ = take_speed(&ctx, &mut app);
    app.session.config_mut().tuning.mouse_sens = 4.;
    let mut press = |k, modifiers| {
        let _ = draw(&ctx, &mut app, DESK, vec![key(k, modifiers)]);
        sens(&app)
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    near(press(Key::ArrowRight, Modifiers::NONE), 4.05);
    near(press(Key::ArrowLeft, Modifiers::NONE), 4.);
    near(press(Key::ArrowRight, Modifiers::SHIFT), 4.01);
    near(press(Key::Delete, Modifiers::NONE), 3.);
    near(press(Key::PageUp, Modifiers::NONE), 3.5);
    near(press(Key::PageDown, Modifiers::NONE), 3.);
}

#[test]
fn the_wheel_changes_only_the_selected_setting_under_the_pointer() {
    let (ctx, mut app) = steering_page();
    let output = draw(&ctx, &mut app, DESK, vec![]);
    let row = visible(&output, app.cx().s.sens);
    let moved = vec![Event::PointerMoved(row), wheel(1.)];
    let _ = draw(&ctx, &mut app, DESK, moved);
    assert_eq!(
        sens(&app),
        3.,
        "a row that is not selected belongs to the page"
    );

    let _ = take_speed(&ctx, &mut app);
    app.session.config_mut().tuning.mouse_sens = 4.;
    let _ = settle(&ctx, &mut app, DESK);
    let _ = draw(&ctx, &mut app, DESK, vec![wheel(1.)]);
    assert!((sens(&app) - 4.05).abs() < 1e-9, "{}", sens(&app));

    let elsewhere = row + vec2(0., 300.);
    let away = vec![Event::PointerMoved(elsewhere), wheel(1.)];
    let _ = draw(&ctx, &mut app, DESK, away);
    assert!((sens(&app) - 4.05).abs() < 1e-9);
}

#[test]
fn a_typed_value_waits_for_enter_and_escape_drops_it() {
    let (ctx, mut app) = steering_page();
    let type_and = |ctx: &Context, app: &mut App, end: Key| {
        let output = draw(ctx, app, DESK, vec![]);
        let shown = app.cx().lang.num(sens(app), 2);
        let field = visible(&output, &shown);
        click(ctx, app, DESK, field);
        let _ = draw(ctx, app, DESK, vec![]);
        let _ = draw(ctx, app, DESK, vec![Event::Text("4,2".into())]);
        assert_eq!(sens(app), 3.);
        let _ = draw(ctx, app, DESK, vec![key(end, Modifiers::NONE)]);
        let _ = draw(ctx, app, DESK, vec![]);
    };
    type_and(&ctx, &mut app, Key::Escape);
    assert_eq!(sens(&app), 3.);
    type_and(&ctx, &mut app, Key::Enter);
    assert_eq!(sens(&app), 4.2);
    let _ = draw(
        &ctx,
        &mut app,
        DESK,
        vec![key(Key::ArrowRight, Modifiers::NONE)],
    );
    assert!((sens(&app) - 4.25).abs() < 1e-9, "Enter selects the slider");
}

#[test]
fn a_changed_row_offers_its_default_and_the_page_offers_all_of_them() {
    let (ctx, mut app) = steering_page();
    let s = app.cx().s;
    let tip = crate::lang::fill(s.tip_reset_default, &[("v", "3,00")]);
    let offers = |output: &FullOutput| {
        nodes(output)
            .iter()
            .any(|node| node.label() == Some(tip.as_str()))
    };
    assert!(!offers(&draw(&ctx, &mut app, DESK, vec![])));

    app.session.config_mut().tuning.mouse_sens = 5.;
    let _ = draw(&ctx, &mut app, DESK, vec![]);
    let output = draw(&ctx, &mut app, DESK, vec![]);
    assert!(offers(&output));
    click(
        &ctx,
        &mut app,
        DESK,
        center(&output, NodeRole::Button, &tip),
    );
    assert_eq!(sens(&app), 3.);

    let t = &mut app.session.config_mut().tuning;
    (t.mouse_sens, t.steering_deadzone) = (5., 0.02);
    let _ = draw(&ctx, &mut app, DESK, vec![]);
    let output = draw(&ctx, &mut app, DESK, vec![]);
    let all = center(&output, NodeRole::Button, s.btn_tab_defaults);
    click(&ctx, &mut app, DESK, all);
    assert_eq!(app.session.config().tuning, Tuning::default());
}

/// The profile bar needs a folder; it goes away with this.
struct ProfileDir(PathBuf);

impl ProfileDir {
    fn new(name: &str) -> Self {
        let dir = format!("mousedrive-{name}-{}", std::process::id());
        Self(std::env::temp_dir().join(dir))
    }

    fn app(&self, language: i32) -> App {
        let store = ProfileStore::new(&self.0);
        store.ensure_initialized(&Tuning::default()).unwrap();
        app_with(language, Some(store))
    }
}

impl Drop for ProfileDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_profile_bar_keeps_every_button_in_place() {
    let dir = ProfileDir::new("bar");
    for language in [0, 1] {
        for size in [DESK, vec2(760., 560.)] {
            let ctx = Context::default();
            ctx.enable_accesskit();
            let mut app = dir.app(language);
            let s = app.cx().s;
            let places = |output: &FullOutput, compare: &str| {
                let button = |name| center(output, NodeRole::Button, name);
                let list = center(output, NodeRole::ComboBox, s.profile);
                let (undo, redo) = (button(s.btn_undo), button(s.btn_redo));
                let (manage, save) = (button(s.profile_actions), button(s.btn_save));
                let places = [list, undo, redo, button(compare), manage, save];
                assert!(places.windows(2).all(|pair| pair[0].x < pair[1].x));
                assert!(places.iter().all(|p| (p.y - places[0].y).abs() < 1.));
                assert!(places.iter().all(|p| p.x < size.x));
                places
            };
            let clean = places(&settle(&ctx, &mut app, size), "A/B");
            app.session.config_mut().tuning.mouse_sens = 4.;
            assert_eq!(places(&settle(&ctx, &mut app, size), "A/B"), clean);
            app.snap.ab_side = Some(AbSide::B);
            assert_eq!(places(&settle(&ctx, &mut app, size), "A/B: B"), clean);

            let save = clean[5];
            app.snap.ab_side = None;
            click(&ctx, &mut app, size, save);
            assert!(app.profiles.is_saving() || !app.session.is_dirty());
            assert_eq!(places(&draw(&ctx, &mut app, size, vec![]), "A/B"), clean);
        }
    }
}

#[test]
fn undo_in_the_profile_bar_takes_back_the_last_change() {
    let dir = ProfileDir::new("undo");
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut app = dir.app(0);
    app.session.config_mut().tuning.mouse_sens = 4.;
    app.push(&ctx, 0.);
    app.push(&ctx, 5000.);
    let output = settle(&ctx, &mut app, DESK);
    let undo = center(&output, NodeRole::Button, app.cx().s.btn_undo);
    click(&ctx, &mut app, DESK, undo);
    assert_eq!(sens(&app), 3.);
    let output = settle(&ctx, &mut app, DESK);
    let redo = center(&output, NodeRole::Button, app.cx().s.btn_redo);
    click(&ctx, &mut app, DESK, redo);
    assert_eq!(sens(&app), 4.);
}

/// Every settings page with everything unfolded, in a window that is tall enough to show it.
fn each_page(width: f32, mut check: impl FnMut(&str, Vec2, &FullOutput)) {
    let size = vec2(width, 3000.);
    for language in [0, 1] {
        for (page, tab, section, mode) in pages() {
            let ctx = Context::default();
            ctx.enable_accesskit();
            let mut app = app(language);
            let cfg = app.session.config_mut();
            (cfg.clutch_key, cfg.handbrake_key) = (65, 66);
            cfg.steering_max_rate_pct_s = 10000.;
            let t = &mut cfg.tuning;
            (t.steering_mode, t.brake_speed_assist, t.brake_hold_ms) = (mode, true, 1450);
            t.mouse_sens = 3.2;
            app.tab = tab;
            app.section = section;
            let output = settle(&ctx, &mut app, size);
            let closed: Vec<Pos2> = nodes(&output)
                .iter()
                .filter(|node| node.role() == NodeRole::DisclosureTriangle)
                .filter(|node| node.is_expanded() == Some(false))
                .filter_map(|node| node.bounds())
                .map(|r| Pos2::new(r.x0 as f32 + 20., ((r.y0 + r.y1) * 0.5) as f32))
                .collect();
            for pos in closed.into_iter().rev() {
                click(&ctx, &mut app, size, pos);
            }
            let output = settle(&ctx, &mut app, size);
            check(&format!("{page} {language} {width}"), size, &output);
        }
    }
}

fn pages() -> Vec<(&'static str, Tab, general_tab::Section, i32)> {
    use general_tab::Section as S;
    let steering = (0..5).map(|mode| ("steering", Tab::Steering, S::View, mode));
    let sections = [
        ("view", S::View),
        ("connection", S::Connection),
        ("keys", S::Keys),
        ("sound", S::Sound),
        ("game", S::Game),
    ];
    steering
        .chain([
            ("throttle", Tab::Throttle, S::View, 0),
            ("brake", Tab::Brake, S::View, 0),
            ("setup", Tab::Setup, S::View, 0),
        ])
        .chain(sections.map(|(name, section)| (name, Tab::General, section, 0)))
        .collect()
}

/// Window widths in points: the default and the smallest window, then the default one with the
/// interface at 150 % and 200 %, and the smallest one at 150 %.
const WIDTHS: [f32; 5] = [1180., 760., 787., 590., 507.];

/// The setup commands on Linux are the only fixed-width text on that page. They scroll sideways
/// in their box instead of wrapping, so a long line may leave it.
fn scrolls_sideways(page: &str, galley: &Galley) -> bool {
    let sections = &galley.job.sections;
    page.starts_with("setup ")
        && sections
            .iter()
            .all(|s| s.format.font_id.family == FontFamily::Monospace)
}

#[test]
fn no_text_is_cut_short_or_drawn_over_another_in_either_language() {
    let mut faults = Vec::new();
    for width in WIDTHS {
        each_page(width, |page, size, output| {
            let texts: Vec<(Rect, &str)> = output
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    Shape::Text(text) if !text.galley.text().is_empty() => Some((item, text)),
                    _ => None,
                })
                .flat_map(|(item, text)| text.galley.rows.iter().map(move |row| (item, text, row)))
                .filter(|(_, _, row)| row.visuals.mesh_bounds.is_positive())
                .map(|(item, text, row)| {
                    let at = text.pos.to_vec2() + row.pos.to_vec2();
                    let rect = row.visuals.mesh_bounds.translate(at);
                    let name = text.galley.text();
                    if text.galley.elided {
                        faults.push(format!("{page}: “{name}” is shortened"));
                    }
                    let clip = item.clip_rect.x_range();
                    let leaves =
                        rect.right() > size.x.min(clip.max) + 1. || rect.left() < clip.min - 1.;
                    if leaves && !scrolls_sideways(page, &text.galley) {
                        faults.push(format!("{page}: “{name}” leaves its area"));
                    }
                    (rect.shrink(1.), name)
                })
                .collect();
            for (i, (a, name)) in texts.iter().enumerate() {
                for (b, other) in &texts[i + 1..] {
                    // The two halves of the logo are one text drawn twice.
                    if a.intersects(*b) && name != other {
                        faults.push(format!("{page}: “{name}” and “{other}” overlap"));
                    }
                }
            }
        });
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn every_control_has_a_name_for_screen_readers() {
    let mut nameless = Vec::new();
    each_page(DESK.x, |page, _, output| {
        for node in nodes(output) {
            let control = matches!(
                node.role(),
                NodeRole::Slider
                    | NodeRole::SpinButton
                    | NodeRole::Button
                    | NodeRole::CheckBox
                    | NodeRole::Switch
                    | NodeRole::ComboBox
                    | NodeRole::RadioButton
                    | NodeRole::Image
            );
            let named = name(output, node).is_some();
            if control && !named {
                nameless.push(format!("{page}: {:?} at {:?}", node.role(), node.bounds()));
            }
        }
    });
    assert!(nameless.is_empty(), "{}", nameless.join("\n"));
}
