// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules::tests::loader
// Responsibility:   Tests of the module loader, the manifest reader and the #requires reader.
// Dependencies:     nurt_ps_modules, nurt_ps_runtime, tempfile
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

use std::fs;
use std::path::{Path, PathBuf};

use nurt_ps_modules::manifest::{Manifest, ManifestValue, is_guid, parse_manifest_data};
use nurt_ps_modules::requires::parse_requires;
use nurt_ps_modules::version::ModuleVersion;
use nurt_ps_modules::wildcard::{has_wildcards, wildcard_match};
use nurt_ps_modules::{ModuleLoaderImpl, ModuleLoaderOptions};
use nurt_ps_runtime::module::{ModuleInfo, ModuleLoader, ModulePlan, ModuleSpec, ModuleType};
use nurt_ps_runtime::{Platform, RuntimeError, Value};

const ALPHA_GUID: &str = "11111111-1111-1111-1111-111111111111";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

fn modules() -> PathBuf {
    fixtures().join("modules")
}

fn modules2() -> PathBuf {
    fixtures().join("modules2")
}

fn loader() -> ModuleLoaderImpl {
    ModuleLoaderImpl::with_options(ModuleLoaderOptions::for_platform(
        Platform::current(),
        Some(std::env::temp_dir().join("nurt-ps-modules-home")),
        std::env::temp_dir().join("nurt-ps-modules-pshome"),
    ))
}

fn path_of(dirs: &[PathBuf]) -> String {
    dirs.iter()
        .map(|dir| dir.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(&loader().separator().to_string())
}

fn spec(name: &str) -> ModuleSpec {
    ModuleSpec {
        name: name.to_owned(),
        ..ModuleSpec::default()
    }
}

fn plan_spec(spec: &ModuleSpec) -> Result<ModulePlan, RuntimeError> {
    loader().plan(spec, &path_of(&[modules()]), &fixtures())
}

fn plan(name: &str) -> Result<ModulePlan, RuntimeError> {
    plan_spec(&spec(name))
}

fn names(infos: &[ModuleInfo]) -> Vec<&str> {
    infos.iter().map(|info| info.name.as_str()).collect()
}

fn versions(infos: &[ModuleInfo]) -> Vec<&str> {
    infos.iter().map(|info| info.version.as_str()).collect()
}

fn write_file(dir: &Path, relative: &str, text: &str) {
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn version(text: &str) -> ModuleVersion {
    ModuleVersion::parse(text).unwrap()
}

// ---- versions ----

#[test]
fn version_accepts_two_to_four_components() {
    for text in ["1.0", "1.2.3", "1.2.3.4", " 7.5 "] {
        assert!(ModuleVersion::parse(text).is_some(), "{text}");
    }
}

#[test]
fn version_rejects_other_text() {
    for text in ["1", "1.2.3.4.5", "a.b", "1..2", "", "1.-2", "1.2-beta"] {
        assert!(ModuleVersion::parse(text).is_none(), "{text}");
    }
}

#[test]
fn version_with_fewer_components_is_lower() {
    assert!(version("1.0") < version("1.0.0"));
    assert!(version("1.0.0") < version("1.0.0.0"));
}

#[test]
fn version_orders_numerically() {
    assert!(version("1.10") > version("1.9"));
    assert!(version("2.0.0") > version("1.99.99"));
}

#[test]
fn version_displays_as_written() {
    assert_eq!(version("1.2.3").to_string(), "1.2.3");
    assert_eq!(version("7.5").to_string(), "7.5");
    assert_eq!(version("1.2.3.4").component_count(), 4);
}

#[test]
fn lenient_version_accepts_a_single_component() {
    assert_eq!(
        ModuleVersion::parse_lenient("7"),
        ModuleVersion::parse("7.0")
    );
    assert!(ModuleVersion::parse_lenient("x").is_none());
}

// ---- wildcards ----

#[test]
fn star_matches_any_run() {
    assert!(wildcard_match("Get-*", "Get-Alpha"));
    assert!(wildcard_match("*Alpha", "Get-Alpha"));
    assert!(wildcard_match("G*-*a", "Get-Alpha"));
    assert!(wildcard_match("*", ""));
    assert!(!wildcard_match("Get-*", "Set-Alpha"));
}

#[test]
fn question_mark_matches_one_character() {
    assert!(wildcard_match("Alph?", "Alpha"));
    assert!(!wildcard_match("Alph?", "Alph"));
    assert!(!wildcard_match("Alph?", "Alphas"));
}

#[test]
fn wildcard_ignores_case() {
    assert!(wildcard_match("GET-alpha", "get-ALPHA"));
}

#[test]
fn bracket_set_matches_range_and_list() {
    assert!(wildcard_match("v[0-9]", "v7"));
    assert!(!wildcard_match("v[0-9]", "vx"));
    assert!(wildcard_match("[abc]at", "bat"));
    assert!(!wildcard_match("[abc]at", "dat"));
}

#[test]
fn literal_pattern_needs_equality() {
    assert!(!has_wildcards("Get-Alpha"));
    assert!(wildcard_match("Get-Alpha", "get-alpha"));
    assert!(!wildcard_match("Get-Alpha", "Get-Alpha2"));
    assert!(has_wildcards("Get-*"));
}

// ---- manifest data ----

#[test]
fn data_reads_strings_arrays_and_numbers() {
    let data = parse_manifest_data("@{ A = 'x'; B = @('a','b'); C = 3 }").unwrap();
    assert_eq!(data.get("a").and_then(ManifestValue::as_str), Some("x"));
    assert_eq!(
        data.get("B"),
        Some(&ManifestValue::Array(vec![
            ManifestValue::String("a".to_owned()),
            ManifestValue::String("b".to_owned()),
        ]))
    );
    assert_eq!(data.get("C"), Some(&ManifestValue::Number("3".to_owned())));
}

#[test]
fn data_skips_comments() {
    let text = "# lead\n@{\n  A = 'x' # trailing\n  <# block\n  comment #>\n  B = 'y'\n}\n";
    let data = parse_manifest_data(text).unwrap();
    assert_eq!(data.get("B").and_then(ManifestValue::as_str), Some("y"));
}

#[test]
fn data_reads_here_strings() {
    let text = "@{\n  Notes = @'\nline one\nline two\n'@\n  A = 1\n}";
    let data = parse_manifest_data(text).unwrap();
    assert_eq!(
        data.get("Notes").and_then(ManifestValue::as_str),
        Some("line one\nline two")
    );
}

#[test]
fn data_rejects_variables_other_than_constants() {
    let error = parse_manifest_data("@{ A = $env }").unwrap_err();
    assert!(error.message.contains("variable"), "{error}");
}

#[test]
fn data_reads_boolean_and_null_constants() {
    let data = parse_manifest_data("@{ A = $true; B = $FALSE; C = $null }").unwrap();
    assert_eq!(data.get("A"), Some(&ManifestValue::Bool(true)));
    assert_eq!(data.get("B"), Some(&ManifestValue::Bool(false)));
    assert_eq!(data.get("C"), Some(&ManifestValue::Null));
}

#[test]
fn data_rejects_expansion_in_double_quotes() {
    assert!(parse_manifest_data("@{ A = \"x $name\" }").is_err());
    assert!(parse_manifest_data("@{ A = \"x $(1)\" }").is_err());
}

#[test]
fn data_keeps_a_lone_dollar_in_double_quotes() {
    let data = parse_manifest_data("@{ A = \"price $\" }").unwrap();
    assert_eq!(
        data.get("A").and_then(ManifestValue::as_str),
        Some("price $")
    );
}

#[test]
fn data_rejects_duplicate_keys() {
    let error = parse_manifest_data("@{ A = 1; a = 2 }").unwrap_err();
    assert!(error.message.contains("twice"), "{error}");
}

#[test]
fn data_reports_the_line_of_an_unterminated_table() {
    let error = parse_manifest_data("@{\n  A = 1\n").unwrap_err();
    assert_eq!(error.line, 3);
    assert!(error.message.contains("not closed"), "{error}");
}

#[test]
fn data_rejects_expressions() {
    assert!(parse_manifest_data("@{ A = 1 + 2 }").is_err());
    assert!(parse_manifest_data("@{ A = Get-Date }").is_err());
    assert!(parse_manifest_data("@{ A = [int]1 }").is_err());
}

#[test]
fn data_rejects_text_after_the_table() {
    assert!(parse_manifest_data("@{ A = 1 } extra").is_err());
    assert!(parse_manifest_data("'x'").is_err());
}

#[test]
fn data_reads_nested_tables_in_arrays() {
    let text = "@{ R = @( @{ ModuleName = 'X'; RequiredVersion = '1.2' } ) }";
    let data = parse_manifest_data(text).unwrap();
    let items = data.get("R").unwrap().items();
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0]
            .get("RequiredVersion")
            .and_then(ManifestValue::as_str),
        Some("1.2")
    );
}

#[test]
fn data_reads_comma_lists_and_escapes() {
    let data = parse_manifest_data("@{ A = 'a', 'b'; B = \"t`tx\"; C = 'it''s' }").unwrap();
    assert_eq!(data.get("A").unwrap().items().len(), 2);
    assert_eq!(data.get("B").and_then(ManifestValue::as_str), Some("t\tx"));
    assert_eq!(data.get("C").and_then(ManifestValue::as_str), Some("it's"));
}

#[test]
fn data_skips_a_byte_order_mark() {
    assert!(parse_manifest_data("\u{feff}@{ A = 1 }").is_ok());
}

#[test]
fn data_converts_numbers_to_runtime_values() {
    let data = parse_manifest_data("@{ A = 0x1F; B = -2; C = 1.5; D = 5000000000 }").unwrap();
    assert!(matches!(
        data.get("A").unwrap().to_value(),
        Value::Int32(31)
    ));
    assert!(matches!(
        data.get("B").unwrap().to_value(),
        Value::Int32(-2)
    ));
    assert!(matches!(
        data.get("C").unwrap().to_value(),
        Value::Double(_)
    ));
    assert!(matches!(
        data.get("D").unwrap().to_value(),
        Value::Int64(5_000_000_000)
    ));
}

// ---- manifest validation ----

#[test]
fn manifest_requires_a_module_version() {
    let error = Manifest::parse("@{ RootModule = 'x.psm1' }").unwrap_err();
    assert!(error.message.contains("ModuleVersion"), "{error}");
}

#[test]
fn manifest_rejects_an_invalid_version() {
    assert!(Manifest::parse("@{ ModuleVersion = 'one' }").is_err());
    assert!(Manifest::parse("@{ ModuleVersion = '1' }").is_err());
}

#[test]
fn manifest_accepts_an_unquoted_version_number() {
    let manifest = Manifest::parse("@{ ModuleVersion = 1.5 }").unwrap();
    assert_eq!(manifest.module_version, "1.5");
}

#[test]
fn manifest_rejects_an_invalid_guid() {
    assert!(Manifest::parse("@{ ModuleVersion = '1.0'; GUID = 'not-a-guid' }").is_err());
    assert!(is_guid(&format!("{{{ALPHA_GUID}}}")));
    assert!(is_guid("11111111111111111111111111111111"));
    assert!(!is_guid("1111111-1111-1111-1111-111111111111"));
}

#[test]
fn manifest_export_key_accepts_one_string() {
    let manifest = Manifest::parse("@{ ModuleVersion = '1.0'; FunctionsToExport = '*' }").unwrap();
    assert_eq!(manifest.functions_to_export, Some(vec!["*".to_owned()]));
    assert_eq!(manifest.cmdlets_to_export, None);
}

#[test]
fn manifest_export_key_must_hold_strings() {
    assert!(Manifest::parse("@{ ModuleVersion = '1.0'; FunctionsToExport = @(1) }").is_err());
}

#[test]
fn manifest_rejects_an_unknown_edition() {
    let text = "@{ ModuleVersion = '1.0'; CompatiblePSEditions = 'Linux' }";
    assert!(Manifest::parse(text).is_err());
}

#[test]
fn manifest_reads_required_module_entries() {
    let text = "@{ ModuleVersion = '1.0'; RequiredModules = @('A', @{ ModuleName = 'B'; ModuleVersion = '1.2'; MaximumVersion = '2.0'; GUID = '11111111-1111-1111-1111-111111111111' }) }";
    let manifest = Manifest::parse(text).unwrap();
    assert_eq!(manifest.required_modules.len(), 2);
    assert_eq!(manifest.required_modules[0].name, "A");
    assert_eq!(
        manifest.required_modules[1].minimum_version.as_deref(),
        Some("1.2")
    );
    assert_eq!(
        manifest.required_modules[1].maximum_version.as_deref(),
        Some("2.0")
    );
    assert_eq!(
        manifest.required_modules[1].guid.as_deref(),
        Some(ALPHA_GUID)
    );
}

#[test]
fn manifest_required_entry_needs_a_module_name() {
    let text = "@{ ModuleVersion = '1.0'; RequiredModules = @(@{ ModuleVersion = '1.0' }) }";
    assert!(Manifest::parse(text).is_err());
}

#[test]
fn manifest_reads_the_old_root_module_key() {
    let manifest =
        Manifest::parse("@{ ModuleVersion = '1.0'; ModuleToProcess = 'x.psm1' }").unwrap();
    assert_eq!(manifest.root_module.as_deref(), Some("x.psm1"));
}

// ---- #requires ----

#[test]
fn requires_reads_version_and_modules() {
    let requirements =
        parse_requires("#requires -Version 7.0\n#requires -Modules A, B\nWrite-Host 1\n").unwrap();
    assert_eq!(requirements.version.as_deref(), Some("7.0"));
    let modules: Vec<&str> = requirements
        .modules
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(modules, ["A", "B"]);
}

#[test]
fn requires_reads_module_hashtables() {
    let requirements =
        parse_requires("#requires -Modules @{ModuleName='X'; ModuleVersion='1.2'}, Y\n").unwrap();
    assert_eq!(requirements.modules.len(), 2);
    assert_eq!(requirements.modules[0].name, "X");
    assert_eq!(
        requirements.modules[0].minimum_version.as_deref(),
        Some("1.2")
    );
    assert_eq!(requirements.modules[1].name, "Y");
}

#[test]
fn requires_reports_the_line_of_an_unknown_parameter() {
    let error = parse_requires("# comment\n#requires -Bogus x\n").unwrap_err();
    assert_eq!(error.line, 2);
}

#[test]
fn requires_reads_editions_and_administrator_flag() {
    let requirements =
        parse_requires("#requires -PSEdition Core\n#requires -RunAsAdministrator\n").unwrap();
    assert_eq!(requirements.editions, ["Core"]);
    assert!(requirements.run_as_administrator);
}

#[test]
fn requires_ignores_other_comments_and_indentation() {
    let none = parse_requires("#requiresfoo -Modules X\n# requires -Modules Y\n").unwrap();
    assert!(none.modules.is_empty());
    let indented = parse_requires("  #REQUIRES -Version 5.1\n").unwrap();
    assert_eq!(indented.version.as_deref(), Some("5.1"));
}

#[test]
fn requires_rejects_an_invalid_version() {
    assert!(parse_requires("#requires -Version abc\n").is_err());
}

// ---- module path ----

#[cfg(unix)]
#[test]
fn default_module_path_lists_user_shared_and_home_directories() {
    let options = ModuleLoaderOptions::for_platform(
        Platform::Linux,
        Some(PathBuf::from("/home/user")),
        PathBuf::from("/opt/nurt/share/powershell"),
    );
    let loader = ModuleLoaderImpl::with_options(options);
    assert_eq!(
        loader.default_module_path(),
        "/home/user/.local/share/powershell/Modules:/usr/local/share/powershell/Modules:/opt/nurt/share/powershell/Modules"
    );
}

#[cfg(unix)]
#[test]
fn default_module_path_is_the_same_on_macos() {
    let options = ModuleLoaderOptions::for_platform(
        Platform::MacOs,
        Some(PathBuf::from("/Users/user")),
        PathBuf::from("/opt/nurt/share/powershell"),
    );
    let loader = ModuleLoaderImpl::with_options(options);
    assert!(
        loader
            .default_module_path()
            .starts_with("/Users/user/.local/share/powershell/Modules:")
    );
}

#[test]
fn default_module_path_without_home_has_two_entries() {
    let options = ModuleLoaderOptions::for_platform(
        Platform::Linux,
        None,
        PathBuf::from("/opt/nurt/share/powershell"),
    );
    let loader = ModuleLoaderImpl::with_options(options);
    assert_eq!(loader.default_module_path().split(':').count(), 2);
}

#[test]
fn windows_module_path_uses_semicolons_and_the_program_files_directory() {
    let options = ModuleLoaderOptions::for_platform(
        Platform::Windows,
        Some(PathBuf::from(r"C:\Users\user")),
        PathBuf::from(r"C:\Nurt\share\powershell"),
    );
    let loader = ModuleLoaderImpl::with_options(options);
    assert_eq!(loader.separator(), ';');
    let entries: Vec<String> = loader
        .default_module_path()
        .split(';')
        .map(str::to_owned)
        .collect();
    assert_eq!(entries.len(), 3);
    assert!(entries[0].starts_with(r"C:\Users\user"));
    assert!(entries[0].contains("PowerShell"));
    assert_eq!(entries[1], r"C:\Program Files\PowerShell\Modules");
}

#[test]
fn split_module_path_drops_empty_entries() {
    let options = ModuleLoaderOptions::for_platform(Platform::Linux, None, PathBuf::from("/p"));
    let loader = ModuleLoaderImpl::with_options(options);
    let dirs = loader.split_module_path("/a::/b: :/c");
    assert_eq!(
        dirs,
        [
            PathBuf::from("/a"),
            PathBuf::from("/b"),
            PathBuf::from("/c")
        ]
    );
}

#[cfg(unix)]
#[test]
fn split_module_path_expands_the_home_directory() {
    let options = ModuleLoaderOptions::for_platform(
        Platform::Linux,
        Some(PathBuf::from("/h")),
        PathBuf::from("/p"),
    );
    let loader = ModuleLoaderImpl::with_options(options);
    assert_eq!(
        loader.split_module_path("~/Mods:~"),
        [PathBuf::from("/h/Mods"), PathBuf::from("/h")]
    );
}

// ---- version selection ----

#[test]
fn highest_version_folder_wins() {
    let plan = plan("Alpha").unwrap();
    assert_eq!(plan.info.name, "Alpha");
    assert_eq!(plan.info.version, "2.0.0");
    assert!(
        plan.info
            .path
            .ends_with(Path::new("2.0.0").join("Alpha.psd1"))
    );
}

#[test]
fn required_version_selects_an_older_version() {
    let mut wanted = spec("Alpha");
    wanted.required_version = Some("1.0.0".to_owned());
    assert_eq!(plan_spec(&wanted).unwrap().info.version, "1.0.0");
}

#[test]
fn minimum_version_filters_versions() {
    let mut wanted = spec("Alpha");
    wanted.minimum_version = Some("2.0.0".to_owned());
    assert_eq!(plan_spec(&wanted).unwrap().info.version, "2.0.0");
    wanted.minimum_version = Some("3.0.0".to_owned());
    let error = plan_spec(&wanted).unwrap_err();
    assert_eq!(error.error_id, "Modules_ModuleNotFound");
}

#[test]
fn maximum_version_selects_below_the_limit() {
    let mut wanted = spec("Alpha");
    wanted.maximum_version = Some("1.5.0".to_owned());
    assert_eq!(plan_spec(&wanted).unwrap().info.version, "1.0.0");
}

#[test]
fn highest_version_is_chosen_across_path_entries() {
    let path = path_of(&[modules(), modules2()]);
    let plan = loader().plan(&spec("Alpha"), &path, &fixtures()).unwrap();
    assert_eq!(plan.info.version, "3.0.0");
}

#[test]
fn earlier_path_entry_wins_on_equal_versions() {
    let first = path_of(&[modules2(), modules()]);
    let plan = loader().plan(&spec("Beta"), &first, &fixtures()).unwrap();
    assert!(plan.info.path.starts_with(modules2()));
    let second = path_of(&[modules(), modules2()]);
    let plan = loader().plan(&spec("Beta"), &second, &fixtures()).unwrap();
    assert!(plan.info.path.starts_with(modules()));
}

#[test]
fn module_without_version_folder_is_found() {
    let plan = plan("Beta").unwrap();
    assert_eq!(plan.info.version, "1.5");
    assert_eq!(plan.info.module_type, ModuleType::Script);
    assert!(plan.root_script.unwrap().ends_with("Beta.psm1"));
}

#[test]
fn script_module_without_manifest_has_version_zero() {
    let plan = plan("Gamma").unwrap();
    assert_eq!(plan.info.version, "0.0");
    assert_eq!(plan.info.module_type, ModuleType::Script);
    assert!(plan.root_script.unwrap().ends_with("Gamma.psm1"));
    assert_eq!(plan.info.declared_commands, None);
}

#[test]
fn name_lookup_ignores_case() {
    assert_eq!(plan("alpha").unwrap().info.name, "Alpha");
    assert_eq!(plan("GAMMA").unwrap().info.name, "Gamma");
}

#[test]
fn unknown_module_is_not_found() {
    let error = plan("Nope").unwrap_err();
    assert_eq!(error.error_id, "Modules_ModuleNotFound");
    assert_eq!(error.exception_type, "System.IO.FileNotFoundException");
    assert!(error.message.contains("'Nope'"), "{}", error.message);
}

#[test]
fn guid_limit_is_checked() {
    let mut wanted = spec("Alpha");
    wanted.guid = Some(ALPHA_GUID.to_owned());
    assert_eq!(plan_spec(&wanted).unwrap().info.version, "2.0.0");
    wanted.guid = Some("22222222-2222-2222-2222-222222222222".to_owned());
    assert!(plan_spec(&wanted).is_err());
}

#[test]
fn invalid_version_limit_is_an_argument_error() {
    let mut wanted = spec("Alpha");
    wanted.required_version = Some("abc".to_owned());
    let error = plan_spec(&wanted).unwrap_err();
    assert_eq!(error.error_id, "Modules_InvalidVersion");
}

// ---- paths ----

#[test]
fn path_to_a_manifest_loads_it() {
    let file = modules().join("Alpha").join("1.0.0").join("Alpha.psd1");
    let plan = plan(&file.to_string_lossy()).unwrap();
    assert_eq!(plan.info.version, "1.0.0");
}

#[test]
fn path_to_a_directory_loads_the_highest_version() {
    let dir = modules().join("Alpha");
    let plan = plan(&dir.to_string_lossy()).unwrap();
    assert_eq!(plan.info.version, "2.0.0");
}

#[test]
fn relative_path_is_resolved_against_the_base() {
    let script = plan("modules/Gamma/Gamma.psm1").unwrap();
    assert_eq!(script.info.name, "Gamma");
    let directory = plan("modules/Beta").unwrap();
    assert_eq!(directory.info.name, "Beta");
}

#[test]
fn path_without_extension_tries_manifest_and_script() {
    let file = modules().join("Gamma").join("Gamma");
    assert_eq!(plan(&file.to_string_lossy()).unwrap().info.name, "Gamma");
}

#[test]
fn path_limits_are_checked() {
    let file = modules().join("Alpha").join("1.0.0").join("Alpha.psd1");
    let mut wanted = spec(&file.to_string_lossy());
    wanted.minimum_version = Some("2.0.0".to_owned());
    assert!(plan_spec(&wanted).is_err());
}

#[test]
fn missing_file_path_is_not_found() {
    let error = plan("modules/Gamma/Absent.psm1").unwrap_err();
    assert_eq!(error.error_id, "Modules_ModuleNotFound");
}

// ---- manifests and plans ----

#[test]
fn plan_reports_info_of_the_manifest() {
    let info = plan("Alpha").unwrap().info;
    assert_eq!(info.guid.as_deref(), Some(ALPHA_GUID));
    assert_eq!(info.author.as_deref(), Some("Fixture Author"));
    assert_eq!(info.company_name.as_deref(), Some("Fixture Company"));
    assert_eq!(info.copyright.as_deref(), Some("(c) Fixture Company"));
    assert_eq!(info.description.as_deref(), Some("Alpha module"));
    assert_eq!(info.powershell_version.as_deref(), Some("5.1"));
    assert_eq!(info.compatible_ps_editions, ["Desktop", "Core"]);
    assert!(info.module_base.ends_with("2.0.0"));
    assert_eq!(info.module_type, ModuleType::Script);
}

#[test]
fn plan_converts_private_data_to_a_hashtable() {
    let info = plan("Alpha").unwrap().info;
    match info.private_data {
        Value::Hashtable(table) => assert!(table.get_str("PSData").is_some()),
        other => panic!("private data is {other:?}"),
    }
}

#[test]
fn plan_reports_nested_modules_and_processing_files() {
    let plan = plan("Delta").unwrap();
    assert_eq!(plan.nested_modules.len(), 2);
    assert_eq!(plan.nested_modules[0].info.name, "Inner");
    assert_eq!(plan.nested_modules[0].info.module_type, ModuleType::Script);
    assert_eq!(plan.nested_modules[1].info.name, "Beta");
    assert_eq!(plan.nested_modules[1].info.version, "1.5");
    assert_eq!(plan.scripts_to_process.len(), 1);
    assert!(plan.scripts_to_process[0].ends_with("init.ps1"));
    assert_eq!(plan.type_files.len(), 1);
    assert_eq!(plan.format_files.len(), 1);
    assert!(plan.root_script.unwrap().ends_with("Delta.psm1"));
}

#[test]
fn plan_reports_required_modules_with_limits() {
    let plan = plan("Delta").unwrap();
    let required: Vec<&str> = plan
        .required_modules
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(required, ["Gamma", "Alpha"]);
    assert_eq!(
        plan.required_modules[1].minimum_version.as_deref(),
        Some("1.0.0")
    );
    assert_eq!(
        plan.required_modules[1].maximum_version.as_deref(),
        Some("2.0.0")
    );
}

#[test]
fn plan_reports_export_filters() {
    let exports = plan("Delta").unwrap().exports;
    assert_eq!(
        exports.functions,
        Some(vec!["Get-Delta".to_owned(), "Get-Delta2".to_owned()])
    );
    assert_eq!(exports.cmdlets, Some(vec!["Get-DeltaCmd".to_owned()]));
    assert_eq!(exports.variables, Some(vec!["DeltaVar".to_owned()]));
    assert_eq!(exports.aliases, Some(vec!["gd".to_owned()]));
}

#[test]
fn missing_export_key_stays_open() {
    let exports = plan("Alpha").unwrap().exports;
    assert_eq!(exports.variables, None);
    assert!(exports.functions.is_some());
}

#[test]
fn declared_commands_join_functions_cmdlets_and_aliases() {
    let info = plan("Alpha").unwrap().info;
    assert_eq!(
        info.declared_commands,
        Some(vec![
            "Get-Alpha".to_owned(),
            "Set-Alpha".to_owned(),
            "ga".to_owned()
        ])
    );
}

#[test]
fn declared_commands_are_open_for_a_star_or_a_missing_key() {
    assert_eq!(plan("Beta").unwrap().info.declared_commands, None);
    assert_eq!(plan("Open").unwrap().info.declared_commands, None);
}

#[test]
fn declared_commands_keep_wildcard_patterns() {
    let info = plan("Wild").unwrap().info;
    assert_eq!(
        info.declared_commands,
        Some(vec!["Get-Wild*".to_owned(), "Set-Wild".to_owned()])
    );
}

#[test]
fn manifest_without_root_module_has_no_script() {
    let plan = plan("ManifestOnly").unwrap();
    assert_eq!(plan.info.module_type, ModuleType::Manifest);
    assert_eq!(plan.root_script, None);
    assert_eq!(plan.info.declared_commands, Some(Vec::new()));
    assert_eq!(
        plan.info.description.as_deref(),
        Some("A manifest without a root module")
    );
}

#[test]
fn missing_root_module_file_is_an_error() {
    let error = plan("MissingRoot").unwrap_err();
    assert_eq!(error.error_id, "Modules_FileNotFound");
    assert!(error.message.contains("Absent.psm1"), "{}", error.message);
}

#[test]
fn missing_script_to_process_is_an_error() {
    let error = plan("MissingScript").unwrap_err();
    assert_eq!(error.error_id, "Modules_FileNotFound");
    assert!(
        error.message.contains("ScriptsToProcess"),
        "{}",
        error.message
    );
}

#[test]
fn powershell_version_above_the_interpreter_is_rejected() {
    let error = plan("Future").unwrap_err();
    assert_eq!(error.error_id, "Modules_InsufficientPowerShellVersion");
}

#[test]
fn desktop_only_module_is_rejected() {
    let error = plan("Desktop").unwrap_err();
    assert_eq!(error.error_id, "Modules_PSEditionNotSupported");
}

#[test]
fn invalid_manifest_is_reported_with_its_file() {
    let error = plan("Broken").unwrap_err();
    assert_eq!(error.error_id, "Modules_InvalidManifest");
    assert!(error.message.contains("Broken.psd1"), "{}", error.message);
}

#[test]
fn manifest_without_version_is_invalid() {
    let error = plan("NoVersion").unwrap_err();
    assert_eq!(error.error_id, "Modules_InvalidManifest");
    assert!(error.message.contains("ModuleVersion"), "{}", error.message);
}

// ---- binary modules ----

#[test]
fn binary_root_module_is_e_binary_module() {
    let error = plan("Bin").unwrap_err();
    assert_eq!(error.nurt_code, Some("E_BINARY_MODULE"));
    assert!(error.message.contains("Bin.dll"), "{}", error.message);
}

#[test]
fn dll_path_is_e_binary_module() {
    let error = plan("modules/Native.dll").unwrap_err();
    assert_eq!(error.nurt_code, Some("E_BINARY_MODULE"));
}

#[test]
fn binary_nested_module_is_e_binary_module() {
    let error = plan("NestedBin").unwrap_err();
    assert_eq!(error.nurt_code, Some("E_BINARY_MODULE"));
}

#[test]
fn dll_next_to_a_path_without_extension_is_e_binary_module() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "Lib.dll", "");
    let wanted = spec(&dir.path().join("Lib").to_string_lossy());
    let error = loader().plan(&wanted, "", dir.path()).unwrap_err();
    assert_eq!(error.nurt_code, Some("E_BINARY_MODULE"));
}

// ---- listing ----

#[test]
fn listing_reports_every_valid_module_in_name_order() {
    let infos = loader().list_available(&path_of(&[modules()]), &[]);
    assert_eq!(
        names(&infos),
        [
            "Alpha",
            "Alpha",
            "Beta",
            "Bin",
            "Delta",
            "Desktop",
            "Future",
            "Gamma",
            "ManifestOnly",
            "MissingRoot",
            "MissingScript",
            "NestedBin",
            "Open",
            "Wild"
        ]
    );
}

#[test]
fn listing_puts_the_newest_version_first() {
    let infos = loader().list_available(&path_of(&[modules()]), &["Alpha".to_owned()]);
    assert_eq!(versions(&infos), ["2.0.0", "1.0.0"]);
}

#[test]
fn listing_filters_by_wildcard_patterns() {
    let infos = loader().list_available(&path_of(&[modules()]), &["A*".to_owned()]);
    assert_eq!(names(&infos), ["Alpha", "Alpha"]);
    let infos = loader().list_available(
        &path_of(&[modules()]),
        &["alpha".to_owned(), "gamma".to_owned()],
    );
    assert_eq!(names(&infos), ["Alpha", "Alpha", "Gamma"]);
}

#[test]
fn listing_covers_every_directory_of_the_path() {
    let path = path_of(&[modules(), modules2()]);
    let infos = loader().list_available(&path, &["Alpha".to_owned()]);
    assert_eq!(versions(&infos), ["2.0.0", "1.0.0", "3.0.0"]);
}

#[test]
fn listing_reports_the_module_types() {
    let infos = loader().list_available(&path_of(&[modules()]), &[]);
    let type_of = |name: &str| {
        infos
            .iter()
            .find(|info| info.name == name)
            .unwrap()
            .module_type
    };
    assert_eq!(type_of("Bin"), ModuleType::Binary);
    assert_eq!(type_of("ManifestOnly"), ModuleType::Manifest);
    assert_eq!(type_of("Gamma"), ModuleType::Script);
}

#[test]
fn listing_of_a_missing_directory_is_empty() {
    let path = path_of(&[modules().join("absent")]);
    assert!(loader().list_available(&path, &[]).is_empty());
}

#[test]
fn listing_skips_stray_files_and_folders_without_modules() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "readme.txt", "text");
    write_file(dir.path(), "Mod/docs/guide.txt", "text");
    write_file(dir.path(), "Mod/1.0/other.txt", "text");
    write_file(dir.path(), "Mod/Mod.psm1", "function Get-Mod { }");
    let infos = loader().list_available(&dir.path().to_string_lossy(), &[]);
    assert_eq!(names(&infos), ["Mod"]);
    assert_eq!(versions(&infos), ["0.0"]);
}

// ---- command lookup ----

#[test]
fn command_is_found_by_function_name() {
    let found = loader()
        .find_command(&path_of(&[modules()]), "Set-Alpha")
        .unwrap();
    assert_eq!(found.name, "Alpha");
    assert_eq!(found.required_version.as_deref(), Some("2.0.0"));
}

#[test]
fn command_is_found_by_alias_and_without_regard_to_case() {
    let path = path_of(&[modules()]);
    assert_eq!(loader().find_command(&path, "ga").unwrap().name, "Alpha");
    assert_eq!(
        loader().find_command(&path, "get-delta2").unwrap().name,
        "Delta"
    );
}

#[test]
fn command_is_found_by_wildcard_declaration() {
    let path = path_of(&[modules()]);
    assert_eq!(
        loader().find_command(&path, "Get-WildThing").unwrap().name,
        "Wild"
    );
    assert_eq!(
        loader().find_command(&path, "Set-Wild").unwrap().name,
        "Wild"
    );
}

#[test]
fn unknown_command_is_not_found() {
    assert_eq!(
        loader().find_command(&path_of(&[modules()]), "Nothing-Here"),
        None
    );
}

#[test]
fn modules_with_open_exports_do_not_claim_commands() {
    assert_eq!(
        loader().find_command(&path_of(&[modules()]), "Get-Beta"),
        None
    );
}

#[test]
fn command_lookup_uses_the_highest_version_across_the_path() {
    let both = path_of(&[modules(), modules2()]);
    let found = loader().find_command(&both, "Get-Alpha3").unwrap();
    assert_eq!(found.required_version.as_deref(), Some("3.0.0"));
    assert_eq!(
        loader().find_command(&path_of(&[modules()]), "Get-Alpha3"),
        None
    );
}

// ---- generated module trees ----

#[test]
fn nested_modules_that_refer_to_themselves_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        dir.path(),
        "Loop/Loop.psd1",
        "@{ ModuleVersion = '1.0'; NestedModules = @('Loop') }",
    );
    let error = loader()
        .plan(&spec("Loop"), &dir.path().to_string_lossy(), dir.path())
        .unwrap_err();
    assert_eq!(error.error_id, "Modules_NestingTooDeep");
}

#[test]
fn script_file_path_loads_as_a_script_module() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "tools/Util.ps1", "function Get-Util { }");
    let plan = loader()
        .plan(&spec("tools/Util.ps1"), "", dir.path())
        .unwrap();
    assert_eq!(plan.info.name, "Util");
    assert!(plan.root_script.unwrap().ends_with("Util.ps1"));
}

#[test]
fn root_module_without_extension_resolves_to_the_script() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        dir.path(),
        "Mod/Mod.psd1",
        "@{ ModuleVersion = '1.0'; RootModule = 'Mod' }",
    );
    write_file(dir.path(), "Mod/Mod.psm1", "function Get-Mod { }");
    let plan = loader()
        .plan(&spec("Mod"), &dir.path().to_string_lossy(), dir.path())
        .unwrap();
    assert!(plan.root_script.unwrap().ends_with("Mod.psm1"));
}

#[cfg(unix)]
#[test]
fn backslashes_in_manifest_paths_are_accepted_on_unix() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        dir.path(),
        "Mod/Mod.psd1",
        "@{ ModuleVersion = '1.0'; RootModule = 'sub\\Mod.psm1' }",
    );
    write_file(dir.path(), "Mod/sub/Mod.psm1", "function Get-Mod { }");
    let plan = loader()
        .plan(&spec("Mod"), &dir.path().to_string_lossy(), dir.path())
        .unwrap();
    assert!(plan.root_script.unwrap().ends_with("Mod.psm1"));
}

#[test]
fn manifest_file_name_is_found_without_regard_to_case() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "Mod/MOD.PSD1", "@{ ModuleVersion = '4.5' }");
    let plan = loader()
        .plan(&spec("mod"), &dir.path().to_string_lossy(), dir.path())
        .unwrap();
    assert_eq!(plan.info.version, "4.5");
}

#[test]
fn version_folder_without_manifest_uses_the_folder_as_version_for_selection() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "Mod/1.0/Mod.psm1", "function Get-Mod { 1 }");
    write_file(dir.path(), "Mod/2.0/Mod.psm1", "function Get-Mod { 2 }");
    let plan = loader()
        .plan(&spec("Mod"), &dir.path().to_string_lossy(), dir.path())
        .unwrap();
    assert!(plan.info.path.ends_with(Path::new("2.0").join("Mod.psm1")));
}

#[test]
fn nested_module_by_name_is_looked_up_in_the_module_path() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        dir.path(),
        "Outer/Outer.psd1",
        "@{ ModuleVersion = '1.0'; NestedModules = @('Inner') }",
    );
    write_file(dir.path(), "Inner/Inner.psd1", "@{ ModuleVersion = '3.1' }");
    let plan = loader()
        .plan(&spec("Outer"), &dir.path().to_string_lossy(), dir.path())
        .unwrap();
    assert_eq!(plan.nested_modules.len(), 1);
    assert_eq!(plan.nested_modules[0].info.version, "3.1");
}

#[test]
fn missing_nested_module_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        dir.path(),
        "Outer/Outer.psd1",
        "@{ ModuleVersion = '1.0'; NestedModules = @('Nowhere') }",
    );
    let error = loader()
        .plan(&spec("Outer"), &dir.path().to_string_lossy(), dir.path())
        .unwrap_err();
    assert_eq!(error.error_id, "Modules_ModuleNotFound");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
