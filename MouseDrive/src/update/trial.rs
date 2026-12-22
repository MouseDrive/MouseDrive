#![deny(unsafe_code)]

//! A new version is on trial while the program it replaced still lies next to it as `.old`.
//! Closing normally once or running for five minutes ends the trial. After two starts in a row
//! that did neither, the next start puts the previous program back.

#[cfg(test)]
mod tests;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mousedrive::{fsutil, log};

use super::install;

const TRIES_SUFFIX: &str = ".tries";
const MAX_BAD_STARTS: u32 = 2;
const TRIAL_TIME: Duration = Duration::from_secs(5 * 60);
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug)]
pub struct Launch {
    /// This is a start of its own and no other copy is running.
    pub counted: bool,
    pub just_installed: bool,
    pub rolled_back: bool,
}

#[derive(Debug)]
pub enum Verdict {
    Settled,
    OnTrial(Trial),
    /// The previous program is back in place and has to be started.
    WentBack,
}

#[derive(Debug)]
pub struct Trial {
    exe: PathBuf,
    generation: u64,
}

pub fn begin(exe: &Path, launch: Launch) -> Verdict {
    begin_within(exe, launch, TRIAL_TIME)
}

fn begin_within(exe: &Path, launch: Launch, time: Duration) -> Verdict {
    if !install::has_backup(exe) {
        forget_tries(exe);
        return Verdict::Settled;
    }
    if launch.rolled_back {
        return Verdict::Settled;
    }
    if launch.counted && went_back(exe, launch.just_installed) {
        return Verdict::WentBack;
    }
    let trial = Trial {
        exe: exe.to_path_buf(),
        generation: install::backup_generation(),
    };
    trial.pass_after(time);
    Verdict::OnTrial(trial)
}

impl Trial {
    pub fn passed(&self) {
        if install::forget_backup(&self.exe, self.generation) {
            forget_tries(&self.exe);
        }
    }

    fn pass_after(&self, time: Duration) {
        let trial = Self {
            exe: self.exe.clone(),
            generation: self.generation,
        };
        let spawned = std::thread::Builder::new()
            .name("update-trial".into())
            .spawn(move || {
                std::thread::sleep(time);
                trial.passed();
            });
        if let Err(e) = spawned {
            log::warn(&format!("yeni sürümü izleme thread'i başlatılamadı: {e}"));
        }
    }
}

/// Counts this start, or puts the previous program back when too many went wrong.
fn went_back(exe: &Path, just_installed: bool) -> bool {
    let bad_starts = if just_installed { 0 } else { read_tries(exe) };
    if bad_starts < MAX_BAD_STARTS {
        write_tries(exe, bad_starts + 1);
        return false;
    }
    log::error(&format!(
        "v{VERSION} üst üste {bad_starts} açılışta düzgün çalışmadı; önceki sürüme dönülüyor"
    ));
    match install::swap_back(exe) {
        Ok(()) => {
            forget_tries(exe);
            true
        }
        Err(e) => {
            log::error(&format!(
                "önceki sürüm geri konamadı ({}), v{VERSION} açılıyor: {e}",
                install::backup_path(exe).display()
            ));
            false
        }
    }
}

fn tries_path(exe: &Path) -> PathBuf {
    let mut name = install::backup_path(exe).into_os_string();
    name.push(TRIES_SUFFIX);
    PathBuf::from(name)
}

fn read_tries(exe: &Path) -> u32 {
    fs::read_to_string(tries_path(exe))
        .ok()
        .and_then(|text| parse_tries(&text))
        .unwrap_or(0)
}

/// Accepts only what this version writes, so a damaged file never causes a rollback.
fn parse_tries(text: &str) -> Option<u32> {
    let (version, count) = text.trim_end().split_once(' ')?;
    let count = count.parse().ok()?;
    (version == VERSION && count <= MAX_BAD_STARTS).then_some(count)
}

fn write_tries(exe: &Path, count: u32) {
    let path = tries_path(exe);
    match fsutil::write_atomic(&path, format!("{VERSION} {count}\n").as_bytes()) {
        Ok(()) => log::info(&format!(
            "v{VERSION} deneniyor (açılış {count}/{MAX_BAD_STARTS}); önceki sürüm saklanıyor"
        )),
        Err(e) => log::warn(&format!(
            "yeni sürümün açılış sayısı yazılamadı ({}): {e}",
            path.display()
        )),
    }
}

fn forget_tries(exe: &Path) {
    let path = tries_path(exe);
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => log::warn(&format!(
            "yeni sürümün açılış sayısı silinemedi ({}): {e}",
            path.display()
        )),
    }
}
