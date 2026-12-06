//! Fixed-point numbers at one global scale of 10^-8, and the exact decimal parser behind them.

use core::cmp::Ordering;
use core::fmt::{self, Write as _};
use core::str::FromStr;

/// Raw units per whole unit: every fixed-point value in Niscoa is an integer count of 10^-8.
pub const SCALE: u64 = 100_000_000;

/// Number of decimal places at [`SCALE`]. This is the `scale` argument of [`parse_fixed`].
pub const DECIMALS: u32 = 8;

/// Why a decimal string could not become a fixed-point value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum FixedError {
    /// The input was the empty string.
    #[error("empty number")]
    Empty,
    /// The input is not a decimal number.
    #[error("not a decimal number")]
    Invalid,
    /// The number has more decimal places than the scale holds. The exact readers never round; the
    /// `parse_rounded` readers never return this.
    #[error("more decimal places than the scale holds")]
    Inexact,
    /// The number does not fit the target type.
    #[error("number out of range")]
    Overflow,
    /// A negative number was given for an unsigned quantity.
    #[error("negative number where an unsigned value is required")]
    Negative,
}

/// Converts a decimal token to an integer scaled by `10^scale`, exactly.
///
/// `scale` is a number of decimal places; pass [`DECIMALS`] for Niscoa prices and quantities.
/// The token may carry a sign, a fraction and an exponent (`"7e-8"`, `"-5.9e-7"`, `"1E3"`).
/// The result is `None` when the token is not a number, when the value would need rounding at this
/// scale, or when it does not fit an `i64`. No floating point is involved.
///
/// ```
/// use niscoa_types::{parse_fixed, DECIMALS};
/// assert_eq!(parse_fixed("0.14024627", DECIMALS), Some(14_024_627));
/// assert_eq!(parse_fixed("7e-8", DECIMALS), Some(7));
/// assert_eq!(parse_fixed("0.00013063357282821686", DECIMALS), None);
/// ```
#[must_use]
pub fn parse_fixed(token: &str, scale: u32) -> Option<i64> {
    let (negative, magnitude) = parse_sign_magnitude(token, scale, None).ok()?;
    i64::from_sign_magnitude(negative, magnitude).ok()
}

/// Converts a decimal token to an integer scaled by `10^scale`, rounding away the digits below the
/// scale.
///
/// Same grammar and range as [`parse_fixed`], and the same result for every token that function
/// accepts. The difference is a token with more than `scale` decimal places: it is rounded as
/// `rounding` says instead of refused. Rounding acts on the magnitude (see [`Rounding`]). The result is
/// `None` when the token is not a number or the rounded value does not fit an `i64`.
///
/// This is for numbers a venue derived in floating point. With `scale` 4 it reads a relative change
/// written as a fraction into basis points:
///
/// ```
/// use niscoa_types::{parse_fixed_rounded, Rounding};
/// assert_eq!(parse_fixed_rounded("-0.07816479", 4, Rounding::HalfEven), Some(-782));
/// assert_eq!(parse_fixed_rounded("2.5", 0, Rounding::HalfEven), Some(2));
/// assert_eq!(parse_fixed_rounded("2.5", 0, Rounding::Up), Some(3));
/// ```
#[must_use]
pub fn parse_fixed_rounded(token: &str, scale: u32, rounding: Rounding) -> Option<i64> {
    let (negative, magnitude) = parse_sign_magnitude(token, scale, Some(rounding)).ok()?;
    i64::from_sign_magnitude(negative, magnitude).ok()
}

/// Bridge between a raw integer and the `(negative, magnitude)` pair the parser and formatter use.
///
/// The parser reports an exact zero as non-negative, so `negative` means the text denoted a number
/// below zero. The unsigned types refuse that even when rounding has taken the magnitude to zero.
trait Raw: Copy {
    fn from_sign_magnitude(negative: bool, magnitude: u128) -> Result<Self, FixedError>;
    fn sign_magnitude(self) -> (bool, u128);
}

fn signed_from(negative: bool, magnitude: u128) -> Option<i128> {
    if negative {
        0i128.checked_sub_unsigned(magnitude)
    } else {
        i128::try_from(magnitude).ok()
    }
}

impl Raw for i64 {
    fn from_sign_magnitude(negative: bool, magnitude: u128) -> Result<Self, FixedError> {
        signed_from(negative, magnitude)
            .and_then(|wide| i64::try_from(wide).ok())
            .ok_or(FixedError::Overflow)
    }
    fn sign_magnitude(self) -> (bool, u128) {
        (self < 0, u128::from(self.unsigned_abs()))
    }
}

impl Raw for i128 {
    fn from_sign_magnitude(negative: bool, magnitude: u128) -> Result<Self, FixedError> {
        signed_from(negative, magnitude).ok_or(FixedError::Overflow)
    }
    fn sign_magnitude(self) -> (bool, u128) {
        (self < 0, self.unsigned_abs())
    }
}

impl Raw for u64 {
    fn from_sign_magnitude(negative: bool, magnitude: u128) -> Result<Self, FixedError> {
        if negative {
            return Err(FixedError::Negative);
        }
        u64::try_from(magnitude).map_err(|_| FixedError::Overflow)
    }
    fn sign_magnitude(self) -> (bool, u128) {
        (false, u128::from(self))
    }
}

impl Raw for u128 {
    fn from_sign_magnitude(negative: bool, magnitude: u128) -> Result<Self, FixedError> {
        if negative {
            return Err(FixedError::Negative);
        }
        Ok(magnitude)
    }
    fn sign_magnitude(self) -> (bool, u128) {
        (false, self)
    }
}

macro_rules! fixed_type {
    ($(#[$meta:meta])* $name:ident($raw:ty)) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name($raw);

        impl $name {
            /// Zero.
            pub const ZERO: Self = Self(0);
            /// The largest representable value.
            pub const MAX: Self = Self(<$raw>::MAX);

            /// Wraps a raw count of 10^-8 units.
            #[must_use]
            pub const fn from_raw(raw: $raw) -> Self {
                Self(raw)
            }

            /// The raw count of 10^-8 units.
            #[must_use]
            pub const fn raw(self) -> $raw {
                self.0
            }

            /// Reads decimal text exactly. Accepts a sign, a fraction and an exponent.
            ///
            /// # Errors
            ///
            /// [`FixedError::Empty`] or [`FixedError::Invalid`] when the text is not a decimal
            /// number, [`FixedError::Inexact`] when it has more than eight decimal places (input is
            /// never rounded), [`FixedError::Overflow`] when it is out of range, and
            /// [`FixedError::Negative`] when an unsigned type is given a negative number.
            pub fn parse(text: &str) -> Result<Self, FixedError> {
                let (negative, magnitude) = parse_sign_magnitude(text, DECIMALS, None)?;
                <$raw as Raw>::from_sign_magnitude(negative, magnitude).map(Self)
            }

            /// Reads decimal text, rounding away any digits beyond eight decimal places.
            ///
            /// Text that [`parse`](Self::parse) accepts gives the same value here. This reader exists
            /// for totals a venue computed in floating point, such as a candle volume written
            /// `0.06831744000000001`. Order and trade prices and quantities go through `parse`, which
            /// refuses such text. Rounding acts on the magnitude (see [`Rounding`]).
            ///
            /// # Errors
            ///
            /// As [`parse`](Self::parse), except that [`FixedError::Inexact`] is never returned. An
            /// unsigned type answers [`FixedError::Negative`] for every number below zero, including
            /// one that would round to zero.
            pub fn parse_rounded(text: &str, rounding: Rounding) -> Result<Self, FixedError> {
                let (negative, magnitude) = parse_sign_magnitude(text, DECIMALS, Some(rounding))?;
                <$raw as Raw>::from_sign_magnitude(negative, magnitude).map(Self)
            }

            /// `self + other`, or `None` on overflow.
            #[must_use]
            pub const fn checked_add(self, other: Self) -> Option<Self> {
                match self.0.checked_add(other.0) {
                    Some(raw) => Some(Self(raw)),
                    None => None,
                }
            }

            /// `self - other`, or `None` when the result is out of range.
            #[must_use]
            pub const fn checked_sub(self, other: Self) -> Option<Self> {
                match self.0.checked_sub(other.0) {
                    Some(raw) => Some(Self(raw)),
                    None => None,
                }
            }

            /// Whether the value is exactly zero.
            #[must_use]
            pub const fn is_zero(self) -> bool {
                self.0 == 0
            }
        }

        /// Plain decimal: no exponent, trailing zeros trimmed, `0` for zero. Width, fill and
        /// alignment flags apply as they do for integers.
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let (negative, magnitude) = Raw::sign_magnitude(self.0);
                fmt_fixed(f, negative, magnitude)
            }
        }

        impl FromStr for $name {
            type Err = FixedError;

            fn from_str(text: &str) -> Result<Self, FixedError> {
                Self::parse(text)
            }
        }

        crate::wire::text_or_raw_serde!($name($raw), expecting = "a decimal number as a string");
    };
}

fixed_type! {
    /// A price in quote units per base unit, as a signed count of 10^-8.
    ///
    /// The type admits zero and negative prices; whether a given price is acceptable is decided
    /// where it is used (an order book rejects non-positive limit prices).
    Price(i64)
}

fixed_type! {
    /// A quantity of the base asset, as an unsigned count of 10^-8.
    Qty(u64)
}

fixed_type! {
    /// A value in quote units (price times quantity), as a signed count of 10^-8.
    Notional(i128)
}

fixed_type! {
    /// A ledger balance or transfer amount in base units of 10^-8.
    Amount(u128)
}

impl Price {
    /// The smallest (most negative) representable price.
    pub const MIN: Self = Self(i64::MIN);

    /// Whether the price is strictly greater than zero.
    #[must_use]
    pub const fn is_positive(self) -> bool {
        self.0 > 0
    }
}

impl Notional {
    /// The smallest (most negative) representable value.
    pub const MIN: Self = Self(i128::MIN);
}

impl Qty {
    /// Reads a signed decimal number as `(negative, magnitude)`, exactly.
    ///
    /// Venues that put the side in the sign of an amount are read with this: Bitfinex writes an ask,
    /// and a trade whose taker sold, as a negative amount. `negative` is `true` only for a number
    /// below zero, so zero is `(false, Qty::ZERO)` however it is written.
    ///
    /// ```
    /// use niscoa_types::Qty;
    /// assert_eq!(Qty::parse_signed("-0.08760772"), Ok((true, Qty::from_raw(8_760_772))));
    /// assert_eq!(Qty::parse_signed("7e-8"), Ok((false, Qty::from_raw(7))));
    /// assert_eq!(Qty::parse_signed("-0"), Ok((false, Qty::ZERO)));
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Qty::parse`], except that a negative number is not an error.
    pub fn parse_signed(text: &str) -> Result<(bool, Self), FixedError> {
        let (negative, magnitude) = parse_sign_magnitude(text, DECIMALS, None)?;
        let raw = u64::try_from(magnitude).map_err(|_| FixedError::Overflow)?;
        Ok((negative, Self(raw)))
    }
}

impl From<Qty> for Amount {
    fn from(qty: Qty) -> Self {
        Self(u128::from(qty.0))
    }
}

/// Fails with [`FixedError::Negative`] for a negative notional.
impl TryFrom<Notional> for Amount {
    type Error = FixedError;

    fn try_from(notional: Notional) -> Result<Self, FixedError> {
        u128::try_from(notional.0)
            .map(Self)
            .map_err(|_| FixedError::Negative)
    }
}

/// Fails with [`FixedError::Overflow`] above [`Qty::MAX`].
impl TryFrom<Amount> for Qty {
    type Error = FixedError;

    fn try_from(amount: Amount) -> Result<Self, FixedError> {
        u64::try_from(amount.0)
            .map(Self)
            .map_err(|_| FixedError::Overflow)
    }
}

/// How a value that falls between two representable neighbours is resolved.
///
/// Rounding acts on the magnitude, so a negative value rounds to the mirror image of its positive twin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rounding {
    /// Toward zero: discard the remainder.
    Down,
    /// Away from zero: any remainder adds one unit.
    Up,
    /// To the nearest unit; an exact half goes to the neighbour whose last digit is even.
    HalfEven,
}

/// The quote value of `qty` at `price`: `price * qty / 10^8`, rounded as requested.
///
/// The product is taken in 128 bits and cannot overflow (see the bound in the body). The result can
/// exceed an `i64`: 150,000 x 1,000,000 has raw value 1.5e19.
///
/// ```
/// use niscoa_types::{notional, Price, Qty, Rounding};
/// let value = notional(Price::parse("43782").unwrap(), Qty::parse("0.00125").unwrap(), Rounding::HalfEven);
/// assert_eq!(value.to_string(), "54.7275");
/// ```
// Plain operators are sound here; each bound is stated where it is used.
#[allow(clippy::arithmetic_side_effects)]
#[must_use]
pub fn notional(price: Price, qty: Qty, rounding: Rounding) -> Notional {
    const SCALE: i128 = crate::fixed::SCALE as i128;

    // Work on the magnitude and restore the sign at the end. |price| <= 2^63 and qty <= 2^64 - 1, so
    // the product is at most 2^127 - 2^63: non-negative and inside an i128.
    let product = i128::from(price.0.unsigned_abs()) * i128::from(qty.0);
    let (quotient, remainder) = (product / SCALE, product % SCALE);
    let round_up = match rounding {
        Rounding::Down => false,
        Rounding::Up => remainder != 0,
        // SCALE is even, so "exactly half" is a whole number of raw units.
        Rounding::HalfEven => match remainder.cmp(&(SCALE / 2)) {
            Ordering::Less => false,
            Ordering::Equal => quotient % 2 == 1,
            Ordering::Greater => true,
        },
    };
    // quotient <= (2^127 - 2^63) / 10^8, so adding one and negating cannot overflow.
    let magnitude = quotient + i128::from(round_up);
    Notional(if price.0 < 0 { -magnitude } else { magnitude })
}

const SCALE_WIDE: u128 = SCALE as u128;

/// Longest output without its sign: `u128::MAX` has 31 integer digits, a point and 8 decimals.
const MAX_TEXT: usize = 40;

/// A fixed buffer to format into, so `Display` never allocates.
struct StackText {
    bytes: [u8; MAX_TEXT],
    len: usize,
}

impl fmt::Write for StackText {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.len.checked_add(text.len()).ok_or(fmt::Error)?;
        self.bytes
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

fn fmt_fixed(f: &mut fmt::Formatter<'_>, negative: bool, magnitude: u128) -> fmt::Result {
    let (int, frac) = (magnitude / SCALE_WIDE, magnitude % SCALE_WIDE);
    let mut text = StackText {
        bytes: [0; MAX_TEXT],
        len: 0,
    };
    if frac == 0 {
        write!(text, "{int}")?;
    } else {
        write!(text, "{int}.{frac:08}")?;
    }
    let text = text
        .bytes
        .get(..text.len)
        .and_then(|b| core::str::from_utf8(b).ok())
        .ok_or(fmt::Error)?;
    let text = if frac == 0 {
        text
    } else {
        text.trim_end_matches('0')
    };
    f.pad_integral(!negative, "", text)
}

/// Reads `token` as `(negative, magnitude)` where `magnitude = |value| * 10^decimals`.
///
/// Grammar: `[+-] digits [. digits] [(e|E) [+-] digits]`, with at least one digit before or after
/// the point. With `rounding` set to `None` the read is exact: a value that is not a whole count of
/// `10^-decimals` is [`FixedError::Inexact`]. With `Some`, the digits below the scale are rounded away
/// instead.
///
/// An exact zero is always reported as non-negative. A negative value that rounds to zero keeps
/// `negative == true`, so that unsigned targets can still refuse it.
pub(crate) fn parse_sign_magnitude(
    token: &str,
    decimals: u32,
    rounding: Option<Rounding>,
) -> Result<(bool, u128), FixedError> {
    let bytes = token.as_bytes();
    let (negative, rest) = match bytes {
        [] => return Err(FixedError::Empty),
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, bytes),
    };

    let (int, rest) = split_digits(rest);
    let (frac, rest) = match rest {
        [b'.', after @ ..] => split_digits(after),
        _ => (&[][..], rest),
    };
    if int.is_empty() && frac.is_empty() {
        return Err(FixedError::Invalid);
    }
    let exponent = match rest {
        [] => 0,
        [b'e' | b'E', digits @ ..] => parse_exponent(digits)?,
        _ => return Err(FixedError::Invalid),
    };

    // Trailing zeros carry no information, so drop them before deciding whether the value fits the
    // scale: "1.50" and "100e-2" are exact. What remains ends in a non-zero digit, or is empty.
    let kept_frac = trim_trailing_zeros(frac);
    let kept_int = if kept_frac.is_empty() {
        trim_trailing_zeros(int)
    } else {
        int
    };
    if kept_int.is_empty() && kept_frac.is_empty() {
        return Ok((false, 0));
    }

    // |value| = D * 10^(exponent + dropped_int_zeros - kept_frac.len()), D being the kept digits read
    // as one integer. `shift` is the power of ten that turns D into the scaled magnitude.
    let dropped_int_zeros = int.len().checked_sub(kept_int.len()).ok_or(FixedError::Invalid)?;
    let shift = i128::from(exponent)
        .checked_add(i128::from(decimals))
        .and_then(|s| s.checked_add(i128::try_from(dropped_int_zeros).ok()?))
        .and_then(|s| s.checked_sub(i128::try_from(kept_frac.len()).ok()?))
        .ok_or(FixedError::Overflow)?;
    if shift < 0 {
        // The last kept digit is non-zero and sits below the scale.
        let Some(rounding) = rounding else {
            return Err(FixedError::Inexact);
        };
        let magnitude = round_below_scale(kept_int, kept_frac, shift.unsigned_abs(), rounding)?;
        return Ok((negative, magnitude));
    }

    let mut magnitude: u128 = 0;
    for &digit in kept_int.iter().chain(kept_frac) {
        magnitude = push_digit(magnitude, digit)?;
    }
    // `magnitude` is at least 1 here, so a power of ten that does not fit is a real overflow.
    let power = u32::try_from(shift)
        .ok()
        .and_then(|s| 10u128.checked_pow(s))
        .ok_or(FixedError::Overflow)?;
    let magnitude = magnitude.checked_mul(power).ok_or(FixedError::Overflow)?;
    Ok((negative, magnitude))
}

/// `magnitude * 10 + digit`, for an ASCII digit.
fn push_digit(magnitude: u128, digit: u8) -> Result<u128, FixedError> {
    magnitude
        .checked_mul(10)
        .and_then(|m| m.checked_add(u128::from(digit.wrapping_sub(b'0'))))
        .ok_or(FixedError::Overflow)
}

/// The scaled magnitude of a value whose last `dropped` digits lie below the scale, rounded.
///
/// `int` followed by `frac` are the digits of the value. The last of them is not zero, so the part
/// being dropped is never zero either: `Rounding::Up` always adds one.
fn round_below_scale(int: &[u8], frac: &[u8], dropped: u128, rounding: Rounding) -> Result<u128, FixedError> {
    // How many leading digits stay. `None` when more digits are dropped than exist: the value is then
    // below a tenth of a unit.
    let kept = usize::try_from(dropped)
        .ok()
        .and_then(|dropped| int.len().checked_add(frac.len())?.checked_sub(dropped));
    let mut digits = int.iter().chain(frac);
    let mut magnitude: u128 = 0;
    for &digit in digits.by_ref().take(kept.unwrap_or(0)) {
        magnitude = push_digit(magnitude, digit)?;
    }

    // The dropped part against half a unit: its first digit decides, unless that digit is a 5.
    let against_half = match (kept, digits.next()) {
        (Some(_), Some(first)) => first.cmp(&b'5').then_with(|| {
            if digits.any(|&digit| digit != b'0') {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        }),
        _ => Ordering::Less,
    };
    let round_up = match rounding {
        Rounding::Down => false,
        Rounding::Up => true,
        Rounding::HalfEven => match against_half {
            Ordering::Less => false,
            Ordering::Equal => magnitude % 2 == 1,
            Ordering::Greater => true,
        },
    };
    magnitude
        .checked_add(u128::from(round_up))
        .ok_or(FixedError::Overflow)
}

/// Splits a leading run of ASCII digits from the rest.
fn split_digits(bytes: &[u8]) -> (&[u8], &[u8]) {
    let len = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    bytes.split_at(len)
}

fn trim_trailing_zeros(mut digits: &[u8]) -> &[u8] {
    while let [head @ .., b'0'] = digits {
        digits = head;
    }
    digits
}

/// Reads `[+-] digits` to the end of the token. Saturates, so an absurdly long exponent stays absurdly
/// large instead of wrapping into range.
fn parse_exponent(bytes: &[u8]) -> Result<i64, FixedError> {
    let (negative, digits) = match bytes {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, bytes),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err(FixedError::Invalid);
    }
    let magnitude = digits.iter().fold(0i64, |acc, digit| {
        acc.saturating_mul(10)
            .saturating_add(i64::from(digit.wrapping_sub(b'0')))
    });
    Ok(if negative {
        magnitude.saturating_neg()
    } else {
        magnitude
    })
}
