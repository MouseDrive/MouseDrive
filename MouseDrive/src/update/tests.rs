use std::io::{Cursor, Write as _};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;

const WINDOWS_ZIP: &str = "-windows-x64.zip";

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn parse_version_accepts_three_numbers_with_an_optional_prefix() {
    assert_eq!(parse_version("v0.5.0"), Some((0, 5, 0)));
    assert_eq!(parse_version("0.4.0"), Some((0, 4, 0)));
    assert_eq!(parse_version("  v1.2.3 "), Some((1, 2, 3)));
    assert_eq!(parse_version("10.20.30"), Some((10, 20, 30)));
}

#[test]
fn parse_version_rejects_anything_else() {
    for text in ["abc", "1.2", "1.2.3.4", "", "v1.x.0"] {
        assert_eq!(parse_version(text), None, "{text:?}");
    }
}

#[test]
fn versions_are_ordered_by_number_not_by_text() {
    assert!(parse_version("0.10.0") > parse_version("0.9.9"));
    assert!(parse_version("v0.5.0") > parse_version("0.4.9"));
    assert!(parse_version("1.0.0") > parse_version("0.99.99"));
    assert_eq!(parse_version("v0.4.0"), parse_version("0.4.0"));
}

#[test]
fn release_json_with_assets_is_auto_installable() {
    let body = r#"{
        "tag_name": "v0.5.0",
        "html_url": "https://example.test/releases/tag/v0.5.0",
        "assets": [
            {"name": "MouseDrive-v0.5.0-windows-x64.zip",
             "browser_download_url": "https://example.test/dl/windows.zip"},
            {"name": "SHA256SUMS.txt",
             "browser_download_url": "https://example.test/dl/SHA256SUMS.txt"}
        ]
    }"#;
    let info = parse_release_json(body, WINDOWS_ZIP).unwrap();
    assert_eq!(info.version, "v0.5.0");
    assert!(info.html_url.ends_with("/v0.5.0"));
    assert_eq!(info.zip_name, "MouseDrive-v0.5.0-windows-x64.zip");
    assert_eq!(
        info.zip_url.as_deref(),
        Some("https://example.test/dl/windows.zip")
    );
    assert!(info.auto_installable());

    // The same release has no package for another platform.
    let other = parse_release_json(body, "-linux-x64.zip").unwrap();
    assert!(!other.auto_installable());
}

#[test]
fn release_json_with_an_unknown_asset_name_is_not_auto_installable() {
    let body = r#"{
        "tag_name": "v0.4.0",
        "html_url": "https://example.test/releases/tag/v0.4.0",
        "assets": [{"name": "release.zip",
                    "browser_download_url": "https://example.test/release.zip"}]
    }"#;
    let info = parse_release_json(body, WINDOWS_ZIP).unwrap();
    assert!(!info.auto_installable());
}

#[test]
fn malformed_release_json_is_rejected() {
    for body in ["not json", "{}", r#"{"tag_name": 5}"#] {
        assert_eq!(parse_release_json(body, WINDOWS_ZIP), None, "{body}");
    }
}

#[test]
fn sha256_known_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn sha256sums_are_matched_by_file_name() {
    // The second entry uses the binary-mode marker and an uppercase hash.
    let text = "abc123  MouseDrive-v0.5.0-windows-x64.zip\r\nDEF456  *other.zip\n";
    let find = |name| parse_sha256sums(text, name);
    assert_eq!(
        find("MouseDrive-v0.5.0-windows-x64.zip").as_deref(),
        Some("abc123")
    );
    assert_eq!(find("other.zip").as_deref(), Some("def456"));
    assert_eq!(find("missing.zip"), None);
    assert_eq!(parse_sha256sums("", "x.zip"), None);
}

#[test]
fn extract_exe_finds_the_program_in_the_archive() {
    let exe = format!("mousedrive{EXE_SUFFIX}");
    let bytes = archive(&[("README.md", b"readme"), (&exe, b"FAKE_EXE_BYTES")]);
    assert_eq!(extract_exe(&bytes).unwrap(), b"FAKE_EXE_BYTES");
}

#[test]
fn extract_exe_rejects_path_traversal_and_invalid_archives() {
    let outside = format!("../mousedrive{EXE_SUFFIX}");
    let bytes = archive(&[(&outside, b"EVIL")]);
    assert!(matches!(extract_exe(&bytes), Err(UpdateError::Archive(_))));
    assert!(matches!(
        extract_exe(b"not a zip"),
        Err(UpdateError::Archive(_))
    ));
}

fn release(version: &str, installable: bool) -> ReleaseInfo {
    let url = |name: &str| installable.then(|| format!("https://example.test/{name}"));
    ReleaseInfo {
        version: version.to_string(),
        html_url: format!("https://example.test/{version}"),
        zip_url: url("windows.zip"),
        sums_url: url(SUMS_NAME),
        zip_name: "windows.zip".to_string(),
    }
}

#[test]
fn only_a_valid_higher_version_is_newer() {
    assert!(is_newer("v999.0.0"));
    for version in ["", "v0.0.1", "999", "newest", env!("CARGO_PKG_VERSION")] {
        assert!(!is_newer(version), "{version:?}");
    }
}

#[test]
fn an_install_uses_the_release_it_has_just_read() {
    let latest = release("v999.0.1", true);
    let mut installed = None;
    let status = install_latest(Ok(UpdateStatus::Available(latest.clone())), |info| {
        installed = Some(info.clone());
        Ok(())
    });
    assert_eq!(status, UpdateStatus::ReadyToRestart);
    assert_eq!(installed, Some(latest));
}

#[test]
fn nothing_is_installed_without_a_newer_release_for_this_system() {
    let no_build = UpdateStatus::Available(release("v999.0.1", false));
    for latest in [UpdateStatus::UpToDate, no_build] {
        let status = install_latest(Ok(latest.clone()), |_| panic!("installed"));
        assert_eq!(status, latest);
    }

    let offline = UpdateError::Network {
        url: String::new(),
        detail: String::new(),
    };
    let status = install_latest(Err(offline), |_| panic!("installed"));
    let expected = UpdateStatus::UpdateFailed {
        page: RELEASES_PAGE.to_string(),
        reason: FailReason::Network,
    };
    assert_eq!(status, expected);
}

#[test]
fn a_failed_install_links_to_the_release_it_tried() {
    let latest = UpdateStatus::Available(release("v999.0.1", true));
    let status = install_latest(Ok(latest), |_| Err(UpdateError::Closed));
    let expected = UpdateStatus::UpdateFailed {
        page: "https://example.test/v999.0.1".to_string(),
        reason: FailReason::Other,
    };
    assert_eq!(status, expected);
}

#[test]
fn a_late_check_does_not_replace_the_state_of_an_install() {
    let status = Mutex::new(UpdateStatus::Checking);
    finish(&status, &UpdateStatus::Checking, UpdateStatus::UpToDate);
    assert_eq!(*status.lock().unwrap(), UpdateStatus::UpToDate);

    *status.lock().unwrap() = UpdateStatus::Updating;
    finish(&status, &UpdateStatus::Checking, UpdateStatus::Failed);
    assert_eq!(*status.lock().unwrap(), UpdateStatus::Updating);
}
