//! Order and market enums shared by every venue.

use core::fmt;
use core::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::fixed::Price;

/// A text value that names no variant of the enum being parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
#[error("expected one of: {expected}")]
pub struct ParseEnumError {
    expected: &'static str,
}

impl ParseEnumError {
    /// The accepted spellings, comma separated.
    #[must_use]
    pub const fn expected(&self) -> &'static str {
        self.expected
    }
}

/// Gives an enum its canonical lower-case text: `as_str`, `Display` and a strict `FromStr`.
macro_rules! text_enum {
    ($name:ident, expected = $expected:literal, { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $name {
            /// The canonical text form, the same string serde writes in JSON.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.pad(self.as_str())
            }
        }

        /// Case-sensitive: only the canonical spelling is accepted.
        impl FromStr for $name {
            type Err = ParseEnumError;

            fn from_str(text: &str) -> Result<Self, ParseEnumError> {
                match text {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(ParseEnumError { expected: $expected }),
                }
            }
        }
    };
}

/// Side of the book. `Bid` buys the base asset, `Ask` sells it. The text form is `buy` / `sell`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Side {
    /// Buy the base asset.
    #[serde(rename = "buy")]
    Bid,
    /// Sell the base asset.
    #[serde(rename = "sell")]
    Ask,
}

impl Side {
    /// The other side of the book.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Bid => Self::Ask,
            Self::Ask => Self::Bid,
        }
    }
}

text_enum!(Side, expected = "buy, sell", { Bid => "buy", Ask => "sell" });

/// Time in force.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tif {
    /// Good till cancelled: match what crosses, rest the remainder.
    Gtc,
    /// Immediate or cancel: match what crosses, cancel the remainder.
    Ioc,
    /// Fill or kill: fill the whole quantity at once or do nothing.
    Fok,
}

text_enum!(Tif, expected = "gtc, ioc, fok", { Gtc => "gtc", Ioc => "ioc", Fok => "fok" });

/// How an order is priced.
///
/// In JSON a limit order is `{"limit":"43782.5"}` and a market order is `"market"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrderKind {
    /// Trade at this price or better.
    Limit(Price),
    /// Trade at whatever the book offers.
    Market,
}

impl OrderKind {
    /// The limit price, or `None` for a market order.
    #[must_use]
    pub const fn limit_price(self) -> Option<Price> {
        match self {
            Self::Limit(price) => Some(price),
            Self::Market => None,
        }
    }
}

/// Candle length. Variants are declared shortest first, so the derived order is by duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Timeframe {
    /// One minute.
    #[serde(rename = "1m")]
    M1,
    /// Five minutes.
    #[serde(rename = "5m")]
    M5,
    /// Fifteen minutes.
    #[serde(rename = "15m")]
    M15,
    /// Thirty minutes.
    #[serde(rename = "30m")]
    M30,
    /// One hour.
    #[serde(rename = "1h")]
    H1,
    /// Four hours.
    #[serde(rename = "4h")]
    H4,
    /// One day.
    #[serde(rename = "1d")]
    D1,
    /// One week.
    #[serde(rename = "1w")]
    W1,
}

text_enum!(Timeframe, expected = "1m, 5m, 15m, 30m, 1h, 4h, 1d, 1w", {
    M1 => "1m", M5 => "5m", M15 => "15m", M30 => "30m", H1 => "1h", H4 => "4h", D1 => "1d", W1 => "1w",
});

impl Timeframe {
    /// Every timeframe, shortest first.
    pub const ALL: [Self; 8] = [
        Self::M1,
        Self::M5,
        Self::M15,
        Self::M30,
        Self::H1,
        Self::H4,
        Self::D1,
        Self::W1,
    ];

    /// Length of one candle in milliseconds.
    #[must_use]
    pub const fn duration_ms(self) -> u64 {
        match self {
            Self::M1 => 60_000,
            Self::M5 => 300_000,
            Self::M15 => 900_000,
            Self::M30 => 1_800_000,
            Self::H1 => 3_600_000,
            Self::H4 => 14_400_000,
            Self::D1 => 86_400_000,
            Self::W1 => 604_800_000,
        }
    }

    /// The timeframe part of a Bitfinex candle key (`trade:<key>:tBTCUSD`), in Bitfinex's spelling.
    ///
    /// `None` for [`Timeframe::H4`]: Bitfinex publishes 1m 5m 15m 30m 1h 3h 6h 12h 1D 1W 14D 1M and
    /// has no four-hour candle. A subscription to an unknown key is accepted and then stays empty,
    /// so callers must go through [`Timeframe::bitfinex_source`] instead of guessing a key.
    #[must_use]
    pub const fn bitfinex_key(self) -> Option<&'static str> {
        match self {
            Self::M1 => Some("1m"),
            Self::M5 => Some("5m"),
            Self::M15 => Some("15m"),
            Self::M30 => Some("30m"),
            Self::H1 => Some("1h"),
            Self::H4 => None,
            Self::D1 => Some("1D"),
            Self::W1 => Some("1W"),
        }
    }

    /// What to request from Bitfinex to show this timeframe: a timeframe Bitfinex publishes, and how
    /// many of its candles make one candle of `self`.
    ///
    /// Native timeframes return `(self, 1)`. `H4` returns `(H1, 4)`: build each four-hour candle
    /// from the four one-hour candles of its bucket.
    #[must_use]
    pub const fn bitfinex_source(self) -> (Self, u32) {
        match self {
            Self::H4 => (Self::H1, 4),
            native => (native, 1),
        }
    }
}
