//! Options that open no window leave a new version on trial as it is.
#![cfg(feature = "updater")]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn options_without_a_window_do_not_count_as_a_start() {
    let name = format!("mousedrive-options-{}", std::process::id());
    let folder = Folder(std::env::temp_dir().join(name));
    fs::create_dir_all(&folder.0).unwrap();
    let file = |suffix: &str| {
        let name = format!("mousedrive{}{suffix}", std::env::consts::EXE_SUFFIX);
        folder.0.join(name)
    };
    let (exe, backup, tries) = (file(""), file(".old"), file(".old.tries"));
    let two_starts = format!("{} 2\n", env!("CARGO_PKG_VERSION"));
    fs::copy(env!("CARGO_BIN_EXE_mousedrive"), &exe).unwrap();
    fs::write(folder.0.join("mousedrive.portable"), "").unwrap();
    fs::write(&backup, "old").unwrap();
    fs::write(&tries, &two_starts).unwrap();
    let size = fs::metadata(&exe).unwrap().len();

    for option in ["--version", "--help", "--list-devices"] {
        let output = Command::new(&exe).arg(option).output().unwrap();
        assert!(output.status.success(), "{option}: {output:?}");
        assert_eq!(fs::metadata(&exe).unwrap().len(), size, "{option}");
        assert_eq!(fs::read_to_string(&backup).unwrap(), "old", "{option}");
        assert_eq!(fs::read_to_string(&tries).unwrap(), two_starts, "{option}");
    }
}
