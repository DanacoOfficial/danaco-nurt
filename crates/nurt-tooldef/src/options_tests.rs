// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-tooldef/src/options_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (options_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn core_selection_uses_the_core_text_only() {
    let options = RenderOptions::new("  Core.  ").with_group_description("git", "Git.");
    assert_eq!(options.description(), Ok("Core.".to_owned()));
    assert_eq!(options.groups(), &GroupSelection::Core);
    assert_eq!(options.language(), Language::En);
    assert_eq!(options.catalog_version(), None);
}

#[test]
fn all_selection_joins_groups_in_name_order() {
    let options = RenderOptions::new("Core.")
        .with_group_description("text", "Text.")
        .with_group_description("archive", "Archives.")
        .with_group_description(CORE_GROUP, "Ignored.")
        .with_groups(GroupSelection::All);
    assert_eq!(
        options.description(),
        Ok("Core.\n\nArchives.\n\nText.".to_owned())
    );
}

#[test]
fn listed_selection_keeps_order_and_skips_duplicates_and_core() {
    let options = RenderOptions::new("Core.")
        .with_group_description("text", "Text.")
        .with_group_description("git", "Git.")
        .with_groups(GroupSelection::Only(vec![
            "text".into(),
            CORE_GROUP.into(),
            "git".into(),
            "text".into(),
        ]));
    assert_eq!(
        options.description(),
        Ok("Core.\n\nText.\n\nGit.".to_owned())
    );
}

#[test]
fn rejects_a_description_longer_than_the_limit_of_the_platform() {
    let options = RenderOptions::new("Core.")
        .with_group_description("git", "Git.")
        .with_groups(GroupSelection::All);
    assert_eq!(options.description(), Ok("Core.\n\nGit.".to_owned()));
    let limited = options.clone().with_max_description_chars(11);
    assert_eq!(limited.description(), Ok("Core.\n\nGit.".to_owned()));
    assert_eq!(
        options.with_max_description_chars(10).description(),
        Err(ToolDefError::DescriptionTooLong {
            chars: 11,
            limit: 10
        })
    );
    let wide = RenderOptions::new("żółć").with_max_description_chars(4);
    assert_eq!(wide.description(), Ok("żółć".to_owned()));
}

#[test]
fn rejects_blank_core_description() {
    assert_eq!(
        RenderOptions::new(" \n").description(),
        Err(ToolDefError::EmptyDescription)
    );
}

#[test]
fn rejects_listed_group_without_description() {
    let options = RenderOptions::new("Core.")
        .with_group_description("git", "  ")
        .with_groups(GroupSelection::Only(vec!["git".into()]));
    assert_eq!(
        options.description(),
        Err(ToolDefError::MissingGroupDescription {
            group: "git".into()
        })
    );
}

#[test]
fn rejects_invalid_listed_group_name() {
    let options = RenderOptions::new("Core.").with_groups(GroupSelection::Only(vec!["Git".into()]));
    assert_eq!(
        options.description(),
        Err(ToolDefError::InvalidGroupName { name: "Git".into() })
    );
}

#[test]
fn group_names_take_lower_case_letters_digits_and_hyphens_only() {
    let accepted = RenderOptions::new("Core.")
        .with_group_description("web-2", "Web.")
        .with_groups(GroupSelection::Only(vec!["web-2".into()]));
    assert_eq!(accepted.description(), Ok("Core.\n\nWeb.".to_owned()));
    for name in ["web_2", "wéb", "web 2", ""] {
        let options =
            RenderOptions::new("Core.").with_groups(GroupSelection::Only(vec![name.to_owned()]));
        assert_eq!(
            options.description(),
            Err(ToolDefError::InvalidGroupName {
                name: name.to_owned()
            }),
            "name {name:?}"
        );
    }
}

#[test]
fn rejects_blank_catalog_version() {
    let options = RenderOptions::new("Core.").with_catalog_version(" ");
    assert_eq!(
        options.description(),
        Err(ToolDefError::EmptyCatalogVersion)
    );
}

#[test]
fn parses_group_selection_text() {
    assert_eq!("core".parse(), Ok(GroupSelection::Core));
    assert_eq!("core, core".parse(), Ok(GroupSelection::Core));
    assert_eq!(
        "git, text,git".parse(),
        Ok(GroupSelection::Only(vec!["git".into(), "text".into()]))
    );
    assert_eq!("git, all".parse(), Ok(GroupSelection::All));
    assert_eq!("all,git".parse(), Ok(GroupSelection::All));
    assert_eq!(
        "git,,text".parse::<GroupSelection>(),
        Err(ToolDefError::InvalidGroupName {
            name: String::new()
        })
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
