//! Shared test oracle: a slow decimal reader that works on text, and strategies for awkward tokens.
//!
//! The oracle never accumulates a number digit by digit. It splits the token by hand, moves the decimal
//! point as text, and only then asks the standard library to read the resulting integer.
#![allow(dead_code)]

use niscoa_types::Rounding;
use proptest::prelude::*;

/// What a decimal token denotes once scaled by `10^scale`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
    /// Not in the grammar `[+-] digits [. digits] [(e|E) [+-] digits]`.
    NotANumber,
    /// A number, but not a whole count of `10^-scale`.
    Inexact,
    /// A number too large for any 128-bit type; its digits are not materialised.
    Huge,
    /// The exact scaled integer: optional `-`, then digits without leading zeros (`"0"` for zero).
    Exact(String),
}

fn split_sign(s: &str) -> (bool, &str) {
    match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    }
}

fn all_digits(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_digit())
}

pub fn read_decimal(token: &str, scale: u32) -> Reading {
    let (negative, rest) = split_sign(token);
    let (mantissa, exponent) = match rest.find(['e', 'E']) {
        Some(i) => (&rest[..i], Some(&rest[i + 1..])),
        None => (rest, None),
    };
    let exponent: i128 = match exponent {
        None => 0,
        Some(text) => {
            let (exp_negative, digits) = split_sign(text);
            if digits.is_empty() || !all_digits(digits) {
                return Reading::NotANumber;
            }
            let significant = digits.trim_start_matches('0');
            // Anything this large behaves the same as "astronomically large".
            let magnitude: i128 = if significant.len() > 30 {
                10i128.pow(30)
            } else {
                significant.parse().unwrap_or(0)
            };
            if exp_negative { -magnitude } else { magnitude }
        }
    };
    let (int, frac) = match mantissa.find('.') {
        Some(i) => (&mantissa[..i], &mantissa[i + 1..]),
        None => (mantissa, ""),
    };
    if (int.is_empty() && frac.is_empty()) || !all_digits(int) || !all_digits(frac) {
        return Reading::NotANumber;
    }

    // value = digits x 10^(exponent - frac.len()); the wanted integer is value x 10^scale.
    let digits = format!("{int}{frac}");
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return Reading::Exact("0".to_string());
    }
    let shift = exponent - frac.len() as i128 + i128::from(scale);
    let scaled = if shift >= 0 {
        if shift > 60 {
            return Reading::Huge;
        }
        format!("{significant}{}", "0".repeat(shift as usize))
    } else {
        let cut = shift.unsigned_abs();
        if cut >= significant.len() as u128 {
            return Reading::Inexact;
        }
        let (keep, dropped) = significant.split_at(significant.len() - cut as usize);
        if dropped.bytes().any(|b| b != b'0') {
            return Reading::Inexact;
        }
        keep.to_string()
    };
    if scaled.len() > 60 {
        return Reading::Huge;
    }
    Reading::Exact(if negative { format!("-{scaled}") } else { scaled })
}

/// The scaled value as the integer type `T`, or `None` when the token is not exactly representable.
/// Range checking is the standard library's: `"-5".parse::<u64>()` and out-of-range digits both fail.
pub fn reference<T: std::str::FromStr>(token: &str, scale: u32) -> Option<T> {
    match read_decimal(token, scale) {
        Reading::Exact(digits) => digits.parse().ok(),
        Reading::NotANumber | Reading::Inexact | Reading::Huge => None,
    }
}

/// What a decimal token denotes once scaled by `10^scale` and rounded to a whole number.
///
/// Same text-only approach as [`read_decimal`], which decides everything except the inexact case. There
/// the scaled value is written out as `keep.dropped` and `dropped` is compared with one half as text.
/// A negative value that rounds to zero is reported as `"-0"`: the standard library reads that as zero
/// for signed integers and refuses it for unsigned ones, which is the rule the crate documents.
pub fn read_decimal_rounded(token: &str, scale: u32, rounding: Rounding) -> Reading {
    match read_decimal(token, scale) {
        Reading::Inexact => {}
        settled => return settled,
    }
    // The token is in the grammar and has non-zero digits below the scale.
    let (negative, rest) = split_sign(token);
    let (mantissa, exponent) = match rest.find(['e', 'E']) {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    let (exp_negative, exp_digits) = split_sign(exponent);
    let exp_digits = exp_digits.trim_start_matches('0');
    // An exponent this long is negative here (a positive one would be exact or huge), and it puts every
    // digit far below the scale.
    let exponent: i128 = if exp_digits.len() > 30 {
        -(10i128.pow(30))
    } else {
        let magnitude: i128 = exp_digits.parse().unwrap_or(0);
        if exp_negative { -magnitude } else { magnitude }
    };
    let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{int}{frac}");
    let significant = digits.trim_start_matches('0');
    let cut = (frac.len() as i128 - exponent - i128::from(scale)) as u128;

    let len = significant.len() as u128;
    let (keep, dropped) = if cut > len {
        // At least one zero sits between the point and the first digit: below one tenth.
        (String::new(), format!("0{significant}"))
    } else {
        let (keep, dropped) = significant.split_at((len - cut) as usize);
        (keep.to_string(), dropped.to_string())
    };
    let kept: u128 = if keep.is_empty() {
        0
    } else {
        match keep.parse() {
            Ok(kept) => kept,
            Err(_) => return Reading::Huge,
        }
    };
    let half = format!("5{}", "0".repeat(dropped.len() - 1));
    let up = match rounding {
        Rounding::Down => false,
        Rounding::Up => true,
        // Equal-length digit strings compare like the numbers they spell.
        Rounding::HalfEven => dropped > half || (dropped == half && kept % 2 == 1),
    };
    let Some(rounded) = kept.checked_add(u128::from(up)) else {
        return Reading::Huge;
    };
    Reading::Exact(if negative {
        format!("-{rounded}")
    } else {
        rounded.to_string()
    })
}

/// [`read_decimal_rounded`] as the integer type `T`; `None` when it is not a number or does not fit.
pub fn reference_rounded<T: std::str::FromStr>(token: &str, scale: u32, rounding: Rounding) -> Option<T> {
    match read_decimal_rounded(token, scale, rounding) {
        Reading::Exact(digits) => digits.parse().ok(),
        Reading::NotANumber | Reading::Inexact | Reading::Huge => None,
    }
}

pub fn sign() -> impl Strategy<Value = &'static str> {
    prop_oneof![4 => Just(""), 3 => Just("-"), 1 => Just("+")]
}

/// Well-formed decimal tokens with awkward shapes: long digit runs, missing parts, exponents of either
/// sign, exponents far beyond any integer type.
pub fn decimal_token() -> impl Strategy<Value = String> {
    let int = prop_oneof![5 => "[0-9]{0,12}", 2 => "[0-9]{0,24}", 1 => "[0-9]{25,45}"];
    let frac = prop_oneof![5 => "[0-9]{0,10}", 2 => "[0-9]{0,24}", 1 => "[0-9]{25,45}"];
    let e = || prop_oneof![Just("e"), Just("E")];
    let exponent = prop_oneof![
        6 => Just(String::new()),
        4 => (e(), sign(), 0u32..=45).prop_map(|(e, sign, n)| format!("{e}{sign}{n}")),
        1 => (e(), sign(), "[0-9]{15,30}").prop_map(|(e, sign, n)| format!("{e}{sign}{n}")),
    ];
    (sign(), int, prop::option::of(frac), exponent).prop_map(|(sign, int, frac, exp)| match frac {
        Some(frac) => format!("{sign}{int}.{frac}{exp}"),
        None => format!("{sign}{int}{exp}"),
    })
}
