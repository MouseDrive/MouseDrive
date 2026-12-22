use eframe::egui::{Context, FullOutput, Shape, vec2};

use super::super::layout_tests::{app, click, draw, visible};
use super::*;
use crate::update::ReleaseInfo;

const NOW: i64 = 2_000_000_000;
const NEWER: &str = "v999.0.0";

fn release(version: &str) -> ReleaseInfo {
    ReleaseInfo {
        version: version.to_string(),
        html_url: String::new(),
        zip_url: None,
        sums_url: None,
        zip_name: String::new(),
    }
}

fn shows(output: &FullOutput, label: &str) -> bool {
    output
        .shapes
        .iter()
        .any(|item| matches!(&item.shape, Shape::Text(text) if text.galley.text() == label))
}

#[test]
fn a_check_is_due_a_day_after_success_and_an_hour_after_failure() {
    let hour = RETRY_INTERVAL_S;
    let cases = [
        (0, 0, true),
        (NOW - 23 * hour, 0, false),
        (NOW - 24 * hour, 0, true),
        (0, NOW - hour + 1, false),
        (0, NOW - hour, true),
        (NOW - hour, NOW - 2 * hour, false),
        (NOW + hour, NOW + hour, true),
    ];
    for (last_update_check, last_failed_check, expected) in cases {
        let cfg = Config {
            last_update_check,
            last_failed_check,
            ..Config::default()
        };
        assert_eq!(
            due(&cfg, NOW),
            expected,
            "{last_update_check} {last_failed_check}"
        );
        let off = Config {
            auto_check_updates: false,
            ..cfg
        };
        assert!(!due(&off, NOW));
    }
}

#[test]
fn only_an_answer_counts_as_the_check_of_the_day() {
    let mut cfg = Config {
        last_update_check: 5,
        ..Config::default()
    };
    record(&mut cfg, &UpdateStatus::Available(release(NEWER)), NOW);
    assert_eq!((cfg.last_update_check, cfg.last_failed_check), (NOW, 0));
    assert_eq!(cfg.available_version, NEWER);

    record(&mut cfg, &UpdateStatus::Failed, NOW + 9);
    assert_eq!(
        (cfg.last_update_check, cfg.last_failed_check),
        (NOW, NOW + 9)
    );
    assert_eq!(cfg.available_version, NEWER);

    record(&mut cfg, &UpdateStatus::UpToDate, NOW + 20);
    assert_eq!(
        (cfg.last_update_check, cfg.last_failed_check),
        (NOW + 20, 0)
    );
    assert_eq!(cfg.available_version, "");
}

#[test]
fn a_failed_install_is_not_a_check() {
    let before = Config::default();
    let failed = UpdateStatus::UpdateFailed {
        page: String::new(),
        reason: FailReason::Network,
    };
    for status in [UpdateStatus::ReadyToRestart, failed] {
        let mut cfg = before.clone();
        record(&mut cfg, &status, NOW);
        assert_eq!(cfg, before);
    }
}

#[test]
fn only_a_newer_version_that_was_not_skipped_is_remembered() {
    let saved = |version: &str| Config {
        available_version: version.to_string(),
        ..Config::default()
    };
    assert_eq!(remembered_version(&saved(NEWER)), Some(NEWER));
    for version in ["", "v0.0.1", env!("CARGO_PKG_VERSION"), "999", "v999.x.0"] {
        assert_eq!(remembered_version(&saved(version)), None, "{version:?}");
    }
    let skipped = Config {
        skipped_version: NEWER.to_string(),
        ..saved(NEWER)
    };
    assert_eq!(remembered_version(&skipped), None);
}

#[test]
fn a_saved_version_is_offered_without_a_connection_until_it_is_skipped() {
    for language in [0, 1] {
        for size in [vec2(1180., 680.), vec2(760., 560.)] {
            let ctx = Context::default();
            let mut app = app(language);
            let s = app.cx().s;
            let label = format!("⬆ {} {NEWER}", s.upd_update_btn);
            let _ = draw(&ctx, &mut app, size, vec![]);
            assert!(!shows(&draw(&ctx, &mut app, size, vec![]), &label));

            app.session.config_mut().available_version = NEWER.to_string();
            let _ = draw(&ctx, &mut app, size, vec![]);
            let output = draw(&ctx, &mut app, size, vec![]);
            visible(&output, &label);
            assert!(!app.updater.busy());

            let skip = visible(&output, s.upd_skip);
            click(&ctx, &mut app, size, skip);
            assert_eq!(app.session.config().skipped_version, NEWER);
            assert!(!shows(&draw(&ctx, &mut app, size, vec![]), &label));
        }
    }
}
