// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-doc/src/value/compare_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (compare_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn big(text: &str) -> Value {
    Value::BigInt(text.to_owned())
}

#[test]
fn integers_beyond_128_bits_are_compared_digit_by_digit() {
    let low = big(&format!("1{}", "0".repeat(40)));
    let high = big(&format!("1{}1", "0".repeat(39)));
    assert_eq!(compare_numbers(&low, &high), Some(Ordering::Less));
    assert_eq!(compare_numbers(&high, &low), Some(Ordering::Greater));
    assert_eq!(compare_numbers(&low, &low.clone()), Some(Ordering::Equal));
    assert!(!equivalent(&low, &high));
}

#[test]
fn integers_beyond_the_range_of_a_float_stay_distinct() {
    let first = big(&format!("1{}", "0".repeat(400)));
    let second = big(&format!("2{}", "0".repeat(400)));
    assert_eq!(compare_numbers(&first, &second), Some(Ordering::Less));
    assert!(!equivalent(&first, &second));
    assert!(equivalent(&first, &first.clone()));
}

#[test]
fn negative_and_mixed_representations_order_correctly() {
    let negative = big(&format!("-1{}", "0".repeat(40)));
    let smaller = big(&format!("-2{}", "0".repeat(40)));
    assert_eq!(compare_numbers(&smaller, &negative), Some(Ordering::Less));
    assert_eq!(
        compare_numbers(&negative, &Value::Int(5)),
        Some(Ordering::Less)
    );
    assert_eq!(
        compare_numbers(&Value::Int(5), &negative),
        Some(Ordering::Greater)
    );
    let decimal = Value::Decimal("9".repeat(45));
    let nines = big(&"9".repeat(45));
    assert!(equivalent(&decimal, &nines));
    assert!(!equivalent(&decimal, &big(&format!("{}8", "9".repeat(44)))));
}

#[test]
fn long_decimal_fractions_are_compared_exactly() {
    let short = Value::Decimal("0.1000000000000000".to_owned());
    let longer = Value::Decimal("0.1000000000000000000001".to_owned());
    assert_eq!(compare_numbers(&short, &longer), Some(Ordering::Less));
    assert!(!equivalent(&short, &longer));
    assert!(!equivalent(&Value::Number(0.1), &longer));
    assert!(equivalent(&Value::Number(0.1), &short));
    let left = Value::from_plain_json(serde_json::json!({"a": [1.5]}));
    let right = Value::Map(
        [(
            "a".to_owned(),
            Value::List(vec![Value::Decimal("1.5000000000000000001".to_owned())]),
        )]
        .into_iter()
        .collect(),
    );
    let path = first_difference(&left, &right).map(|key| key.to_string());
    assert_eq!(path.as_deref(), Some("a[0]"));
}

#[test]
fn decimals_with_exponents_signs_and_zeros_are_ordered_by_value() {
    let decimal = |text: &str| Value::Decimal(text.to_owned());
    let cases = [
        ("1e5", "100000.0", Ordering::Equal),
        ("1e-3", "0.001", Ordering::Equal),
        ("0.0", "-0.0", Ordering::Equal),
        ("-1.5", "-1.25", Ordering::Less),
        ("-1e400", "1e-400", Ordering::Less),
        ("1e400", "1e399", Ordering::Greater),
        ("0.5", ".5", Ordering::Equal),
        ("123456.789e-3", "123.456789", Ordering::Equal),
    ];
    for (left, right, expected) in cases {
        assert_eq!(
            compare_numbers(&decimal(left), &decimal(right)),
            Some(expected),
            "{left} {right}"
        );
    }
}

#[test]
fn numbers_compare_by_value_in_any_representation() {
    assert!(equivalent(&Value::Int(1), &Value::Number(1.0)));
    assert!(equivalent(
        &Value::Decimal("1_000".to_owned()),
        &Value::Int(1000)
    ));
    assert!(equivalent(
        &Value::Decimal("1.10".to_owned()),
        &Value::Number(1.1)
    ));
    assert!(equivalent(
        &Value::Decimal(".nan".to_owned()),
        &Value::Number(f64::NAN)
    ));
    assert!(!equivalent(&Value::Int(2), &Value::Text("2".to_owned())));
    assert_eq!(
        compare_numbers(&Value::Int(1), &Value::Text("1".to_owned())),
        None
    );
}

#[test]
fn first_difference_names_the_member_and_the_index() {
    let left = Value::from_plain_json(serde_json::json!({"a": [1, {"b": 2}], "c": 1}));
    let right = Value::from_plain_json(serde_json::json!({"a": [1, {"b": 3}], "c": 1}));
    let path = first_difference(&left, &right).map(|key| key.to_string());
    assert_eq!(path.as_deref(), Some("a[1].b"));
    let extra = Value::from_plain_json(serde_json::json!({"a": [1, {"b": 2}], "c": 1, "d": 0}));
    let path = first_difference(&left, &extra).map(|key| key.to_string());
    assert_eq!(path.as_deref(), Some("d"));
    assert_eq!(first_difference(&left, &left.clone()), None);
}

#[test]
fn map_order_does_not_matter_but_list_order_does() {
    let left = Value::from_plain_json(serde_json::json!({"a": 1, "b": 2}));
    let right = Value::from_plain_json(serde_json::json!({"b": 2, "a": 1}));
    assert!(equivalent(&left, &right));
    let first = Value::from_plain_json(serde_json::json!([1, 2]));
    let second = Value::from_plain_json(serde_json::json!([2, 1]));
    assert!(!equivalent(&first, &second));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
