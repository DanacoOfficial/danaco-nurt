// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/terminal_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (terminal_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use std::path::PathBuf;

/// A directory of its own for a test, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("nurt-setup-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        let _ = fs::create_dir_all(&path);
        Self(path)
    }

    fn user(&self) -> UserPaths {
        UserPaths {
            profile: self.0.clone(),
            appdata: self.0.join("AppData\\Roaming"),
            local_appdata: self.0.join("AppData\\Local"),
            documents: self.0.join("Documents"),
            desktop: self.0.join("Desktop"),
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, bytes);
}

fn settings_path(user: &UserPaths) -> PathBuf {
    user.local_appdata
        .join(r"Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json")
}

#[test]
fn fragment_is_written_below_the_directory() {
    let scratch = Scratch::new("fragment");
    let directory = scratch.0.join("Fragments").join("Danaco Nurt");
    assert!(
        write_fragment(
            &directory,
            Path::new(r"C:\n\bin\nurt.exe"),
            Path::new(r"C:\n\nurt.ico")
        )
        .is_ok()
    );
    let text = fs::read_to_string(directory.join(FRAGMENT_FILE)).unwrap_or_default();
    assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
    assert!(text.contains(PROFILE_GUID));
}

/// Writes the fragment to the folder named by `NURT_SETUP_FRAGMENT_DIR`, for the check by hand
/// on a machine with Windows Terminal: `NURT_SETUP_FRAGMENT_EXE` and `NURT_SETUP_FRAGMENT_ICON`
/// name the program and the icon.
#[test]
#[ignore = "writes into the folder of the fragments of the user"]
fn fragment_is_written_for_the_check_by_hand() {
    let variable = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .unwrap_or_default()
    };
    let directory = variable("NURT_SETUP_FRAGMENT_DIR");
    assert!(
        write_fragment(
            &directory,
            &variable("NURT_SETUP_FRAGMENT_EXE"),
            &variable("NURT_SETUP_FRAGMENT_ICON")
        )
        .is_ok()
    );
}

#[test]
fn default_profile_is_set_and_given_back() {
    let scratch = Scratch::new("default");
    let user = scratch.user();
    let path = settings_path(&user);
    let original = "\u{feff}{\r\n    // keep\r\n    \"defaultProfile\": \"{old}\",\r\n    \"profiles\": { \"list\": [ ], },\r\n}\r\n";
    write(&path, original.as_bytes());
    let records = set_default(&user).unwrap_or_default();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].previous.as_deref(), Some("{old}"));
    let text = fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(default_profile(&text).as_deref(), Some(PROFILE_GUID));
    assert!(set_default(&user).unwrap_or_default().is_empty());
    assert!(release_default(&records).is_ok());
    assert_eq!(fs::read_to_string(&path).unwrap_or_default(), original);
}

#[test]
fn missing_default_is_inserted_and_removed_again() {
    let scratch = Scratch::new("missing");
    let user = scratch.user();
    let path = settings_path(&user);
    let original = "{\n    \"profiles\": {}\n}\n";
    write(&path, original.as_bytes());
    let records = set_default(&user).unwrap_or_default();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].previous, None);
    assert!(release_default(&records).is_ok());
    assert_eq!(fs::read_to_string(&path).unwrap_or_default(), original);
}

#[test]
fn default_is_left_when_the_user_chose_another_profile() {
    let scratch = Scratch::new("chosen");
    let user = scratch.user();
    let path = settings_path(&user);
    write(&path, b"{ \"defaultProfile\": \"{old}\" }");
    let records = set_default(&user).unwrap_or_default();
    write(&path, b"{ \"defaultProfile\": \"{mine}\" }");
    assert!(release_default(&records).is_ok());
    assert_eq!(
        fs::read_to_string(&path).unwrap_or_default(),
        "{ \"defaultProfile\": \"{mine}\" }"
    );
}

#[test]
fn a_broken_settings_file_is_an_error_only_when_nothing_changed() {
    let scratch = Scratch::new("broken");
    let user = scratch.user();
    write(&settings_path(&user), b"[ not an object ]");
    assert!(set_default(&user).is_err());
    write(
        &user
            .local_appdata
            .join(r"Microsoft\Windows Terminal\settings.json"),
        b"{ }",
    );
    assert_eq!(set_default(&user).unwrap_or_default().len(), 1);
}

#[test]
fn only_policies_that_run_an_unsigned_profile_allow_the_completion() {
    for policy in ["RemoteSigned", "Unrestricted\r\n", "Bypass"] {
        assert!(policy_runs_profiles(policy), "{policy}");
    }
    for policy in ["Restricted", "AllSigned", "Undefined", ""] {
        assert!(!policy_runs_profiles(policy), "{policy}");
    }
}

#[test]
fn completion_is_added_to_both_profiles_and_removed_byte_for_byte() {
    let scratch = Scratch::new("completion");
    let user = scratch.user();
    let profiles = paths::powershell_profiles(&user);
    let utf8_bom = "\u{feff}Set-Alias ll ls\r\n# \u{105}\u{119}\r\n"
        .as_bytes()
        .to_vec();
    let ansi = b"Set-Alias ll ls\r\n# \xb1\xea no newline".to_vec();
    write(&profiles[0], &utf8_bom);
    write(&profiles[1], &ansi);
    let script = Path::new(r"C:\Users\user\Programs\Nurt\completions\_nurt.ps1");
    let records = add_completion_to(&profiles, script).unwrap_or_default();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.existed));
    assert!(
        fs::read(&profiles[0])
            .unwrap_or_default()
            .starts_with(&utf8_bom)
    );
    assert!(
        fs::read(&profiles[1])
            .unwrap_or_default()
            .starts_with(&ansi)
    );
    assert!(
        add_completion_to(&profiles, script)
            .unwrap_or_default()
            .is_empty()
    );
    assert!(remove_completion(&records).is_ok());
    assert_eq!(fs::read(&profiles[0]).unwrap_or_default(), utf8_bom);
    assert_eq!(fs::read(&profiles[1]).unwrap_or_default(), ansi);
}

#[test]
fn a_profile_created_by_the_setup_is_deleted_with_its_block() {
    let scratch = Scratch::new("created");
    let user = scratch.user();
    let script = Path::new(r"C:\n\completions\_nurt.ps1");
    let profiles = paths::powershell_profiles(&user);
    let records = add_completion_to(&profiles, script).unwrap_or_default();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| !record.existed));
    let created = fs::read(&records[0].path).unwrap_or_default();
    assert!(created.starts_with("\u{feff}".as_bytes()));
    assert!(remove_completion(&records).is_ok());
    assert!(
        records
            .iter()
            .all(|record| !Path::new(&record.path).exists())
    );
}

#[test]
fn a_profile_in_utf16_is_not_touched() {
    let scratch = Scratch::new("utf16");
    let user = scratch.user();
    let profiles = paths::powershell_profiles(&user);
    let utf16 = [0xFF, 0xFE, b'a', 0, b'\n', 0];
    write(&profiles[0], &utf16);
    let records = add_completion_to(&profiles, Path::new(r"C:\n\_nurt.ps1")).unwrap_or_default();
    assert_eq!(records.len(), 1);
    assert_eq!(fs::read(&profiles[0]).unwrap_or_default(), utf16);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
