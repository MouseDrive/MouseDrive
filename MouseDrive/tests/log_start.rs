//! Only the running program writes to the user's log; tests and other users of the library do not.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use mousedrive::log;

const TEST: &str = "the_log_is_silent_until_the_program_starts_it";
const MODE: &str = "MOUSEDRIVE_LOG_TEST";
const LINE: &str = "a line from the log test";

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs this test again as a child whose user folders all lie in `folder`.
fn child_writes(folder: &Path, mode: &str) -> bool {
    let folder = folder.join(mode);
    fs::create_dir_all(&folder).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST])
        .env(MODE, mode)
        .env("APPDATA", &folder)
        .env("XDG_CONFIG_HOME", &folder)
        .env("XDG_STATE_HOME", &folder)
        .output()
        .unwrap();
    assert!(output.status.success(), "{mode}: {output:?}");
    let app = if cfg!(windows) {
        "MouseDrive"
    } else {
        "mousedrive"
    };
    fs::read_to_string(folder.join(app).join("mousedrive.log"))
        .is_ok_and(|text| text.contains(LINE))
}

#[test]
fn the_log_is_silent_until_the_program_starts_it() {
    if let Ok(mode) = std::env::var(MODE) {
        if mode == "started" {
            log::start();
        }
        log::info(LINE);
        log::flush();
        return;
    }
    let name = format!("mousedrive-log-{}", std::process::id());
    let folder = Folder(std::env::temp_dir().join(name));

    assert!(!child_writes(&folder.0, "silent"));
    assert!(child_writes(&folder.0, "started"));
}
