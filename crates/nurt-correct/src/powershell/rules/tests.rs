// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::powershell::rules::tests
// Responsibility:   Tests of rules.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Covers the case: let names are lower case identifiers.
#[test]
fn let_names_are_lower_case_identifiers() {
    assert_eq!(let_name("Files"), Some("files".to_owned()));
    assert_eq!(let_name("my_list2"), Some("my_list2".to_owned()));
    assert_eq!(let_name("_x"), None);
    assert_eq!(let_name("a-b"), None);
}

/// Covers the case: words of the language are not let names.
#[test]
fn words_of_the_language_are_not_let_names() {
    for word in ["null", "true", "False", "in", "and", "or", "not", "let"] {
        assert_eq!(let_name(word), None, "{word}");
    }
    assert_eq!(let_name("nullable"), Some("nullable".to_owned()));
    assert_eq!(let_name("input"), Some("input".to_owned()));
}

/// Covers the case: preference variables are recognized in any letter case.
#[test]
fn preference_variables_are_recognized_in_any_letter_case() {
    assert!(is_preference_variable("ErrorActionPreference"));
    assert!(is_preference_variable("erroractionpreference"));
    assert!(is_preference_variable("ProgressPreference"));
    assert!(!is_preference_variable("colorPreference"));
    assert!(!is_preference_variable("Preference"));
}

/// Covers the case: windows program switches are recognized.
#[test]
fn windows_program_switches_are_recognized() {
    assert!(is_cmd_switch("/s"));
    assert!(!is_cmd_switch("/srv/a"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
