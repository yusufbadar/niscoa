//! Number tokens as a venue sends them: signed amounts whose sign is the side (`Qty::parse_signed`), and
//! totals a venue computed in floating point, which carry digits below the scale (`parse_rounded`,
//! `parse_fixed_rounded`). Literal tokens come from live Bitfinex frames (research brief, sections 2,
//! 3 and 5).

mod common;

use common::{Reading, decimal_token, read_decimal_rounded, reference_rounded};
use niscoa_types::{
    Amount, DECIMALS, FixedError, Notional, Price, Qty, Rounding, parse_fixed, parse_fixed_rounded,
};
use proptest::prelude::*;

const MODES: [Rounding; 3] = [Rounding::Down, Rounding::Up, Rounding::HalfEven];

fn rounding() -> impl Strategy<Value = Rounding> {
    prop_oneof![Just(Rounding::Down), Just(Rounding::Up), Just(Rounding::HalfEven)]
}

// ---- signed amounts ------------------------------------------------------------------------------

#[test]
fn signed_amount_splits_into_sign_and_magnitude() {
    let cases: &[(&str, bool, u64)] = &[
        // raw-book and trade amounts: negative is an ask, or a trade whose taker sold
        ("0.14024627", false, 14_024_627),
        ("-0.08760772", true, 8_760_772),
        ("-0.000069", true, 6_900),
        ("-1.1393", true, 113_930_000),
        // the delete markers
        ("1", false, 100_000_000),
        ("-1", true, 100_000_000),
        // exponent spellings
        ("-0.00012", true, 12_000),
        ("1e-7", false, 10),
        ("3.5E-05", false, 3_500),
        ("-5.9e-7", true, 59),
        ("7e-8", false, 7),
        ("-1E3", true, 100_000_000_000),
        ("2.5e+2", false, 25_000_000_000),
        ("43210.5", false, 4_321_050_000_000),
    ];
    for (token, negative, raw) in cases {
        assert_eq!(
            Qty::parse_signed(token),
            Ok((*negative, Qty::from_raw(*raw))),
            "token {token:?}"
        );
    }
}

#[test]
fn signed_zero_is_never_negative() {
    for token in ["0", "-0", "-0.0", "0.000", "-0e5", "-0.0E-3", "+0"] {
        assert_eq!(
            Qty::parse_signed(token),
            Ok((false, Qty::ZERO)),
            "token {token:?}"
        );
    }
}

#[test]
fn signed_amount_covers_the_whole_quantity_range_on_both_sides() {
    assert_eq!(Qty::parse_signed("184467440737.09551615"), Ok((false, Qty::MAX)));
    assert_eq!(Qty::parse_signed("-184467440737.09551615"), Ok((true, Qty::MAX)));
    assert_eq!(
        Qty::parse_signed("184467440737.09551616"),
        Err(FixedError::Overflow)
    );
    assert_eq!(
        Qty::parse_signed("-184467440737.09551616"),
        Err(FixedError::Overflow)
    );
    assert_eq!(Qty::parse_signed("-1e12"), Err(FixedError::Overflow));
    assert_eq!(Qty::parse_signed("-1e400"), Err(FixedError::Overflow));
    // Past u128 as well: the digits themselves do not fit.
    assert_eq!(
        Qty::parse_signed("-99999999999999999999999999999999999999999999999999"),
        Err(FixedError::Overflow)
    );
}

#[test]
fn signed_amount_never_rounds() {
    for token in [
        "0.000000001",
        "-0.000000001",
        "-1e-9",
        "-0.123456789",
        "0.06831744000000001",
    ] {
        assert_eq!(
            Qty::parse_signed(token),
            Err(FixedError::Inexact),
            "token {token:?}"
        );
    }
}

#[test]
fn signed_amount_rejects_anything_that_is_not_one_number() {
    assert_eq!(Qty::parse_signed(""), Err(FixedError::Empty));
    for token in [
        "-",
        "+",
        ".",
        "--1",
        "-+1",
        " -1",
        "-1 ",
        "- 1",
        "x-1",
        "-1x",
        "-1,5",
        "-1e",
        "-1e-",
        "-e5",
        "\"-1\"",
        "[-1]",
        "null",
        "true",
        "NaN",
        "-Infinity",
        "-0x10",
        "-1\n",
        "\t-1",
    ] {
        assert_eq!(
            Qty::parse_signed(token),
            Err(FixedError::Invalid),
            "token {token:?}"
        );
    }
}

// ---- rounded reads -------------------------------------------------------------------------------

#[test]
fn float_sum_volumes_round_to_the_scale() {
    // Candle and ticker volumes are sums a venue made in floating point.
    let cases: &[(&str, u128)] = &[
        ("0.06831744000000001", 6_831_744),
        ("17.603487480000002", 1_760_348_748),
        ("2635505434.3838425", 263_550_543_438_384_250),
        ("8546.80672249", 854_680_672_249),
        ("309.52198175", 30_952_198_175),
    ];
    for (token, raw) in cases {
        assert_eq!(
            Amount::parse_rounded(token, Rounding::HalfEven),
            Ok(Amount::from_raw(*raw)),
            "token {token:?}"
        );
    }
    // The exact reader still refuses the first two.
    assert_eq!(Amount::parse("0.06831744000000001"), Err(FixedError::Inexact));
    assert_eq!(Amount::parse("17.603487480000002"), Err(FixedError::Inexact));
}

#[test]
fn each_mode_resolves_the_dropped_digits_its_own_way() {
    // (token, down, up, half-even), as raw counts of 10^-8
    let cases: &[(&str, i64, i64, i64)] = &[
        ("0.000000001", 0, 1, 0),
        ("0.000000004999", 0, 1, 0),
        ("0.000000005", 0, 1, 0), // tie: 0 is even
        ("0.0000000050000000001", 0, 1, 1),
        ("0.000000006", 0, 1, 1),
        ("0.000000015", 1, 2, 2), // tie: 1 is odd
        ("0.000000025", 2, 3, 2), // tie: 2 is even
        ("0.0000000249999999", 2, 3, 2),
        ("0.0000000250000001", 2, 3, 3),
        ("0.00013063357282821686", 13_063, 13_064, 13_063),
        ("0.123456789", 12_345_678, 12_345_679, 12_345_679),
        ("1.000000001", 100_000_000, 100_000_001, 100_000_000),
        ("0.999999995", 99_999_999, 100_000_000, 100_000_000), // tie carries into the integer part
        ("9.999999999", 999_999_999, 1_000_000_000, 1_000_000_000),
        // exponent spellings of the same situations
        ("5e-9", 0, 1, 0),
        ("15e-9", 1, 2, 2),
        ("2.5e-8", 2, 3, 2),
        ("3.5E-8", 3, 4, 4),
        ("123456789e-16", 1, 2, 1),
        ("123456789e-17", 0, 1, 0),
        ("9.99999999999e-9", 0, 1, 1),
        ("0.5e-8", 0, 1, 0),
        ("1500e-11", 1, 2, 2),
        ("00000.000000015", 1, 2, 2),
        // far below the scale: nothing left but the fact that it is not zero
        ("1e-400", 0, 1, 0),
        ("9e-400", 0, 1, 0),
        ("5e-10", 0, 1, 0),
        ("1e-99999999999999999999999999", 0, 1, 0),
        ("1e-18446744073709551616", 0, 1, 0),
    ];
    for (token, down, up, half_even) in cases {
        for (mode, want) in [
            (Rounding::Down, down),
            (Rounding::Up, up),
            (Rounding::HalfEven, half_even),
        ] {
            assert_eq!(
                Price::parse_rounded(token, mode),
                Ok(Price::from_raw(*want)),
                "token {token:?} {mode:?}"
            );
            assert_eq!(
                parse_fixed_rounded(token, DECIMALS, mode),
                Some(*want),
                "token {token:?} {mode:?}"
            );
            // Rounding acts on the magnitude: a negative value is the mirror image.
            assert_eq!(
                Price::parse_rounded(&format!("-{token}"), mode),
                Ok(Price::from_raw(-*want)),
                "token -{token:?} {mode:?}"
            );
            assert_eq!(
                Notional::parse_rounded(&format!("-{token}"), mode),
                Ok(Notional::from_raw(-i128::from(*want))),
                "token -{token:?} {mode:?}"
            );
            assert_eq!(
                Qty::parse_rounded(token, mode),
                Ok(Qty::from_raw(*want as u64)),
                "token {token:?} {mode:?}"
            );
            assert_eq!(
                Amount::parse_rounded(token, mode),
                Ok(Amount::from_raw(*want as u128)),
                "token {token:?} {mode:?}"
            );
        }
    }
}

#[test]
fn exact_tokens_are_not_touched_by_rounding() {
    for mode in MODES {
        assert_eq!(
            Price::parse_rounded("43782.5", mode),
            Ok(Price::from_raw(4_378_250_000_000))
        );
        assert_eq!(Price::parse_rounded("-7e-8", mode), Ok(Price::from_raw(-7)));
        assert_eq!(
            Qty::parse_rounded("1.50000000000", mode),
            Ok(Qty::from_raw(150_000_000))
        );
        assert_eq!(Qty::parse_rounded("100e-10", mode), Ok(Qty::from_raw(1)));
        assert_eq!(
            Amount::parse_rounded("3e30", mode),
            Ok(Amount::from_raw(3 * 10u128.pow(38)))
        );
        assert_eq!(Notional::parse_rounded("-0", mode), Ok(Notional::ZERO));
        assert_eq!(Price::parse_rounded("92233720368.54775807", mode), Ok(Price::MAX));
        assert_eq!(
            Price::parse_rounded("-92233720368.54775808", mode),
            Ok(Price::MIN)
        );
        assert_eq!(Qty::parse_rounded("184467440737.09551615", mode), Ok(Qty::MAX));
        assert_eq!(
            Amount::parse_rounded("3402823669209384634633746074317.68211455", mode),
            Ok(Amount::MAX)
        );
    }
}

#[test]
fn unsigned_types_refuse_negative_numbers_even_when_they_round_to_zero() {
    for mode in MODES {
        assert_eq!(
            Qty::parse_rounded("-0.000000015", mode),
            Err(FixedError::Negative)
        );
        assert_eq!(Qty::parse_rounded("-1e-9", mode), Err(FixedError::Negative));
        assert_eq!(Amount::parse_rounded("-1e-400", mode), Err(FixedError::Negative));
        assert_eq!(Amount::parse_rounded("-2.5", mode), Err(FixedError::Negative));
        // Zero written with a minus sign is zero, as it is for `parse`.
        assert_eq!(Qty::parse_rounded("-0", mode), Ok(Qty::ZERO));
        assert_eq!(Amount::parse_rounded("-0.000", mode), Ok(Amount::ZERO));
        // Signed types take the same tokens.
        assert_eq!(Price::parse_rounded("-1e-9", Rounding::Down), Ok(Price::ZERO));
        assert_eq!(
            Notional::parse_rounded("-1e-400", Rounding::Up),
            Ok(Notional::from_raw(-1))
        );
    }
}

#[test]
fn rounding_up_past_the_end_of_the_range_is_an_overflow() {
    use FixedError::Overflow;
    use Rounding::{Down, HalfEven, Up};

    // Price: i64. The largest raw value is odd, so a tie goes up and out of range.
    assert_eq!(
        Price::parse_rounded("92233720368.547758075", Down),
        Ok(Price::MAX)
    );
    assert_eq!(
        Price::parse_rounded("92233720368.547758075", HalfEven),
        Err(Overflow)
    );
    assert_eq!(
        Price::parse_rounded("92233720368.547758071", HalfEven),
        Ok(Price::MAX)
    );
    assert_eq!(Price::parse_rounded("92233720368.547758071", Up), Err(Overflow));
    // The negative end reaches one further.
    assert_eq!(
        Price::parse_rounded("-92233720368.547758075", HalfEven),
        Ok(Price::MIN)
    );
    assert_eq!(
        Price::parse_rounded("-92233720368.547758081", Down),
        Ok(Price::MIN)
    );
    assert_eq!(Price::parse_rounded("-92233720368.547758081", Up), Err(Overflow));

    assert_eq!(Qty::parse_rounded("184467440737.095516151", Down), Ok(Qty::MAX));
    assert_eq!(Qty::parse_rounded("184467440737.095516151", Up), Err(Overflow));
    assert_eq!(
        Qty::parse_rounded("184467440737.095516155", HalfEven),
        Err(Overflow)
    );

    let amount_max = "3402823669209384634633746074317.68211455";
    assert_eq!(
        Amount::parse_rounded(&format!("{amount_max}4"), HalfEven),
        Ok(Amount::MAX)
    );
    assert_eq!(
        Amount::parse_rounded(&format!("{amount_max}5"), HalfEven),
        Err(Overflow)
    );
    assert_eq!(
        Amount::parse_rounded(&format!("{amount_max}1"), Up),
        Err(Overflow)
    );

    let notional_max = "1701411834604692317316873037158.84105727";
    assert_eq!(
        Notional::parse_rounded(&format!("{notional_max}9"), Down),
        Ok(Notional::MAX)
    );
    assert_eq!(
        Notional::parse_rounded(&format!("{notional_max}5"), HalfEven),
        Err(Overflow)
    );
    assert_eq!(
        Notional::parse_rounded(&format!("-{notional_max}5"), HalfEven),
        Ok(Notional::MIN)
    );

    for mode in MODES {
        assert_eq!(Price::parse_rounded("1e11", mode), Err(Overflow));
        assert_eq!(Price::parse_rounded("1e400", mode), Err(Overflow));
        assert_eq!(Amount::parse_rounded("4e30", mode), Err(Overflow));
        // More digits than u128 holds, and the last one is below the scale.
        assert_eq!(
            Amount::parse_rounded(
                "99999999999999999999999999999999999999999999999999.000000001",
                mode
            ),
            Err(Overflow)
        );
    }
}

#[test]
fn rounded_reads_reject_anything_that_is_not_a_decimal_number() {
    for mode in MODES {
        assert_eq!(Price::parse_rounded("", mode), Err(FixedError::Empty));
        for token in [
            " ",
            "-",
            ".",
            "abc",
            "1.2.3",
            " 1.000000001",
            "1.000000001 ",
            "1.000000001x",
            "x1.000000001",
            "1e",
            "1e-",
            "1.5e-9e1",
            "0x10",
            "NaN",
            "inf",
            "null",
            "\"1.000000001\"",
        ] {
            assert_eq!(
                Price::parse_rounded(token, mode),
                Err(FixedError::Invalid),
                "token {token:?}"
            );
            assert_eq!(
                parse_fixed_rounded(token, DECIMALS, mode),
                None,
                "token {token:?}"
            );
        }
        assert_eq!(parse_fixed_rounded("", DECIMALS, mode), None);
    }
}

#[test]
fn rounded_read_at_another_scale() {
    use Rounding::{Down, HalfEven, Up};

    // A relative change written as a fraction, read as basis points (four decimals).
    assert_eq!(parse_fixed_rounded("-0.07816479", 4, HalfEven), Some(-782));
    assert_eq!(parse_fixed_rounded("-0.07936671", 4, HalfEven), Some(-794));
    assert_eq!(parse_fixed_rounded("0.0123", 4, HalfEven), Some(123));
    assert_eq!(parse_fixed_rounded("0.00005", 4, HalfEven), Some(0));
    assert_eq!(parse_fixed_rounded("0.00015", 4, HalfEven), Some(2));
    assert_eq!(parse_fixed_rounded("0.00025", 4, HalfEven), Some(2));
    assert_eq!(parse_fixed_rounded("-0.00015", 4, Down), Some(-1));
    assert_eq!(parse_fixed_rounded("-0.00015", 4, Up), Some(-2));

    // Whole numbers.
    assert_eq!(parse_fixed_rounded("0.5", 0, HalfEven), Some(0));
    assert_eq!(parse_fixed_rounded("1.5", 0, HalfEven), Some(2));
    assert_eq!(parse_fixed_rounded("2.5", 0, HalfEven), Some(2));
    assert_eq!(parse_fixed_rounded("2.5", 0, Up), Some(3));
    assert_eq!(parse_fixed_rounded("2.5", 0, Down), Some(2));
    assert_eq!(parse_fixed_rounded("-2.5", 0, Down), Some(-2));
    assert_eq!(parse_fixed_rounded("-2.5", 0, Up), Some(-3));
    assert_eq!(parse_fixed_rounded("-0.4", 0, Down), Some(0));
    assert_eq!(parse_fixed_rounded("25e-1", 0, HalfEven), Some(2));

    // Range is exactly i64, after rounding.
    assert_eq!(
        parse_fixed_rounded("9223372036854775807.4", 0, HalfEven),
        Some(i64::MAX)
    );
    assert_eq!(parse_fixed_rounded("9223372036854775807.5", 0, HalfEven), None);
    assert_eq!(
        parse_fixed_rounded("9223372036854775807.5", 0, Down),
        Some(i64::MAX)
    );
    assert_eq!(
        parse_fixed_rounded("-9223372036854775808.5", 0, HalfEven),
        Some(i64::MIN)
    );
    assert_eq!(parse_fixed_rounded("-9223372036854775808.5", 0, Up), None);
    assert_eq!(parse_fixed_rounded("1e30", 4, HalfEven), None);

    // Extreme scales behave like `parse_fixed`.
    assert_eq!(parse_fixed_rounded("1e-4294967296", u32::MAX, HalfEven), Some(0));
    assert_eq!(parse_fixed_rounded("5e-4294967296", u32::MAX, HalfEven), Some(0));
    assert_eq!(parse_fixed_rounded("6e-4294967296", u32::MAX, HalfEven), Some(1));
    assert_eq!(parse_fixed_rounded("1e-4294967295", u32::MAX, Down), Some(1));
}

#[test]
fn rounding_reference_matches_the_literal_cases() {
    // Keeps the oracle honest before it judges anything.
    use Rounding::{Down, HalfEven, Up};

    let exact = |digits: &str| Reading::Exact(digits.to_string());
    assert_eq!(read_decimal_rounded("0.000000015", 8, Down), exact("1"));
    assert_eq!(read_decimal_rounded("0.000000015", 8, Up), exact("2"));
    assert_eq!(read_decimal_rounded("0.000000015", 8, HalfEven), exact("2"));
    assert_eq!(read_decimal_rounded("0.000000025", 8, HalfEven), exact("2"));
    assert_eq!(
        read_decimal_rounded("0.0000000250000001", 8, HalfEven),
        exact("3")
    );
    assert_eq!(read_decimal_rounded("0.000000005", 8, HalfEven), exact("0"));
    assert_eq!(read_decimal_rounded("0.0000000005", 8, HalfEven), exact("0"));
    assert_eq!(read_decimal_rounded("0.0000000005", 8, Up), exact("1"));
    assert_eq!(read_decimal_rounded("1e-400", 8, Up), exact("1"));
    assert_eq!(
        read_decimal_rounded("1e-99999999999999999999999999999999", 8, HalfEven),
        exact("0")
    );
    assert_eq!(
        read_decimal_rounded("0.06831744000000001", 8, HalfEven),
        exact("6831744")
    );
    assert_eq!(read_decimal_rounded("-0.07816479", 4, HalfEven), exact("-782"));
    assert_eq!(read_decimal_rounded("-2.5", 0, Up), exact("-3"));
    assert_eq!(read_decimal_rounded("-1e-9", 8, Down), exact("-0"));
    assert_eq!(read_decimal_rounded("1.5", 8, Up), exact("150000000"));
    assert_eq!(read_decimal_rounded("1.2.3", 8, Up), Reading::NotANumber);
    assert_eq!(read_decimal_rounded("1e400", 8, Down), Reading::Huge);
    // "-0" is zero for a signed integer and not a number for an unsigned one.
    assert_eq!(reference_rounded::<i64>("-1e-9", 8, Down), Some(0));
    assert_eq!(reference_rounded::<u64>("-1e-9", 8, Down), None);
    assert_eq!(reference_rounded::<u64>("-0", 8, Down), Some(0));
    assert_eq!(
        reference_rounded::<i64>("9223372036854775807.5", 0, HalfEven),
        None
    );
    assert_eq!(
        reference_rounded::<i64>("-9223372036854775808.5", 0, HalfEven),
        Some(i64::MIN)
    );
}

fn scale() -> impl Strategy<Value = u32> {
    prop_oneof![6 => Just(8u32), 3 => 0u32..=20, 1 => any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn signed_amount_reads_back_any_quantity_on_either_side(raw in any::<u64>(), negative in any::<bool>()) {
        let qty = Qty::from_raw(raw);
        let token = format!("{}{qty}", if negative { "-" } else { "" });
        prop_assert_eq!(Qty::parse_signed(&token), Ok((negative && raw != 0, qty)), "token {:?}", token);
    }

    /// The sign is split off and nothing else changes: the magnitude is what `Qty::parse` reads.
    #[test]
    fn signed_amount_is_the_unsigned_reader_plus_a_sign(body in decimal_token()) {
        let unsigned = body.trim_start_matches(['+', '-']);
        prop_assume!(!unsigned.is_empty());
        let magnitude = Qty::parse(unsigned);
        prop_assert_eq!(
            Qty::parse_signed(unsigned),
            magnitude.map(|qty| (false, qty)),
            "token {:?}", unsigned
        );
        prop_assert_eq!(
            Qty::parse_signed(&format!("-{unsigned}")),
            magnitude.map(|qty| (!qty.is_zero(), qty)),
            "token -{:?}", unsigned
        );
    }

    #[test]
    fn rounded_read_agrees_with_reference_on_decimal_tokens(token in decimal_token(), scale in scale(), mode in rounding()) {
        prop_assert_eq!(
            parse_fixed_rounded(&token, scale, mode),
            reference_rounded::<i64>(&token, scale, mode),
            "token {:?} scale {} {:?}", token, scale, mode
        );
    }

    #[test]
    fn rounded_read_agrees_with_reference_on_number_like_noise(token in "[-+.eE0-9]{0,12}", scale in scale(), mode in rounding()) {
        prop_assert_eq!(
            parse_fixed_rounded(&token, scale, mode),
            reference_rounded::<i64>(&token, scale, mode),
            "token {:?} scale {} {:?}", token, scale, mode
        );
    }

    #[test]
    fn rounded_read_agrees_with_reference_for_every_width(token in decimal_token(), mode in rounding()) {
        prop_assert_eq!(Price::parse_rounded(&token, mode).ok().map(Price::raw), reference_rounded::<i64>(&token, DECIMALS, mode), "{:?}", token);
        prop_assert_eq!(Qty::parse_rounded(&token, mode).ok().map(Qty::raw), reference_rounded::<u64>(&token, DECIMALS, mode), "{:?}", token);
        prop_assert_eq!(Notional::parse_rounded(&token, mode).ok().map(Notional::raw), reference_rounded::<i128>(&token, DECIMALS, mode), "{:?}", token);
        prop_assert_eq!(Amount::parse_rounded(&token, mode).ok().map(Amount::raw), reference_rounded::<u128>(&token, DECIMALS, mode), "{:?}", token);
    }

    /// Whatever the exact reader accepts, the rounded readers return unchanged.
    #[test]
    fn rounding_never_changes_an_exact_token(token in decimal_token(), scale in scale(), mode in rounding()) {
        if let Some(exact) = parse_fixed(&token, scale) {
            prop_assert_eq!(parse_fixed_rounded(&token, scale, mode), Some(exact), "token {:?} scale {}", token, scale);
        }
        if let Ok(exact) = Amount::parse(&token) {
            prop_assert_eq!(Amount::parse_rounded(&token, mode), Ok(exact), "token {:?}", token);
        }
    }

    /// A raw value with extra digits appended below the scale: the extra digits alone decide the result.
    #[test]
    fn extra_digits_below_the_scale_decide_the_rounding(raw in any::<u64>(), extra in "[0-9]{0,6}[1-9]") {
        // `extra` ends in a non-zero digit, so neither spelling is exact.
        let qty = Qty::from_raw(raw);
        let (int, frac) = (raw / 100_000_000, raw % 100_000_000);
        let plain = format!("{int}.{frac:08}{extra}");
        let scientific = format!("{int}{frac:08}{extra}E-{}", 8 + extra.len());

        // Equal-length digit strings compare like the numbers they spell.
        let half = format!("5{}", "0".repeat(extra.len() - 1));
        let down = Some(qty);
        let up = qty.checked_add(Qty::from_raw(1));
        let half_even = if extra > half || (extra == half && raw % 2 == 1) { up } else { down };

        for token in [&plain, &scientific] {
            prop_assert_eq!(Qty::parse(token), Err(FixedError::Inexact), "token {:?}", token);
            prop_assert_eq!(Qty::parse_rounded(token, Rounding::Down).ok(), down, "token {:?}", token);
            prop_assert_eq!(Qty::parse_rounded(token, Rounding::Up).ok(), up, "token {:?}", token);
            prop_assert_eq!(Qty::parse_rounded(token, Rounding::HalfEven).ok(), half_even, "token {:?}", token);
        }
    }

    /// Down and Up bracket the value one unit apart, and HalfEven picks one of the two.
    #[test]
    fn modes_bracket_the_value(token in decimal_token(), scale in scale()) {
        let down = parse_fixed_rounded(&token, scale, Rounding::Down);
        let up = parse_fixed_rounded(&token, scale, Rounding::Up);
        let half_even = parse_fixed_rounded(&token, scale, Rounding::HalfEven);
        if let (Some(down), Some(up)) = (down, up) {
            let gap = i128::from(up.unsigned_abs()) - i128::from(down.unsigned_abs());
            prop_assert!(gap == 0 || gap == 1, "token {:?}: down {} up {}", token, down, up);
            prop_assert!(half_even == Some(down) || half_even == Some(up), "token {:?}", token);
            prop_assert_eq!(gap == 0, parse_fixed(&token, scale).is_some(), "token {:?}", token);
        }
    }
}
