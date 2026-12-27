//! What happens to the pointer while driving, through the whole control tick.

use super::Command;
use super::setting_change_tests::Rig;
use crate::config::Config;
use crate::platform::{CursorHold, ForegroundWindow, WindowId};

const GAME: WindowId = 10;
const PINNED: Option<(WindowId, CursorHold)> = Some((GAME, CursorHold::Point));
const KEPT: Option<(WindowId, CursorHold)> = Some((GAME, CursorHold::Window));

fn window(id: WindowId) -> Option<ForegroundWindow> {
    Some(ForegroundWindow {
        id,
        own_process: false,
        class_name: "Window".into(),
        process_name: Some("game.exe".into()),
    })
}

/// Driving in a game that hides the pointer.
fn driving(keep: bool, pin: bool) -> Rig {
    let mut rig = Rig::new(&Config {
        cursor_lock_enabled: keep,
        cursor_pin_enabled: pin,
        ..Config::default()
    });
    rig.io.window = window(GAME);
    rig.io.cursor_hidden = true;
    rig
}

/// The mouse moves by `counts` in every tick for 400 ms.
fn held_after(rig: &mut Rig, counts: i64) -> Option<(WindowId, CursorHold)> {
    (0..100).for_each(|_| {
        rig.io.counts = counts;
        rig.tick();
    });
    rig.io.cursor_lock
}

fn held_after_a_while(rig: &mut Rig) -> Option<(WindowId, CursorHold)> {
    held_after(rig, 1)
}

#[test]
fn the_pointer_moves_freely_unless_the_user_asks_otherwise() {
    assert!(!Config::default().cursor_pin_enabled);
    assert_eq!(held_after_a_while(&mut driving(false, false)), None);
    assert_eq!(held_after_a_while(&mut driving(true, false)), KEPT);
    assert_eq!(held_after_a_while(&mut driving(false, true)), PINNED);
    assert_eq!(held_after_a_while(&mut driving(true, true)), PINNED);
}

#[test]
fn a_menu_that_shows_the_pointer_can_be_used() {
    for (keep, in_menu) in [(false, None), (true, KEPT)] {
        let mut rig = driving(keep, true);
        assert_eq!(held_after_a_while(&mut rig), PINNED);
        rig.io.cursor_hidden = false;
        assert_eq!(held_after_a_while(&mut rig), in_menu);
        rig.io.cursor_hidden = true;
        assert_eq!(held_after_a_while(&mut rig), PINNED);
    }
}

#[test]
fn a_video_that_hides_the_pointer_only_at_rest_is_left_alone() {
    let mut rig = driving(false, true);
    assert_eq!(held_after(&mut rig, 0), None);
    rig.io.cursor_hidden = false;
    assert_eq!(held_after(&mut rig, 1), None);
    rig.io.cursor_hidden = true;
    assert_eq!(held_after(&mut rig, 0), None);
}

#[test]
fn a_hand_at_rest_does_not_release_a_pinned_pointer() {
    let mut rig = driving(false, true);
    assert_eq!(held_after(&mut rig, 1), PINNED);
    assert_eq!(held_after(&mut rig, 0), PINNED);
}

#[test]
fn windows_opened_before_the_game_do_not_matter() {
    let mut rig = driving(true, true);
    rig.io.cursor_hidden = false;
    rig.io.window = window(GAME + 1);
    assert_eq!(
        held_after_a_while(&mut rig),
        Some((GAME + 1, CursorHold::Window))
    );
    rig.io.cursor_hidden = true;
    rig.io.window = window(GAME);
    assert_eq!(held_after_a_while(&mut rig), PINNED);
}

#[test]
fn the_pointer_is_never_pinned_in_our_own_window_or_the_shell() {
    for (own_process, process_name) in [(true, "mousedrive.exe"), (false, "explorer.exe")] {
        let mut rig = driving(false, true);
        rig.io.window = window(GAME).map(|w| ForegroundWindow {
            own_process,
            process_name: Some(process_name.into()),
            ..w
        });
        assert_eq!(held_after_a_while(&mut rig), None);
    }
}

#[test]
fn a_pause_another_window_or_the_switch_releases_a_pinned_pointer() {
    let mut rig = driving(false, true);
    assert_eq!(held_after_a_while(&mut rig), PINNED);
    rig.io.window = window(GAME + 1);
    (0..15).for_each(|_| {
        rig.tick();
    });
    assert_eq!(rig.io.cursor_lock, None);
    rig.io.window = window(GAME);
    assert_eq!(held_after_a_while(&mut rig), PINNED);

    rig.shared.send(Command::SetCapture(false));
    rig.tick();
    assert_eq!(rig.io.cursor_lock, None);
    rig.shared.send(Command::SetCapture(true));
    assert_eq!(held_after_a_while(&mut rig), PINNED);

    let epoch = rig.shared.config_epoch();
    rig.shared
        .publish_config(&Config::default(), epoch)
        .unwrap();
    rig.tick();
    assert_eq!(rig.io.cursor_lock, None);
}

#[test]
fn a_pinned_pointer_does_not_change_the_steering() {
    let (mut free, mut pinned) = (driving(false, false), driving(false, true));
    for counts in (0..200).map(|i| if i % 20 < 10 { 40 } else { -40 }) {
        free.io.counts = counts;
        pinned.io.counts = counts;
        assert_eq!(free.tick(), pinned.tick());
    }
    assert_eq!(pinned.io.cursor_lock, PINNED);
}
