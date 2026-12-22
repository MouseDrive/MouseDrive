use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::*;

const NOT_IN_THIS_TEST: Duration = Duration::from_secs(3600);
const START: Launch = Launch {
    counted: true,
    just_installed: false,
    rolled_back: false,
};

/// The backup generation belongs to the whole process, so these tests take turns.
static TURN: Mutex<()> = Mutex::new(());

struct Install {
    dir: PathBuf,
    exe: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Install {
    fn updated(name: &str) -> Self {
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("mousedrive-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("mousedrive.exe");
        fs::write(&exe, "new").unwrap();
        fs::write(install::backup_path(&exe), "old").unwrap();
        Self {
            dir,
            exe,
            _turn: turn,
        }
    }

    fn start(&self, launch: Launch) -> Verdict {
        begin_within(&self.exe, launch, NOT_IN_THIS_TEST)
    }

    fn program(&self) -> String {
        fs::read_to_string(&self.exe).unwrap()
    }

    fn backup(&self) -> Option<String> {
        fs::read_to_string(install::backup_path(&self.exe)).ok()
    }

    fn tries(&self) -> Option<String> {
        fs::read_to_string(tries_path(&self.exe)).ok()
    }

    fn set_tries(&self, text: &str) {
        fs::write(tries_path(&self.exe), text).unwrap();
    }
}

impl Drop for Install {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn counted(starts: u32) -> Option<String> {
    Some(format!("{VERSION} {starts}\n"))
}

fn on_trial(verdict: Verdict) -> Trial {
    match verdict {
        Verdict::OnTrial(trial) => trial,
        other => panic!("not on trial: {other:?}"),
    }
}

#[test]
fn the_third_start_goes_back_after_two_that_did_not_end_well() {
    let install = Install::updated("goes-back");
    for starts in [1, 2] {
        on_trial(install.start(START));
        assert_eq!(install.tries(), counted(starts));
        assert_eq!(install.program(), "new");
    }

    assert!(matches!(install.start(START), Verdict::WentBack));
    assert_eq!(install.program(), "old");
    assert_eq!((install.backup(), install.tries()), (None, None));
}

#[test]
fn the_previous_version_starts_normally_after_a_rollback() {
    let install = Install::updated("no-loop");
    install.set_tries(&counted(MAX_BAD_STARTS).unwrap());
    assert!(matches!(install.start(START), Verdict::WentBack));

    let rolled_back = Launch {
        rolled_back: true,
        ..START
    };
    for launch in [rolled_back, START, START, START] {
        assert!(matches!(install.start(launch), Verdict::Settled));
        assert_eq!(install.program(), "old");
        assert_eq!(install.tries(), None);
    }
}

#[test]
fn a_normal_exit_ends_the_trial() {
    let install = Install::updated("exit");
    on_trial(install.start(START));
    on_trial(install.start(START)).passed();
    assert_eq!((install.backup(), install.tries()), (None, None));

    assert!(matches!(install.start(START), Verdict::Settled));
    assert_eq!(install.program(), "new");
}

#[test]
fn running_long_enough_ends_the_trial() {
    let install = Install::updated("time");
    on_trial(begin_within(
        &install.exe,
        START,
        Duration::from_millis(200),
    ));
    assert_eq!(install.backup().as_deref(), Some("old"));

    let deadline = Instant::now() + Duration::from_secs(10);
    while install.backup().is_some() || install.tries().is_some() {
        assert!(Instant::now() < deadline, "the trial did not end");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_start_that_does_not_count_changes_nothing() {
    let install = Install::updated("uncounted");
    let uncounted = Launch {
        counted: false,
        ..START
    };
    for starts in [1, MAX_BAD_STARTS] {
        install.set_tries(&counted(starts).unwrap());
        on_trial(install.start(uncounted));
        assert_eq!(install.tries(), counted(starts));
        assert_eq!(install.backup().as_deref(), Some("old"));
        assert_eq!(install.program(), "new");
    }
}

#[test]
fn a_count_that_is_not_ours_never_causes_a_rollback() {
    let install = Install::updated("not-ours");
    let texts = [
        String::new(),
        "2".to_string(),
        format!("{VERSION} "),
        format!("{VERSION} -1"),
        format!("{VERSION} 3"),
        format!("{VERSION} 2 2"),
        format!("{VERSION} 99999999999"),
        format!("{VERSION}\0 2"),
        "0.0.1 2".to_string(),
    ];
    for text in texts {
        install.set_tries(&text);
        on_trial(install.start(START));
        assert_eq!(install.tries(), counted(1), "{text:?}");
        assert_eq!(install.program(), "new");
    }

    fs::write(tries_path(&install.exe), [0xff, 0xfe, 0x00]).unwrap();
    on_trial(install.start(START));
    assert_eq!(install.tries(), counted(1));
}

#[test]
fn a_count_that_cannot_be_written_never_causes_a_rollback() {
    let install = Install::updated("unwritable");
    fs::create_dir(tries_path(&install.exe)).unwrap();
    for _ in 0..4 {
        on_trial(install.start(START));
        assert_eq!(install.program(), "new");
        assert_eq!(install.backup().as_deref(), Some("old"));
    }
}

#[cfg(windows)]
#[test]
fn the_new_version_stays_when_the_backup_cannot_be_put_back() {
    use std::os::windows::fs::OpenOptionsExt as _;

    let install = Install::updated("held");
    install.set_tries(&counted(MAX_BAD_STARTS).unwrap());
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(install::backup_path(&install.exe))
        .unwrap();
    on_trial(install.start(START));
    assert_eq!(install.program(), "new");
    assert_eq!(install.tries(), counted(MAX_BAD_STARTS));

    drop(held);
    assert!(matches!(install.start(START), Verdict::WentBack));
    assert_eq!(install.program(), "old");
}

#[test]
fn an_unusable_backup_is_not_a_trial() {
    let install = Install::updated("unusable");
    let backup = install::backup_path(&install.exe);
    install.set_tries(&counted(MAX_BAD_STARTS).unwrap());
    fs::write(&backup, "").unwrap();
    assert!(matches!(install.start(START), Verdict::Settled));
    assert_eq!(install.tries(), None);

    fs::remove_file(&backup).unwrap();
    fs::create_dir(&backup).unwrap();
    install.set_tries(&counted(MAX_BAD_STARTS).unwrap());
    assert!(matches!(install.start(START), Verdict::Settled));
    assert_eq!(install.program(), "new");
}

#[test]
fn the_first_start_after_an_install_ignores_an_older_count() {
    let install = Install::updated("installed");
    install.set_tries(&counted(MAX_BAD_STARTS).unwrap());
    let launch = Launch {
        just_installed: true,
        ..START
    };
    on_trial(install.start(launch));
    assert_eq!(install.tries(), counted(1));
    assert_eq!(install.program(), "new");
}

#[test]
fn an_update_installed_meanwhile_keeps_its_own_backup() {
    let install = Install::updated("newer");
    let trial = on_trial(install.start(START));
    let staged = install::stage(&install.dir, &install.exe, b"newest").unwrap();
    install::swap_in(&install.exe, staged).unwrap();

    trial.passed();
    assert_eq!(install.program(), "newest");
    assert_eq!(install.backup().as_deref(), Some("new"));
}
