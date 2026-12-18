// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/tests/payload.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (payload).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn destinations_follow_the_layout() {
    let layout = Layout::of(Path::new("C:\\N\\bin"), true);
    assert_eq!(
        destination("nurt.exe", &layout, false),
        Some(PathBuf::from("C:\\N\\bin\\nurt.exe"))
    );
    assert_eq!(
        destination("doc/index.html", &layout, false),
        Some(PathBuf::from("C:\\N\\doc\\index.html"))
    );
    assert_eq!(
        destination("README.md", &layout, false),
        Some(PathBuf::from("C:\\N\\README.md"))
    );
    assert_eq!(
        destination("THIRD-PARTY-NOTICES", &layout, false),
        Some(PathBuf::from("C:\\N\\THIRD-PARTY-NOTICES"))
    );
    assert_eq!(
        destination("branding/svg/mark.svg", &layout, false),
        Some(PathBuf::from("C:\\N\\branding\\svg\\mark.svg"))
    );
    assert_eq!(
        destination("completions/_nurt.ps1", &layout, false),
        Some(PathBuf::from("C:\\N\\doc\\completions\\_nurt.ps1"))
    );
    let bare = Layout::of(Path::new("C:\\Tools\\Nurt"), true);
    assert_eq!(destination("README.md", &bare, false), None);
    assert_eq!(destination("branding/svg/mark.svg", &bare, false), None);
    assert_eq!(
        destination("THIRD-PARTY-NOTICES", &bare, false),
        Some(PathBuf::from("C:\\Tools\\Nurt\\THIRD-PARTY-NOTICES"))
    );
    assert_eq!(
        destination("LICENSE", &bare, false),
        Some(PathBuf::from("C:\\Tools\\Nurt\\LICENSE"))
    );
    assert_eq!(destination("completions/_nurt.ps1", &bare, false), None);
    assert_eq!(
        destination("completions/_nurt.ps1", &bare, true),
        Some(PathBuf::from("C:\\Tools\\Nurt\\completions\\_nurt.ps1"))
    );
    assert_eq!(destination("completions/nurt.bash", &bare, true), None);
}

#[test]
fn the_documentation_follows_the_archive_as_install_ps1_places_it() {
    let layout = Layout::of(Path::new("D:\\Nurt\\bin"), true);
    let place = |name: &str| destination(name, &layout, false);
    assert_eq!(
        place("doc/spec/trash.html"),
        Some(PathBuf::from("D:\\Nurt\\doc\\spec\\trash.html"))
    );
    assert_eq!(
        place("CHANGELOG.md"),
        Some(PathBuf::from("D:\\Nurt\\CHANGELOG.md"))
    );
    assert_eq!(place("NOTICE"), Some(PathBuf::from("D:\\Nurt\\NOTICE")));
    assert_eq!(
        place("completions/nurt.bash"),
        Some(PathBuf::from("D:\\Nurt\\doc\\completions\\nurt.bash"))
    );
    assert_eq!(
        place("NURT.EXE"),
        Some(PathBuf::from("D:\\Nurt\\bin\\nurt.exe"))
    );
}

#[test]
fn a_folder_not_named_bin_takes_the_program_and_the_notices_only() {
    let layout = Layout::of(Path::new("D:\\Tools"), true);
    assert!(!layout.docs);
    assert_eq!(
        destination("nurt.exe", &layout, false),
        Some(PathBuf::from("D:\\Tools\\nurt.exe"))
    );
    assert_eq!(destination("doc/index.html", &layout, true), None);
    assert_eq!(destination("CHANGELOG.md", &layout, true), None);
    assert_eq!(
        destination("NOTICE", &layout, false),
        Some(PathBuf::from("D:\\Tools\\NOTICE"))
    );
}

#[test]
fn the_documentation_can_be_left_out_and_the_product_texts_stay() {
    let layout = Layout::of(Path::new("D:\\Nurt\\bin"), false);
    assert_eq!(
        destination("nurt.exe", &layout, false),
        Some(PathBuf::from("D:\\Nurt\\bin\\nurt.exe"))
    );
    assert_eq!(destination("doc/index.html", &layout, false), None);
    for text in [
        "README.md",
        "CHANGELOG.md",
        "SECURITY.md",
        "THIRD-PARTY-NOTICES",
    ] {
        assert_eq!(
            destination(text, &layout, false),
            Some(PathBuf::from(format!("D:\\Nurt\\{text}")))
        );
    }
    assert_eq!(
        destination("LICENSE", &layout, false),
        Some(PathBuf::from("D:\\Nurt\\LICENSE"))
    );
}

#[test]
fn sums_are_lowercase_hexadecimal() {
    assert_eq!(
        sha256_of(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let path = std::env::temp_dir().join(format!("nurt-sum-{}.bin", std::process::id()));
    fs::write(&path, b"abc").unwrap_or_default();
    assert_eq!(sha256_of_file(&path).ok(), Some(sha256_of(b"abc")));
    let _ = fs::remove_file(&path);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
