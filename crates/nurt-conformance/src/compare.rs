// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-conformance::compare
// Responsibility:   Comparison of expected and actual values and `ast_hash`.
// Dependencies:     nurt_contracts, serde_json, sha2
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Comparison of expected and actual values and `ast_hash`.

use nurt_contracts::ast::{AST_HASH_PREFIX, strip_for_hash};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::pointer;

/// Largest number of differences reported for one comparison.
pub const MAX_DIFFERENCES: usize = 20;

/// Comparison mode of an expectation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Match {
    /// Expected object members must be present and match; other members are
    /// ignored. Arrays must have the same length.
    #[default]
    Subset,
    /// The values must be equal.
    Exact,
    /// The hash forms of two syntax trees must be equal.
    Tree,
}

impl Match {
    /// Reads the mode from its name in a case file.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "subset" => Some(Self::Subset),
            "exact" => Some(Self::Exact),
            "tree" => Some(Self::Tree),
            _ => None,
        }
    }
}

/// Difference between an expected and an actual value.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    /// JSON pointer of the difference, relative to the compared values.
    pub path: String,
    /// Description of the difference.
    pub message: String,
    /// Expected value, when one exists at the path.
    pub expected: Option<Value>,
    /// Actual value, when one exists at the path.
    pub actual: Option<Value>,
}

/// Compares `actual` with `expected` in the given mode.
///
/// Returns at most [`MAX_DIFFERENCES`] differences; an empty list means the
/// values match.
///
/// # Examples
///
/// ```
/// use nurt_conformance::compare::{Match, compare};
/// use serde_json::json;
///
/// let expected = json!({"report": {"status": "ok"}});
/// let actual = json!({"report": {"status": "ok", "kind": "find"}});
/// assert!(compare(&expected, &actual, Match::Subset).is_empty());
/// assert_eq!(compare(&expected, &actual, Match::Exact).len(), 1);
/// ```
/// The example shows the use of `compare`.
#[must_use]
pub fn compare(expected: &Value, actual: &Value, mode: Match) -> Vec<Difference> {
    let mut differences = Vec::new();
    match mode {
        Match::Subset => walk(expected, actual, true, &mut Vec::new(), &mut differences),
        Match::Exact => walk(expected, actual, false, &mut Vec::new(), &mut differences),
        Match::Tree => walk(
            &strip_for_hash(expected),
            &strip_for_hash(actual),
            false,
            &mut Vec::new(),
            &mut differences,
        ),
    }
    differences.truncate(MAX_DIFFERENCES);
    differences
}

/// Compares the values recursively and records the differences.
fn walk(
    expected: &Value,
    actual: &Value,
    subset: bool,
    path: &mut Vec<String>,
    out: &mut Vec<Difference>,
) {
    if out.len() >= MAX_DIFFERENCES {
        return;
    }
    match (expected, actual) {
        (Value::Object(wanted), Value::Object(found)) => {
            for (name, member) in wanted {
                path.push(name.clone());
                match found.get(name) {
                    Some(value) => walk(member, value, subset, path, out),
                    None => out.push(difference(path, "member is missing", Some(member), None)),
                }
                path.pop();
            }
            if !subset {
                for (name, value) in found.iter().filter(|(name, _)| !wanted.contains_key(*name)) {
                    path.push(name.clone());
                    out.push(difference(path, "unexpected member", None, Some(value)));
                    path.pop();
                }
            }
        }
        (Value::Array(wanted), Value::Array(found)) => {
            if wanted.len() != found.len() {
                let message = format!("{} items instead of {}", found.len(), wanted.len());
                out.push(difference(path, &message, Some(expected), Some(actual)));
                return;
            }
            if path.last().is_some_and(|name| name == UNORDERED_LIST) {
                walk_unordered(wanted, found, subset, path, out);
                return;
            }
            for (index, (item, value)) in wanted.iter().zip(found).enumerate() {
                path.push(index.to_string());
                walk(item, value, subset, path, out);
                path.pop();
            }
        }
        (Value::Number(wanted), Value::Number(found)) => {
            if !numbers_equal(wanted, found) {
                out.push(difference(
                    path,
                    "values differ",
                    Some(expected),
                    Some(actual),
                ));
            }
        }
        _ => {
            if expected != actual {
                out.push(difference(
                    path,
                    "values differ",
                    Some(expected),
                    Some(actual),
                ));
            }
        }
    }
}

/// Member whose list is compared without regard to order: the entries of
/// `notable` are ordered by severity, and their order within one severity is
/// not specified (`spec/report.md`).
const UNORDERED_LIST: &str = "notable";

/// Compares two lists of the same length without regard to order. Every
/// expected item takes the first actual item not yet taken that matches it
/// completely; an expected item without such a match is compared with the
/// first actual item not yet taken, and its differences are reported.
fn walk_unordered(
    wanted: &[Value],
    found: &[Value],
    subset: bool,
    path: &mut Vec<String>,
    out: &mut Vec<Difference>,
) {
    let mut free: Vec<(usize, &Value)> = found.iter().enumerate().collect();
    let mut unmatched = Vec::new();
    for item in wanted {
        let matching = free.iter().position(|(_, value)| {
            let mut probe = Vec::new();
            walk(item, value, subset, &mut path.clone(), &mut probe);
            probe.is_empty()
        });
        match matching {
            Some(slot) => {
                free.remove(slot);
            }
            None => unmatched.push(item),
        }
    }
    for (item, (index, value)) in unmatched.into_iter().zip(free) {
        path.push(index.to_string());
        walk(item, value, subset, path, out);
        path.pop();
    }
}

/// Largest magnitude of a floating point number that is converted to an
/// integer for the exact comparison; it is below the range of `i128`.
const EXACT_FLOAT_LIMIT: f64 = 1.0e38;

/// Returns the integer of the number, if it is one.
fn integer_of(number: &serde_json::Number) -> Option<i128> {
    number
        .as_i64()
        .map(i128::from)
        .or_else(|| number.as_u64().map(i128::from))
}

/// Whether the floating point number `float` is exactly the integer `integer`.
fn float_is(float: f64, integer: i128) -> bool {
    float.is_finite()
        && float.fract() == 0.0
        && float.abs() < EXACT_FLOAT_LIMIT
        && num_traits::AsPrimitive::<i128>::as_(float) == integer
}

/// Compares two numbers by value: integers and integral floating point
/// numbers are compared exactly, also beyond 2^53.
fn numbers_equal(a: &serde_json::Number, b: &serde_json::Number) -> bool {
    match (integer_of(a), integer_of(b)) {
        (Some(x), Some(y)) => x == y,
        (Some(x), None) => b.as_f64().is_some_and(|float| float_is(float, x)),
        (None, Some(y)) => a.as_f64().is_some_and(|float| float_is(float, y)),
        (None, None) => a.as_f64() == b.as_f64(),
    }
}

/// Creates a difference at the path.
fn difference(
    path: &[String],
    message: &str,
    expected: Option<&Value>,
    actual: Option<&Value>,
) -> Difference {
    Difference {
        path: pointer::join(path),
        message: message.to_owned(),
        expected: expected.cloned(),
        actual: actual.cloned(),
    }
}

/// Computes `ast_hash` of a surface or bound syntax tree.
///
/// The hash is `"sha256:"` followed by the lowercase hexadecimal SHA-256
/// digest of the RFC 8785 canonical JSON of the hash form of the tree.
///
/// # Errors
///
/// Returns an error when the tree cannot be written as canonical JSON.
///
/// # Examples
///
/// ```
/// use nurt_conformance::compare::ast_hash;
/// use serde_json::json;
///
/// let a = json!({"nurt": "1.0", "program": {"statements": []}, "meta": {"s": 1}});
/// let b = json!({"program": {"statements": []}, "nurt": "1.0"});
/// assert_eq!(ast_hash(&a)?, ast_hash(&b)?);
/// # Ok::<(), String>(())
/// ```
/// The example shows the use of `ast_hash`.
pub fn ast_hash(tree: &Value) -> Result<String, String> {
    let canonical =
        serde_json_canonicalizer::to_vec(&strip_for_hash(tree)).map_err(|e| e.to_string())?;
    Ok(format!(
        "{AST_HASH_PREFIX}{}",
        hex::encode(&Sha256::digest(&canonical)[..])
    ))
}

/// Computes the SHA-256 digest of bytes as `"sha256:"` followed by
/// lowercase hexadecimal digits.
#[must_use]
pub fn sha256(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(&Sha256::digest(bytes)[..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Covers the case: subset ignores unlisted members but not array lengths.
    #[test]
    fn subset_ignores_unlisted_members_but_not_array_lengths() {
        let expected = json!({"a": [1, {"b": 2}]});
        assert!(
            compare(
                &expected,
                &json!({"a": [1, {"b": 2, "c": 3}], "d": 4}),
                Match::Subset
            )
            .is_empty()
        );
        let short = compare(&expected, &json!({"a": [1]}), Match::Subset);
        assert_eq!(short[0].path, "/a");
        assert_eq!(short[0].message, "1 items instead of 2");
    }

    /// Covers the case: missing and unexpected members are named.
    #[test]
    fn missing_and_unexpected_members_are_named() {
        let missing = compare(&json!({"x": {"y": 1}}), &json!({"x": {}}), Match::Subset);
        assert_eq!(missing[0].path, "/x/y");
        assert_eq!(missing[0].message, "member is missing");
        let extra = compare(&json!({}), &json!({"z~/": 1}), Match::Exact);
        assert_eq!(extra[0].path, "/z~0~1");
        assert_eq!(extra[0].message, "unexpected member");
    }

    /// Covers the case: numbers compare by value.
    #[test]
    fn numbers_compare_by_value() {
        assert!(compare(&json!(1), &json!(1.0), Match::Exact).is_empty());
        assert!(compare(&json!(u64::MAX), &json!(u64::MAX), Match::Exact).is_empty());
        assert_eq!(compare(&json!(1), &json!(2), Match::Exact).len(), 1);
        assert_eq!(compare(&json!("1"), &json!(1), Match::Exact).len(), 1);
    }

    /// Covers the case: tree mode ignores spans and meta.
    #[test]
    fn tree_mode_ignores_spans_and_meta() {
        let a = json!({"nurt": "1.0", "meta": {"x": 1}, "program": {"statements": [{"t": "pipeline", "span": [1, 1, 1, 5]}]}});
        let b = json!({"nurt": "1.0", "program": {"statements": [{"t": "pipeline", "span": [2, 1, 2, 5]}]}});
        assert!(compare(&a, &b, Match::Tree).is_empty());
        assert!(!compare(&a, &b, Match::Exact).is_empty());
    }

    /// Covers the case: an expected null does not match a missing member.
    #[test]
    fn an_expected_null_does_not_match_a_missing_member() {
        let missing = compare(&json!({"a": null}), &json!({}), Match::Subset);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].path, "/a");
        assert_eq!(missing[0].message, "member is missing");
        assert!(compare(&json!({"a": null}), &json!({"a": null}), Match::Exact).is_empty());
    }

    /// Covers the case: values of another kind differ in every mode.
    #[test]
    fn values_of_another_kind_differ_in_every_mode() {
        for mode in [Match::Subset, Match::Exact] {
            let found = compare(&json!({"a": {}}), &json!({"a": []}), mode);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].path, "/a");
            assert_eq!(found[0].message, "values differ");
        }
    }

    /// Covers the case: integers beyond two to the fifty third are compared exactly.
    #[test]
    fn integers_beyond_two_to_the_fifty_third_are_compared_exactly() {
        assert_eq!(
            compare(&json!(u64::MAX), &json!(u64::MAX - 1), Match::Exact).len(),
            1
        );
        assert_eq!(
            compare(&json!(i64::MIN), &json!(i64::MIN + 1), Match::Exact).len(),
            1
        );
        assert_eq!(
            compare(
                &json!(9_007_199_254_740_993_u64),
                &json!(9_007_199_254_740_992.0),
                Match::Exact
            )
            .len(),
            1
        );
        assert!(compare(&json!(-1), &json!(-1.0), Match::Exact).is_empty());
        assert_eq!(compare(&json!(1), &json!(1.5), Match::Exact).len(), 1);
    }

    /// Covers the case: number of differences is limited.
    #[test]
    fn number_of_differences_is_limited() {
        let expected: Value = (0..50)
            .map(|i| (i.to_string(), json!(i)))
            .collect::<serde_json::Map<_, _>>()
            .into();
        assert_eq!(
            compare(&expected, &json!({}), Match::Subset).len(),
            MAX_DIFFERENCES
        );
    }

    /// Covers the case: mode names are parsed.
    #[test]
    fn mode_names_are_parsed() {
        assert_eq!(Match::from_name("tree"), Some(Match::Tree));
        assert_eq!(Match::from_name("exact"), Some(Match::Exact));
        assert_eq!(Match::from_name("subset"), Some(Match::Subset));
        assert_eq!(Match::from_name("fuzzy"), None);
    }

    /// Covers the case: numbers are compared exactly beyond 2 pow 53.
    #[test]
    fn numbers_are_compared_exactly_beyond_2_pow_53() {
        let same = |a: Value, b: Value| compare(&a, &b, Match::Exact).is_empty();
        assert!(same(json!(1), json!(1.0)));
        assert!(same(json!(-3), json!(-3.0)));
        assert!(!same(json!(1), json!(1.5)));
        assert!(same(
            json!(9_007_199_254_740_992_u64),
            json!(9_007_199_254_740_992.0)
        ));
        assert!(!same(
            json!(9_007_199_254_740_993_u64),
            json!(9_007_199_254_740_992.0)
        ));
        assert!(!same(
            json!(9_007_199_254_740_993_u64),
            json!(9_007_199_254_740_992_u64)
        ));
        assert!(!same(json!(-5), json!(u64::MAX)));
        assert!(same(json!(u64::MAX), json!(u64::MAX)));
        assert!(!same(json!(u64::MAX), json!(1.8446744073709552e19)));
        assert!(same(json!(0.1), json!(0.1)));
    }

    /// Covers the case: ast hash matches a golden value.
    #[test]
    fn ast_hash_matches_a_golden_value() {
        let tree = json!({"nurt": "1.0", "program": {"statements": []}});
        let hash = ast_hash(&tree).unwrap();
        assert_eq!(
            hash,
            "sha256:a9586284ad9c551379f53242475e8325a1bafdf94ec03ac7044f89b9adab48bf"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
