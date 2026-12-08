// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-programs/src/sources/desktop_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (desktop_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

const ENTRY: &str = "[Desktop Entry]\nType=Application\nName=Image Viewer\nName[pl]=Przegl\u{105}darka obraz\u{f3}w\nComment=View images\nComment[pl_PL]=Przegl\u{105}danie obraz\u{f3}w\nExec=env GDK_BACKEND=x11 \"/usr/bin/eog viewer\" %U\nCategories=Graphics;Viewer;\nKeywords=picture;photo;\n\n[Desktop Action new]\nName=Other\n";

#[test]
fn desktop_categories_map() {
    let entry = DesktopEntry::parse(ENTRY);
    let program = program_of(
        &entry,
        "org.example.Viewer",
        Path::new("/a.desktop"),
        &SourceId::new("desktop"),
    )
    .unwrap();
    assert_eq!(program.name, "eog viewer");
    assert_eq!(program.path.as_deref(), Some("/usr/bin/eog viewer"));
    assert_eq!(
        program
            .app_name
            .as_ref()
            .unwrap()
            .pick(&["pl".to_owned()])
            .0,
        "Przegl\u{105}darka obraz\u{f3}w"
    );
    assert_eq!(
        program.summary.as_ref().unwrap().pick(&["pl".to_owned()]).0,
        "Przegl\u{105}danie obraz\u{f3}w"
    );
    assert_eq!(program.tags, vec!["picture", "photo"]);
    let classified =
        crate::taxonomy::Taxonomy::builtin().classify(&program.name, &program.category_hints);
    assert_eq!(classified.id, "images");
}

#[test]
fn hidden_and_non_applications_are_skipped() {
    let id = SourceId::new("desktop");
    for text in [
        "[Desktop Entry]\nType=Application\nName=A\nNoDisplay=true\n",
        "[Desktop Entry]\nType=Application\nName=A\nHidden=true\n",
        "[Desktop Entry]\nType=Link\nName=A\n",
    ] {
        assert!(program_of(&DesktopEntry::parse(text), "a", Path::new("/a"), &id).is_none());
    }
}

#[test]
fn exec_parsing() {
    assert_eq!(exec_command("foo --bar %f").as_deref(), Some("foo"));
    assert_eq!(exec_command("env -u X A=1 prog").as_deref(), Some("prog"));
    assert_eq!(exec_command("%U"), None);
    assert_eq!(
        exec_command("/usr/bin/env A=1 prog %u").as_deref(),
        Some("prog")
    );
    assert_eq!(
        exec_command("/usr/bin/environment-tool").as_deref(),
        Some("/usr/bin/environment-tool")
    );
    assert_eq!(unescape("a\\sb\\\\c"), "a b\\c");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
