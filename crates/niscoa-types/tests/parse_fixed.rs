//! `parse_fixed`: exact decimal text to a scaled `i64`. Literal cases come from live Bitfinex frames
//! (research brief, section 5) plus the grammar and range edges.

mod common;

use common::{Reading, decimal_token, read_decimal};
use niscoa_types::{DECIMALS, SCALE, parse_fixed};
use proptest::prelude::*;

/// The slow text-based oracle, read as an `i64`.
fn reference(token: &str, scale: u32) -> Option<i64> {
    common::reference(token, scale)
}

const ONE: i64 = 100_000_000;

#[test]
fn scale_constants_agree() {
    assert_eq!(SCALE, 100_000_000);
    assert_eq!(10u64.pow(DECIMALS), SCALE);
}

#[test]
fn bitfinex_tokens_parse_exactly() {
    let cases: &[(&str, Option<i64>)] = &[
        // exponent forms seen on the wire
        ("7e-8", Some(7)),
        ("1e-8", Some(1)),
        ("-5.9e-7", Some(-59)),
        ("1E3", Some(1000 * ONE)),
        // prices and amounts
        ("0.14024627", Some(14_024_627)),
        ("43782", Some(43_782 * ONE)),
        ("0.00125", Some(125_000)),
        ("0.023", Some(2_300_000)),
        ("-0.08760772", Some(-8_760_772)),
        ("1", Some(ONE)),
        ("-1", Some(-ONE)),
        ("0", Some(0)),
        ("2635505434.3838425", Some(263_550_543_438_384_250)),
        // JS float sums carry more than eight decimals: never rounded
        ("0.00013063357282821686", None),
        ("0.06831744000000001", None),
        ("17.603487480000002", None),
    ];
    for (token, want) in cases {
        assert_eq!(parse_fixed(token, DECIMALS), *want, "token {token:?}");
    }
}

#[test]
fn accepts_sign_point_and_exponent_spellings() {
    let cases: &[(&str, i64)] = &[
        ("+1.5", 150_000_000),
        ("1.", ONE),
        (".5", 50_000_000),
        ("-.5", -50_000_000),
        ("007", 7 * ONE),
        ("1e+2", 100 * ONE),
        ("1.e2", 100 * ONE),
        ("1.5E-1", 15_000_000),
        ("0.00000001", 1),
        ("-0.00000001", -1),
        ("-0", 0),
        ("-0.0", 0),
        ("+0", 0),
    ];
    for (token, want) in cases {
        assert_eq!(parse_fixed(token, DECIMALS), Some(*want), "token {token:?}");
    }
}

#[test]
fn zeros_that_cost_no_precision_are_exact() {
    let cases: &[(&str, i64)] = &[
        // trailing fraction zeros beyond the scale
        ("1.50000000000000000000", 150_000_000),
        ("0.0000000000000000000000000", 0),
        // a negative exponent that only removes zeros
        ("100e-2", ONE),
        ("1000000000000e-20", 1),
        ("12300000e-13", 123),
        // zero stays zero under any exponent
        ("0e400", 0),
        ("0e-400", 0),
        ("0.000e99999999999999999999999999", 0),
        ("-0e-99999999999999999999999999", 0),
    ];
    for (token, want) in cases {
        assert_eq!(parse_fixed(token, DECIMALS), Some(*want), "token {token:?}");
    }
}

#[test]
fn rejects_anything_that_is_not_a_decimal_number() {
    let cases = [
        "",
        " ",
        "-",
        "+",
        ".",
        "-.",
        "e5",
        ".e5",
        "1e",
        "1e+",
        "1e-",
        "1.2.3",
        "..",
        "--1",
        "+-1",
        "1 ",
        " 1",
        "1_000",
        "1,5",
        "0x10",
        "NaN",
        "nan",
        "inf",
        "-inf",
        "Infinity",
        "1e1.5",
        "1e5e5",
        "1f",
        "1-",
        "1+1",
        "\u{0661}",
        "1\u{00a0}",
        "1\0",
        "٣.٥",
    ];
    for token in cases {
        assert_eq!(parse_fixed(token, DECIMALS), None, "token {token:?}");
    }
}

#[test]
fn never_rounds() {
    for token in [
        "0.000000001",
        "1e-9",
        "0.123456789",
        "1.000000001",
        "-0.000000005",
        "5e-9",
        "123456789e-17",
    ] {
        assert_eq!(parse_fixed(token, DECIMALS), None, "token {token:?}");
    }
}

#[test]
fn range_is_exactly_i64() {
    assert_eq!(parse_fixed("92233720368.54775807", DECIMALS), Some(i64::MAX));
    assert_eq!(parse_fixed("92233720368.54775808", DECIMALS), None);
    assert_eq!(parse_fixed("-92233720368.54775808", DECIMALS), Some(i64::MIN));
    assert_eq!(parse_fixed("-92233720368.54775809", DECIMALS), None);
    assert_eq!(parse_fixed("9e10", DECIMALS), Some(9_000_000_000_000_000_000));
    assert_eq!(parse_fixed("1e11", DECIMALS), None);
    assert_eq!(parse_fixed("1e400", DECIMALS), None);
    assert_eq!(parse_fixed("-1e400", DECIMALS), None);
    assert_eq!(parse_fixed("1e99999999999999999999999999", DECIMALS), None);
    assert_eq!(parse_fixed("1e-99999999999999999999999999", DECIMALS), None);
    assert_eq!(
        parse_fixed("99999999999999999999999999999999999999999999999999", DECIMALS),
        None
    );
    // exponents that a wrapping 64-bit counter would bring back into range (2^64 + 2, 2^64, ...)
    assert_eq!(parse_fixed("1e18446744073709551618", DECIMALS), None);
    assert_eq!(parse_fixed("1e18446744073709551616", DECIMALS), None);
    assert_eq!(parse_fixed("1e-18446744073709551616", DECIMALS), None);
    assert_eq!(parse_fixed("1e-18446744073709551608", DECIMALS), None);
    assert_eq!(parse_fixed("0e18446744073709551618", DECIMALS), Some(0));
    // more digits than u128 holds, but the value is small once the exponent is applied
    assert_eq!(
        parse_fixed("0.00000000000000000000000000000000000000000001e44", DECIMALS),
        Some(ONE)
    );
}

#[test]
fn scale_argument_is_the_number_of_decimals() {
    assert_eq!(parse_fixed("2", 0), Some(2));
    assert_eq!(parse_fixed("1.5", 0), None);
    assert_eq!(parse_fixed("15e-1", 0), None);
    assert_eq!(parse_fixed("1.5", 1), Some(15));
    assert_eq!(parse_fixed("0.001", 3), Some(1));
    assert_eq!(parse_fixed("0.001", 2), None);
    assert_eq!(parse_fixed("9223372036854775807", 0), Some(i64::MAX));
    assert_eq!(parse_fixed("9223372036854775808", 0), None);
    assert_eq!(parse_fixed("-9223372036854775808", 0), Some(i64::MIN));
    assert_eq!(parse_fixed("1", 18), Some(1_000_000_000_000_000_000));
    assert_eq!(parse_fixed("1", 19), None);
    assert_eq!(parse_fixed("0.0000000000000000001", 19), Some(1));
    assert_eq!(parse_fixed("0", u32::MAX), Some(0));
    assert_eq!(parse_fixed("1", u32::MAX), None);
    assert_eq!(parse_fixed("1e-4294967295", u32::MAX), Some(1));
}

#[test]
fn reference_matches_the_literal_cases() {
    // Keeps the oracle honest: it has to reproduce hand-checked answers before it judges anything.
    assert_eq!(reference("7e-8", 8), Some(7));
    assert_eq!(reference("-5.9e-7", 8), Some(-59));
    assert_eq!(reference("1E3", 8), Some(1000 * ONE));
    assert_eq!(reference("0.00013063357282821686", 8), None);
    assert_eq!(reference("100e-2", 8), Some(ONE));
    assert_eq!(reference("-92233720368.54775808", 8), Some(i64::MIN));
    assert_eq!(reference("92233720368.54775808", 8), None);
    assert_eq!(reference("1.2.3", 8), None);
    assert_eq!(reference("", 8), None);
    assert_eq!(reference(".", 8), None);
    assert_eq!(reference("1e", 8), None);
    assert_eq!(reference("-0.000", 8), Some(0));
    assert_eq!(reference("1e11", 8), None);
    assert_eq!(
        read_decimal("1e11", 8),
        Reading::Exact("10000000000000000000".to_string())
    );
    assert_eq!(read_decimal("-2.50", 1), Reading::Exact("-25".to_string()));
    assert_eq!(read_decimal("0.05", 1), Reading::Inexact);
    assert_eq!(read_decimal("5e-400", 8), Reading::Inexact);
    assert_eq!(read_decimal("1e400", 8), Reading::Huge);
    assert_eq!(read_decimal("0e400", 8), Reading::Exact("0".to_string()));
    assert_eq!(read_decimal("1e+-2", 8), Reading::NotANumber);
    assert_eq!(common::reference::<u64>("-1", 8), None);
    assert_eq!(common::reference::<u128>("4e30", 8), None);
    assert_eq!(common::reference::<i128>("-1e30", 8), Some(-10i128.pow(38)));
}

fn scale() -> impl Strategy<Value = u32> {
    prop_oneof![6 => Just(8u32), 3 => 0u32..=20, 1 => any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn agrees_with_reference_on_decimal_tokens(token in decimal_token(), scale in scale()) {
        prop_assert_eq!(parse_fixed(&token, scale), reference(&token, scale), "token {:?} scale {}", token, scale);
    }

    #[test]
    fn agrees_with_reference_on_number_like_noise(token in "[-+.eE0-9]{0,12}", scale in scale()) {
        prop_assert_eq!(parse_fixed(&token, scale), reference(&token, scale), "token {:?} scale {}", token, scale);
    }

    #[test]
    fn agrees_with_reference_on_arbitrary_text(token in "\\PC{0,8}") {
        prop_assert_eq!(parse_fixed(&token, DECIMALS), reference(&token, DECIMALS), "token {:?}", token);
    }

    /// Every raw value written in scientific notation reads back as itself.
    #[test]
    fn scientific_spelling_of_any_raw_value_reads_back(raw in any::<i64>(), extra_zeros in 0usize..6, upper in any::<bool>()) {
        let e = if upper { 'E' } else { 'e' };
        let token = format!("{raw}{}{e}-{}", "0".repeat(extra_zeros), 8 + extra_zeros);
        prop_assert_eq!(parse_fixed(&token, DECIMALS), Some(raw), "token {:?}", token);
    }
}
