// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules::tests::gallery
// Responsibility:   Tests of the address builders, the feed reader and the registration of the gallery cmdlets.
// Dependencies:     nurt_ps_modules, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

use std::path::{Path, PathBuf};

use nurt_ps_modules::gallery::{
    GALLERY_API, GalleryConfig, GalleryEntry, VersionLimits, VersionQuery, find_url, package_url,
    parse_feed, percent_encode, register_with, search_url, select_entry,
};
use nurt_ps_runtime::{CommandRegistry, Platform};

fn feed() -> Vec<GalleryEntry> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("gallery")
        .join("feed.xml");
    parse_feed(&std::fs::read_to_string(path).unwrap())
}

fn config() -> GalleryConfig {
    GalleryConfig {
        api_url: GALLERY_API.to_owned(),
        user_dir: Some(PathBuf::from("user")),
        shared_dir: PathBuf::from("shared"),
        temp_dir: PathBuf::from("temp"),
    }
}

#[test]
fn percent_encoding_keeps_unreserved_characters() {
    assert_eq!(percent_encode("Az09-._~"), "Az09-._~");
}

#[test]
fn percent_encoding_escapes_other_bytes() {
    assert_eq!(percent_encode("a b/c"), "a%20b%2Fc");
    assert_eq!(percent_encode("\u{105}"), "%C4%85");
}

#[test]
fn latest_version_address_filters_on_the_latest_flag() {
    assert_eq!(
        find_url(GALLERY_API, "Pester", &VersionQuery::Latest(false)),
        "https://www.powershellgallery.com/api/v2/Packages()?$filter=Id%20eq%20'Pester'%20and%20IsLatestVersion"
    );
}

#[test]
fn prerelease_address_filters_on_the_absolute_latest_flag() {
    assert!(
        find_url(GALLERY_API, "Pester", &VersionQuery::Latest(true))
            .ends_with("%20and%20IsAbsoluteLatestVersion")
    );
}

#[test]
fn exact_version_address_names_the_version() {
    assert_eq!(
        find_url(
            GALLERY_API,
            "Pester",
            &VersionQuery::Exact("5.5.0".to_owned())
        ),
        "https://www.powershellgallery.com/api/v2/Packages()?$filter=Id%20eq%20'Pester'%20and%20NormalizedVersion%20eq%20'5.5.0'"
    );
}

#[test]
fn all_versions_address_uses_the_id_function() {
    assert_eq!(
        find_url(GALLERY_API, "Pester", &VersionQuery::All),
        "https://www.powershellgallery.com/api/v2/FindPackagesById()?id='Pester'"
    );
}

#[test]
fn api_address_without_a_slash_is_completed() {
    assert_eq!(
        find_url("https://example.org/api/v2", "X", &VersionQuery::All),
        "https://example.org/api/v2/FindPackagesById()?id='X'"
    );
}

#[test]
fn search_address_carries_the_term_and_the_filter() {
    assert_eq!(
        search_url(GALLERY_API, "Az Storage", false),
        "https://www.powershellgallery.com/api/v2/Search()?searchTerm='Az%20Storage'&targetFramework=''&includePrerelease=false&$filter=IsLatestVersion"
    );
    assert!(
        search_url(GALLERY_API, "x", true)
            .ends_with("includePrerelease=true&$filter=IsAbsoluteLatestVersion")
    );
}

#[test]
fn package_address_names_module_and_version() {
    assert_eq!(
        package_url(GALLERY_API, "Pester", "5.5.0"),
        "https://www.powershellgallery.com/api/v2/package/Pester/5.5.0"
    );
}

#[test]
fn feed_yields_the_entries_in_order() {
    let entries = feed();
    let versions: Vec<&str> = entries.iter().map(|entry| entry.version.as_str()).collect();
    assert_eq!(versions, ["2.1.0", "3.0.0-beta1", "1.0.0", "0.9"]);
    assert_eq!(entries[3].name, "Other");
}

#[test]
fn feed_decodes_entities_and_reads_authors() {
    let entries = feed();
    assert_eq!(entries[0].description, "Sample & test module");
    assert_eq!(entries[0].author, "Sample Team");
}

#[test]
fn feed_reads_an_empty_element_as_empty_text() {
    assert_eq!(feed()[2].description, "");
}

#[test]
fn feed_marks_prerelease_versions() {
    let entries = feed();
    assert!(!entries[0].is_prerelease);
    assert!(entries[1].is_prerelease);
}

#[test]
fn feed_without_entries_is_empty() {
    assert!(parse_feed("<feed><title>none</title></feed>").is_empty());
    assert!(parse_feed("").is_empty());
}

#[test]
fn entry_core_version_drops_the_prerelease_suffix() {
    let entries = feed();
    assert_eq!(
        entries[1].core_version(),
        nurt_ps_modules::ModuleVersion::parse("3.0.0")
    );
}

#[test]
fn selection_skips_prerelease_versions_by_default() {
    let entries = feed();
    let chosen = select_entry(&entries, &VersionLimits::default()).unwrap();
    assert_eq!(chosen.version, "2.1.0");
}

#[test]
fn selection_can_admit_prerelease_versions() {
    let entries = feed();
    let limits = VersionLimits {
        allow_prerelease: true,
        ..VersionLimits::default()
    };
    assert_eq!(
        select_entry(&entries, &limits).unwrap().version,
        "3.0.0-beta1"
    );
}

#[test]
fn selection_honours_a_required_version() {
    let entries = feed();
    let limits = VersionLimits {
        required: Some("1.0.0".to_owned()),
        ..VersionLimits::default()
    };
    assert_eq!(select_entry(&entries, &limits).unwrap().version, "1.0.0");
}

#[test]
fn selection_honours_a_prerelease_required_version() {
    let entries = feed();
    let limits = VersionLimits {
        required: Some("3.0.0-beta1".to_owned()),
        ..VersionLimits::default()
    };
    assert_eq!(
        select_entry(&entries, &limits).unwrap().version,
        "3.0.0-beta1"
    );
}

#[test]
fn selection_honours_maximum_and_minimum_versions() {
    let entries = feed();
    let below = VersionLimits {
        maximum: Some("2.0.0".to_owned()),
        ..VersionLimits::default()
    };
    assert_eq!(select_entry(&entries, &below).unwrap().version, "1.0.0");
    let above = VersionLimits {
        minimum: Some("5.0".to_owned()),
        ..VersionLimits::default()
    };
    assert!(select_entry(&entries, &above).is_none());
}

#[test]
fn limits_choose_the_query() {
    let none = VersionLimits::default();
    assert_eq!(none.query(false), VersionQuery::Latest(false));
    assert_eq!(none.query(true), VersionQuery::All);
    let required = VersionLimits {
        required: Some("1.0".to_owned()),
        ..VersionLimits::default()
    };
    assert_eq!(required.query(true), VersionQuery::Exact("1.0".to_owned()));
    let bounded = VersionLimits {
        maximum: Some("2.0".to_owned()),
        ..VersionLimits::default()
    };
    assert_eq!(bounded.query(false), VersionQuery::All);
}

#[test]
fn registration_adds_the_three_cmdlets() {
    let mut registry = CommandRegistry::new();
    register_with(&mut registry, Platform::Linux, config());
    assert_eq!(registry.len(), 3);
    for name in ["Find-Module", "install-module", "SAVE-MODULE"] {
        assert!(registry.get(name).is_some(), "{name}");
    }
}

#[test]
fn install_and_save_support_should_process_and_find_does_not() {
    let mut registry = CommandRegistry::new();
    register_with(&mut registry, Platform::Linux, config());
    let flag = |name: &str| registry.get(name).unwrap().info().supports_should_process;
    assert!(flag("Install-Module"));
    assert!(flag("Save-Module"));
    assert!(!flag("Find-Module"));
}

#[test]
fn save_module_requires_a_path_and_install_module_a_scope_set() {
    let mut registry = CommandRegistry::new();
    register_with(&mut registry, Platform::Windows, config());
    let save = registry.get("Save-Module").unwrap();
    let path = save
        .info()
        .parameters
        .iter()
        .find(|parameter| parameter.name == "Path")
        .unwrap();
    assert!(path.mandatory);
    let install = registry.get("Install-Module").unwrap();
    let scope = install
        .info()
        .parameters
        .iter()
        .find(|parameter| parameter.name == "Scope")
        .unwrap();
    assert_eq!(scope.validate_set, ["CurrentUser", "AllUsers"]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
