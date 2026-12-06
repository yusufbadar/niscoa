//! Frames in and out: JSON shape, raw number tokens and the text of outgoing requests.
//!
//! Incoming frames are split into raw JSON tokens with `serde_json::value::RawValue`, so a number
//! is never read through a float.

use niscoa_types::wire::MAX_SAFE_INTEGER;
use niscoa_types::{Amount, FixedError, Price, Qty, Rounding};
use serde::Deserialize;
use serde_json::value::RawValue;

use crate::CONF_FLAGS;

/// One incoming text frame.
pub(crate) enum Frame<'a> {
    Event(Event),
    Data(DataFrame<'a>),
}

/// An array frame for a channel.
pub(crate) struct DataFrame<'a> {
    pub chan_id: u64,
    pub body: Body<'a>,
    pub seq: Option<u64>,
    pub ts: Option<u64>,
}

/// What element 1 of a data frame holds.
pub(crate) enum Body<'a> {
    Heartbeat,
    Checksum(&'a RawValue),
    TradeExecuted(&'a RawValue),
    /// `tu`, or a tag this crate does not know.
    Ignored,
    Data(&'a RawValue),
}

/// An object frame, reduced to what the session acts on.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Info {
        version: Option<u64>,
        platform_status: Option<u64>,
        code: Option<u64>,
    },
    Conf {
        ok: bool,
    },
    Subscribed {
        channel: String,
        chan_id: u64,
        symbol: Option<String>,
        key: Option<String>,
    },
    Unsubscribed {
        chan_id: u64,
    },
    Error {
        channel: Option<String>,
        symbol: Option<String>,
        key: Option<String>,
        chan_id: Option<u64>,
        code: Option<u64>,
    },
    Other,
}

#[derive(Deserialize)]
struct RawEvent<'a> {
    #[serde(borrow)]
    event: Option<&'a RawValue>,
    #[serde(borrow)]
    version: Option<&'a RawValue>,
    #[serde(borrow)]
    platform: Option<&'a RawValue>,
    #[serde(borrow)]
    status: Option<&'a RawValue>,
    #[serde(borrow)]
    code: Option<&'a RawValue>,
    #[serde(borrow)]
    channel: Option<&'a RawValue>,
    #[serde(borrow, rename = "chanId")]
    chan_id: Option<&'a RawValue>,
    #[serde(borrow)]
    symbol: Option<&'a RawValue>,
    #[serde(borrow)]
    key: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct RawPlatform<'a> {
    #[serde(borrow)]
    status: Option<&'a RawValue>,
}

/// Parses one frame. `None` for anything that is not a JSON object or an array that starts with a
/// channel id.
pub(crate) fn parse_frame(text: &str) -> Option<Frame<'_>> {
    match text.trim_start().as_bytes().first()? {
        b'{' => parse_event(text).map(Frame::Event),
        b'[' => parse_data(text).map(Frame::Data),
        _ => None,
    }
}

fn parse_event(text: &str) -> Option<Event> {
    let raw: RawEvent<'_> = serde_json::from_str(text).ok()?;
    let name = raw.event.and_then(string)?;
    let event = match name.as_str() {
        "info" => Event::Info {
            version: raw.version.and_then(uint),
            platform_status: raw
                .platform
                .and_then(|p| serde_json::from_str::<RawPlatform<'_>>(p.get()).ok())
                .and_then(|p| p.status)
                .and_then(uint),
            code: raw.code.and_then(uint),
        },
        "conf" => Event::Conf {
            ok: raw.status.and_then(string).is_some_and(|s| s == "OK"),
        },
        "subscribed" => Event::Subscribed {
            channel: raw.channel.and_then(string)?,
            chan_id: raw.chan_id.and_then(uint)?,
            symbol: raw.symbol.and_then(string),
            key: raw.key.and_then(string),
        },
        "unsubscribed" => Event::Unsubscribed {
            chan_id: raw.chan_id.and_then(uint)?,
        },
        "error" => Event::Error {
            channel: raw.channel.and_then(string),
            symbol: raw.symbol.and_then(string),
            key: raw.key.and_then(string),
            chan_id: raw.chan_id.and_then(uint),
            code: raw.code.and_then(uint),
        },
        _ => Event::Other,
    };
    Some(event)
}

fn parse_data(text: &str) -> Option<DataFrame<'_>> {
    let items: Vec<&RawValue> = serde_json::from_str(text).ok()?;
    let mut items = items.into_iter();
    let chan_id = uint(items.next()?)?;
    let first = items.next()?;
    let body = match string(first) {
        None => Body::Data(first),
        Some(tag) if tag == "hb" => Body::Heartbeat,
        // Every other tag carries one payload before the sequence number. An unknown tag is assumed
        // to do the same.
        Some(tag) => match (tag.as_str(), items.next()) {
            ("cs", Some(payload)) => Body::Checksum(payload),
            ("te", Some(payload)) => Body::TradeExecuted(payload),
            _ => Body::Ignored,
        },
    };
    let seq = items.next().and_then(uint);
    let ts = items.next().and_then(time);
    Some(DataFrame {
        chan_id,
        body,
        seq,
        ts,
    })
}

/// The token of a JSON string, decoded.
pub(crate) fn string(raw: &RawValue) -> Option<String> {
    serde_json::from_str(raw.get()).ok()
}

/// A JSON number token written as a plain non-negative integer.
pub(crate) fn uint(raw: &RawValue) -> Option<u64> {
    let text = raw.get().trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A time in milliseconds: a plain non-negative integer of at most
/// [`MAX_SAFE_INTEGER`]. A larger time has no JSON form, so it is malformed.
pub(crate) fn time(raw: &RawValue) -> Option<u64> {
    uint(raw).filter(|&ms| ms <= MAX_SAFE_INTEGER)
}

/// A JSON number token written as a plain integer, possibly negative.
pub(crate) fn int(raw: &RawValue) -> Option<i64> {
    let text = raw.get().trim();
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The elements of a JSON array token.
pub(crate) fn array(raw: &RawValue) -> Option<Vec<&RawValue>> {
    serde_json::from_str(raw.get()).ok()
}

/// Whether a token is a JSON array.
pub(crate) fn is_array(raw: &RawValue) -> bool {
    raw.get().trim_start().starts_with('[')
}

/// The text of a number token, for the exact readers.
pub(crate) fn number_text(raw: &RawValue) -> &str {
    raw.get().trim()
}

/// Why a book or trade token could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenError {
    /// A number that does not fit the scale or the range: the market cannot be represented.
    Unsupported,
    /// Not a number at all, or a value with no meaning here.
    Malformed,
}

impl From<FixedError> for TokenError {
    fn from(error: FixedError) -> Self {
        match error {
            FixedError::Inexact | FixedError::Overflow => Self::Unsupported,
            _ => Self::Malformed,
        }
    }
}

/// A price, exactly.
pub(crate) fn exact_price(raw: &RawValue) -> Result<Price, TokenError> {
    Ok(Price::parse(number_text(raw))?)
}

/// A signed amount, exactly: `(negative, magnitude)`.
pub(crate) fn exact_signed_qty(raw: &RawValue) -> Result<(bool, Qty), TokenError> {
    Ok(Qty::parse_signed(number_text(raw))?)
}

/// A price where an unreadable token means "no value".
pub(crate) fn optional_price(raw: Option<&RawValue>) -> Option<Price> {
    raw.and_then(|r| Price::parse(number_text(r)).ok())
}

/// A volume summed in floating point by the venue, rounded half-even to the scale.
pub(crate) fn rounded_volume(raw: Option<&RawValue>) -> Option<Amount> {
    raw.and_then(|r| Amount::parse_rounded(number_text(r), Rounding::HalfEven).ok())
}

pub(crate) fn conf_frame() -> String {
    format!(r#"{{"event":"conf","flags":{CONF_FLAGS}}}"#)
}

pub(crate) fn ping_frame(cid: u64) -> String {
    format!(r#"{{"event":"ping","cid":{cid}}}"#)
}

pub(crate) fn unsubscribe_frame(chan_id: u64) -> String {
    format!(r#"{{"event":"unsubscribe","chanId":{chan_id}}}"#)
}

/// `symbol` and `candle_key` are checked by `subscribe` to hold only letters, digits and colons,
/// so they need no escaping.
pub(crate) fn book_subscribe_frame(symbol: &str, len: u16) -> String {
    format!(r#"{{"event":"subscribe","channel":"book","symbol":"{symbol}","prec":"R0","len":"{len}"}}"#)
}

pub(crate) fn channel_subscribe_frame(channel: &str, symbol: &str) -> String {
    format!(r#"{{"event":"subscribe","channel":"{channel}","symbol":"{symbol}"}}"#)
}

pub(crate) fn candles_subscribe_frame(key: &str) -> String {
    format!(r#"{{"event":"subscribe","channel":"candles","key":"{key}"}}"#)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_frame_reads_seq_and_ts_after_the_tagged_payload() {
        let Some(Frame::Data(f)) = parse_frame(r#"[5,"cs",-12,7,99]"#) else {
            panic!()
        };
        assert!(matches!(f.body, Body::Checksum(raw) if raw.get() == "-12"));
        assert_eq!((f.chan_id, f.seq, f.ts), (5, Some(7), Some(99)));
        let Some(Frame::Data(f)) = parse_frame(r#"[5,"hb",8,100]"#) else {
            panic!()
        };
        assert!(matches!(f.body, Body::Heartbeat));
        assert_eq!((f.seq, f.ts), (Some(8), Some(100)));
        let Some(Frame::Data(f)) = parse_frame(r#"[5,"tu",[1,2,3,4],9,101]"#) else {
            panic!()
        };
        assert!(matches!(f.body, Body::Ignored));
        assert_eq!(f.seq, Some(9));
        let Some(Frame::Data(f)) = parse_frame("[5,[1,2,3],10,102]") else {
            panic!()
        };
        assert!(matches!(f.body, Body::Data(_)));
        assert_eq!(f.seq, Some(10));
    }

    #[test]
    fn number_tokens_stay_verbatim() {
        let Some(Frame::Data(f)) = parse_frame("[5,[[1, 7e-8 ,-0.06831744000000001]]]") else {
            panic!()
        };
        let Body::Data(raw) = f.body else { panic!() };
        let entries = array(raw).unwrap();
        let entry = array(entries[0]).unwrap();
        assert_eq!(number_text(entry[1]), "7e-8");
        assert_eq!(number_text(entry[2]), "-0.06831744000000001");
    }

    #[test]
    fn integers_refuse_fractions_and_exponents() {
        let raw: &RawValue = serde_json::from_str("1e3").unwrap();
        assert_eq!(uint(raw), None);
        let raw: &RawValue = serde_json::from_str("-934161112").unwrap();
        assert_eq!(int(raw), Some(-934_161_112));
        assert_eq!(uint(raw), None);
    }

    #[test]
    fn a_time_above_2_pow_53_minus_1_is_malformed() {
        let raw: &RawValue = serde_json::from_str("9007199254740991").unwrap();
        assert_eq!(time(raw), Some(MAX_SAFE_INTEGER));
        let raw: &RawValue = serde_json::from_str("9007199254740992").unwrap();
        assert_eq!(time(raw), None);
        assert_eq!(uint(raw), Some(9_007_199_254_740_992));
        let raw: &RawValue = serde_json::from_str("1e3").unwrap();
        assert_eq!(time(raw), None);
        let Some(Frame::Data(f)) = parse_frame("[5,\"hb\",8,9007199254740992]") else {
            panic!()
        };
        assert_eq!((f.seq, f.ts), (Some(8), None));
    }

    #[test]
    fn events_are_reduced() {
        let Some(Frame::Event(e)) =
            parse_frame(r#"{"event":"info","version":2,"serverId":"x","platform":{"status":1}}"#)
        else {
            panic!()
        };
        assert_eq!(
            e,
            Event::Info {
                version: Some(2),
                platform_status: Some(1),
                code: None
            }
        );
        let Some(Frame::Event(e)) = parse_frame(r#"{"event":"conf","status":"OK","flags":537100288}"#) else {
            panic!()
        };
        assert_eq!(e, Event::Conf { ok: true });
        assert!(parse_frame("hello").is_none());
        assert!(parse_frame(r#"["x"]"#).is_none());
    }
}
