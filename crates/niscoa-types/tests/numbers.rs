//! `Price`, `Qty`, `Notional`, `Amount`: raw access, decimal text in both directions, checked arithmetic.

mod common;

use std::collections::BTreeSet;
use std::str::FromStr;

use niscoa_types::{Amount, DECIMALS, FixedError, Notional, Price, Qty, parse_fixed};
use proptest::prelude::*;

const ONE: i64 = 100_000_000;

#[test]
fn raw_values_pass_through_unchanged() {
    const P: Price = Price::from_raw(-5);
    const Q: Qty = Qty::from_raw(6);
    const N: Notional = Notional::from_raw(-7);
    const A: Amount = Amount::from_raw(8);
    assert_eq!((P.raw(), Q.raw(), N.raw(), A.raw()), (-5i64, 6u64, -7i128, 8u128));
}

#[test]
fn constants_are_the_limits_of_the_raw_type() {
    assert_eq!(
        (Price::MIN.raw(), Price::ZERO.raw(), Price::MAX.raw()),
        (i64::MIN, 0, i64::MAX)
    );
    assert_eq!((Qty::ZERO.raw(), Qty::MAX.raw()), (0, u64::MAX));
    assert_eq!(
        (Notional::MIN.raw(), Notional::ZERO.raw(), Notional::MAX.raw()),
        (i128::MIN, 0, i128::MAX)
    );
    assert_eq!((Amount::ZERO.raw(), Amount::MAX.raw()), (0, u128::MAX));
    assert_eq!(Price::default(), Price::ZERO);
    assert_eq!(Qty::default(), Qty::ZERO);
    assert_eq!(Notional::default(), Notional::ZERO);
    assert_eq!(Amount::default(), Amount::ZERO);
}

#[test]
fn display_is_plain_decimal_with_trailing_zeros_trimmed() {
    let prices: &[(i64, &str)] = &[
        (43_782 * ONE, "43782"),
        (14_024_627, "0.14024627"),
        (7, "0.00000007"),
        (150_000_000, "1.5"),
        (0, "0"),
        (-50_000_000, "-0.5"),
        (-1, "-0.00000001"),
        (10, "0.0000001"),
        (1_000_000_000, "10"),
        (i64::MAX, "92233720368.54775807"),
        (i64::MIN, "-92233720368.54775808"),
    ];
    for (raw, want) in prices {
        assert_eq!(Price::from_raw(*raw).to_string(), *want, "raw {raw}");
    }
    assert_eq!(Qty::from_raw(100_000_000).to_string(), "1");
    assert_eq!(Qty::from_raw(125_000).to_string(), "0.00125");
    assert_eq!(Qty::from_raw(u64::MAX).to_string(), "184467440737.09551615");
    assert_eq!(Amount::from_raw(0).to_string(), "0");
    assert_eq!(
        Amount::from_raw(u128::MAX).to_string(),
        "3402823669209384634633746074317.68211455"
    );
    assert_eq!(Notional::from_raw(-250_000_000).to_string(), "-2.5");
    assert_eq!(
        Notional::from_raw(i128::MAX).to_string(),
        "1701411834604692317316873037158.84105727"
    );
    assert_eq!(
        Notional::from_raw(i128::MIN).to_string(),
        "-1701411834604692317316873037158.84105728"
    );
}

#[test]
fn display_honours_width_and_alignment() {
    let price = Price::from_raw(150_000_000);
    assert_eq!(format!("{price:>8}|"), "     1.5|");
    assert_eq!(format!("{price:<8}|"), "1.5     |");
    assert_eq!(
        format!("{price:8}|"),
        "     1.5|",
        "numbers right-align by default"
    );
    assert_eq!(format!("{:>8}|", Price::from_raw(-150_000_000)), "    -1.5|");
    assert_eq!(format!("{:>6}|", Qty::from_raw(50_000_000)), "   0.5|");
}

#[test]
fn parse_reads_decimal_text_exactly() {
    assert_eq!(Price::parse("43782"), Ok(Price::from_raw(43_782 * ONE)));
    assert_eq!(Price::parse("-0.5"), Ok(Price::from_raw(-50_000_000)));
    assert_eq!(Price::parse("7e-8"), Ok(Price::from_raw(7)));
    assert_eq!(Price::parse("92233720368.54775807"), Ok(Price::MAX));
    assert_eq!(Price::parse("-92233720368.54775808"), Ok(Price::MIN));
    assert_eq!(Qty::parse("0.00125"), Ok(Qty::from_raw(125_000)));
    assert_eq!(Qty::parse("184467440737.09551615"), Ok(Qty::MAX));
    assert_eq!(Amount::parse("1"), Ok(Amount::from_raw(100_000_000)));
    assert_eq!(
        Amount::parse("3402823669209384634633746074317.68211455"),
        Ok(Amount::MAX)
    );
    assert_eq!(Amount::parse("3e30"), Ok(Amount::from_raw(3 * 10u128.pow(38))));
    assert_eq!(
        Notional::parse("-1e30"),
        Ok(Notional::from_raw(-(10i128.pow(38))))
    );
    assert_eq!(Notional::parse("-2.5"), Ok(Notional::from_raw(-250_000_000)));
    assert_eq!(
        Notional::parse("1701411834604692317316873037158.84105727"),
        Ok(Notional::MAX)
    );
    assert_eq!(
        Notional::parse("-1701411834604692317316873037158.84105728"),
        Ok(Notional::MIN)
    );
}

#[test]
fn from_str_is_parse() {
    assert_eq!("1.5".parse::<Price>(), Ok(Price::from_raw(150_000_000)));
    assert_eq!(Qty::from_str("1.5"), Ok(Qty::from_raw(150_000_000)));
    assert_eq!("1.5".parse::<Notional>(), Ok(Notional::from_raw(150_000_000)));
    assert_eq!("1.5".parse::<Amount>(), Ok(Amount::from_raw(150_000_000)));
    assert_eq!("x".parse::<Price>(), Err(FixedError::Invalid));
}

#[test]
fn parse_reports_why_it_failed() {
    assert_eq!(Price::parse(""), Err(FixedError::Empty));
    assert_eq!(Price::parse("abc"), Err(FixedError::Invalid));
    assert_eq!(Price::parse("1.2.3"), Err(FixedError::Invalid));
    assert_eq!(Price::parse(" 1"), Err(FixedError::Invalid));
    assert_eq!(Price::parse("0.000000001"), Err(FixedError::Inexact));
    assert_eq!(Price::parse("1e-9"), Err(FixedError::Inexact));
    assert_eq!(Price::parse("92233720368.54775808"), Err(FixedError::Overflow));
    assert_eq!(Price::parse("-92233720368.54775809"), Err(FixedError::Overflow));
    assert_eq!(Price::parse("1e400"), Err(FixedError::Overflow));
    // An exponent of 2^64 + 2, and one that passes i64::MAX part-way through: still "too large",
    // never wrapped back into range.
    assert_eq!(Price::parse("1e18446744073709551618"), Err(FixedError::Overflow));
    assert_eq!(
        Price::parse("1e9223372036854775807999"),
        Err(FixedError::Overflow)
    );
    assert_eq!(Price::parse("1e-18446744073709551616"), Err(FixedError::Inexact));
    assert_eq!(
        Price::parse("1e-9223372036854775807999"),
        Err(FixedError::Inexact)
    );

    assert_eq!(Qty::parse("184467440737.09551616"), Err(FixedError::Overflow));
    assert_eq!(Qty::parse("-1"), Err(FixedError::Negative));
    assert_eq!(Qty::parse("-0.00000001"), Err(FixedError::Negative));
    assert_eq!(Qty::parse("0.000000001"), Err(FixedError::Inexact));

    assert_eq!(
        Amount::parse("3402823669209384634633746074317.68211456"),
        Err(FixedError::Overflow)
    );
    assert_eq!(Amount::parse("-5"), Err(FixedError::Negative));
    // 4 x 10^38 exceeds u128::MAX (about 3.4 x 10^38): the scaling multiplication itself overflows.
    assert_eq!(Amount::parse("4e30"), Err(FixedError::Overflow));
    assert_eq!(Notional::parse("4e30"), Err(FixedError::Overflow));
    assert_eq!(Notional::parse("2e30"), Err(FixedError::Overflow));
    assert_eq!(Notional::parse("-2e30"), Err(FixedError::Overflow));

    assert_eq!(
        Notional::parse("1701411834604692317316873037158.84105728"),
        Err(FixedError::Overflow)
    );
    assert_eq!(
        Notional::parse("-1701411834604692317316873037158.84105729"),
        Err(FixedError::Overflow)
    );
}

#[test]
fn negative_zero_is_zero_for_unsigned_types() {
    assert_eq!(Qty::parse("-0"), Ok(Qty::ZERO));
    assert_eq!(Amount::parse("-0.000"), Ok(Amount::ZERO));
}

#[test]
fn errors_explain_themselves() {
    for error in [
        FixedError::Empty,
        FixedError::Invalid,
        FixedError::Inexact,
        FixedError::Overflow,
        FixedError::Negative,
    ] {
        let text = error.to_string();
        assert!(!text.is_empty() && text.is_ascii(), "{error:?} -> {text:?}");
    }
    let messages: BTreeSet<String> = [
        FixedError::Empty,
        FixedError::Invalid,
        FixedError::Inexact,
        FixedError::Overflow,
        FixedError::Negative,
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    assert_eq!(messages.len(), 5, "each failure has its own message");
    let _: &dyn std::error::Error = &FixedError::Invalid;
}

#[test]
fn checked_arithmetic_refuses_to_wrap() {
    assert_eq!(
        Price::from_raw(1).checked_add(Price::from_raw(2)),
        Some(Price::from_raw(3))
    );
    assert_eq!(
        Price::from_raw(1).checked_sub(Price::from_raw(2)),
        Some(Price::from_raw(-1))
    );
    assert_eq!(Price::MAX.checked_add(Price::from_raw(1)), None);
    assert_eq!(Price::MIN.checked_sub(Price::from_raw(1)), None);
    assert_eq!(Price::MIN.checked_add(Price::from_raw(-1)), None);

    assert_eq!(
        Qty::from_raw(5).checked_add(Qty::from_raw(6)),
        Some(Qty::from_raw(11))
    );
    assert_eq!(
        Qty::from_raw(6).checked_sub(Qty::from_raw(5)),
        Some(Qty::from_raw(1))
    );
    assert_eq!(Qty::from_raw(5).checked_sub(Qty::from_raw(5)), Some(Qty::ZERO));
    assert_eq!(Qty::from_raw(5).checked_sub(Qty::from_raw(6)), None);
    assert_eq!(Qty::MAX.checked_add(Qty::from_raw(1)), None);

    assert_eq!(
        Amount::from_raw(5).checked_add(Amount::from_raw(6)),
        Some(Amount::from_raw(11))
    );
    assert_eq!(Amount::from_raw(5).checked_sub(Amount::from_raw(6)), None);
    assert_eq!(Amount::MAX.checked_add(Amount::from_raw(1)), None);

    assert_eq!(
        Notional::from_raw(5).checked_sub(Notional::from_raw(6)),
        Some(Notional::from_raw(-1))
    );
    assert_eq!(Notional::MAX.checked_add(Notional::from_raw(1)), None);
    assert_eq!(Notional::MIN.checked_sub(Notional::from_raw(1)), None);
}

#[test]
fn zero_and_sign_predicates() {
    assert!(
        Price::ZERO.is_zero() && Qty::ZERO.is_zero() && Notional::ZERO.is_zero() && Amount::ZERO.is_zero()
    );
    assert!(!Price::from_raw(1).is_zero() && !Qty::from_raw(1).is_zero());
    assert!(!Notional::from_raw(-1).is_zero() && !Amount::from_raw(1).is_zero());
    assert!(Price::from_raw(1).is_positive());
    assert!(!Price::ZERO.is_positive());
    assert!(!Price::from_raw(-1).is_positive());
}

#[test]
fn ordering_follows_the_number() {
    assert!(Price::from_raw(-1) < Price::ZERO && Price::ZERO < Price::from_raw(1));
    assert!(Qty::from_raw(1) < Qty::from_raw(2));
    assert_eq!(Qty::from_raw(3).min(Qty::from_raw(2)), Qty::from_raw(2));
    assert!(Notional::MIN < Notional::ZERO && Amount::ZERO < Amount::MAX);
}

#[test]
fn quantities_and_notionals_convert_to_ledger_amounts() {
    assert_eq!(Amount::from(Qty::from_raw(5)), Amount::from_raw(5));
    assert_eq!(Amount::from(Qty::MAX), Amount::from_raw(u128::from(u64::MAX)));
    assert_eq!(Amount::try_from(Notional::from_raw(5)), Ok(Amount::from_raw(5)));
    assert_eq!(Amount::try_from(Notional::ZERO), Ok(Amount::ZERO));
    assert_eq!(
        Amount::try_from(Notional::from_raw(-1)),
        Err(FixedError::Negative)
    );
    assert_eq!(Qty::try_from(Amount::from_raw(5)), Ok(Qty::from_raw(5)));
    assert_eq!(
        Qty::try_from(Amount::from_raw(u128::from(u64::MAX))),
        Ok(Qty::MAX)
    );
    assert_eq!(
        Qty::try_from(Amount::from_raw(u128::from(u64::MAX) + 1)),
        Err(FixedError::Overflow)
    );
}

/// Reference formatter that works on text only: pad the integer, insert the point, trim.
fn reference_display(negative: bool, magnitude: u128) -> String {
    let digits = format!("{magnitude:0>9}");
    let (int, frac) = digits.split_at(digits.len() - 8);
    let frac = frac.trim_end_matches('0');
    let sign = if negative && magnitude != 0 { "-" } else { "" };
    if frac.is_empty() {
        format!("{sign}{int}")
    } else {
        format!("{sign}{int}.{frac}")
    }
}

/// Canonical output: optional minus, no leading zeros, no exponent, no trailing zero after the point,
/// at most eight decimals, and never "-0".
fn is_canonical(text: &str) -> bool {
    let body = text.strip_prefix('-').unwrap_or(text);
    let (int, frac) = match body.split_once('.') {
        Some((int, frac)) => (int, Some(frac)),
        None => (body, None),
    };
    let int_ok =
        !int.is_empty() && int.bytes().all(|b| b.is_ascii_digit()) && (int == "0" || !int.starts_with('0'));
    let frac_ok = match frac {
        None => true,
        Some(f) => (1..=8).contains(&f.len()) && f.bytes().all(|b| b.is_ascii_digit()) && !f.ends_with('0'),
    };
    int_ok && frac_ok && text != "-0"
}

#[test]
fn canonical_check_rejects_the_shapes_it_names() {
    for good in ["0", "1", "-1", "10", "0.5", "-0.00000001", "92233720368.54775807"] {
        assert!(is_canonical(good), "{good}");
    }
    for bad in [
        "",
        "-0",
        "01",
        "1.",
        "1.50",
        ".5",
        "1e3",
        "0.000000001",
        "+1",
        "1.5.5",
        "--1",
    ] {
        assert!(!is_canonical(bad), "{bad}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn price_text_round_trips(raw in any::<i64>()) {
        let price = Price::from_raw(raw);
        let text = price.to_string();
        prop_assert!(is_canonical(&text), "{}", text);
        prop_assert_eq!(&text, &reference_display(raw < 0, u128::from(raw.unsigned_abs())));
        prop_assert_eq!(Price::parse(&text), Ok(price));
        prop_assert_eq!(text.parse::<Price>(), Ok(price));
        prop_assert_eq!(parse_fixed(&text, DECIMALS), Some(raw));
    }

    #[test]
    fn qty_text_round_trips(raw in any::<u64>()) {
        let qty = Qty::from_raw(raw);
        let text = qty.to_string();
        prop_assert!(is_canonical(&text), "{}", text);
        prop_assert_eq!(&text, &reference_display(false, u128::from(raw)));
        prop_assert_eq!(Qty::parse(&text), Ok(qty));
    }

    #[test]
    fn notional_text_round_trips(raw in any::<i128>()) {
        let notional = Notional::from_raw(raw);
        let text = notional.to_string();
        prop_assert!(is_canonical(&text), "{}", text);
        prop_assert_eq!(&text, &reference_display(raw < 0, raw.unsigned_abs()));
        prop_assert_eq!(Notional::parse(&text), Ok(notional));
    }

    #[test]
    fn amount_text_round_trips(raw in any::<u128>()) {
        let amount = Amount::from_raw(raw);
        let text = amount.to_string();
        prop_assert!(is_canonical(&text), "{}", text);
        prop_assert_eq!(&text, &reference_display(false, raw));
        prop_assert_eq!(Amount::parse(&text), Ok(amount));
    }

    /// Every type reads exactly the tokens the text-based oracle says fit its raw integer.
    #[test]
    fn parse_agrees_with_reference_for_every_width(token in common::decimal_token()) {
        prop_assert_eq!(Price::parse(&token).ok().map(Price::raw), common::reference::<i64>(&token, DECIMALS), "{:?}", token);
        prop_assert_eq!(Qty::parse(&token).ok().map(Qty::raw), common::reference::<u64>(&token, DECIMALS), "{:?}", token);
        prop_assert_eq!(Notional::parse(&token).ok().map(Notional::raw), common::reference::<i128>(&token, DECIMALS), "{:?}", token);
        prop_assert_eq!(Amount::parse(&token).ok().map(Amount::raw), common::reference::<u128>(&token, DECIMALS), "{:?}", token);
    }

    /// Small values dominate real use; `any` almost never produces them.
    #[test]
    fn small_values_round_trip(raw in -2_000_000_000i64..2_000_000_000) {
        let text = Price::from_raw(raw).to_string();
        prop_assert!(is_canonical(&text), "{}", text);
        prop_assert_eq!(Price::parse(&text), Ok(Price::from_raw(raw)));
        if raw >= 0 {
            prop_assert_eq!(Qty::parse(&text), Ok(Qty::from_raw(raw as u64)));
            prop_assert_eq!(Amount::parse(&text), Ok(Amount::from_raw(raw as u128)));
        }
    }

    #[test]
    fn checked_add_and_sub_match_wide_arithmetic(a in any::<i64>(), b in any::<i64>(), c in any::<u64>(), d in any::<u64>()) {
        let wide_sum = i128::from(a) + i128::from(b);
        let wide_diff = i128::from(a) - i128::from(b);
        prop_assert_eq!(Price::from_raw(a).checked_add(Price::from_raw(b)).map(Price::raw), i64::try_from(wide_sum).ok());
        prop_assert_eq!(Price::from_raw(a).checked_sub(Price::from_raw(b)).map(Price::raw), i64::try_from(wide_diff).ok());
        let wide_sum = i128::from(c) + i128::from(d);
        let wide_diff = i128::from(c) - i128::from(d);
        prop_assert_eq!(Qty::from_raw(c).checked_add(Qty::from_raw(d)).map(Qty::raw), u64::try_from(wide_sum).ok());
        prop_assert_eq!(Qty::from_raw(c).checked_sub(Qty::from_raw(d)).map(Qty::raw), u64::try_from(wide_diff).ok());
    }
}
