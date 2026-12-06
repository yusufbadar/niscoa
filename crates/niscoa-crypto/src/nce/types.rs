//! [`Canonical`](super::Canonical) for the `niscoa-types` types that appear in signed objects
//! (ARCHITECTURE 3.2, table "`Canonical` for `niscoa-types`", and PROTOCOL 7.2 and 7.3).
//!
//! | Type | NCE | Refused on both paths |
//! |---|---|---|
//! | `AssetId` | `u8` length 1 to 16, then `A-Z0-9` | a length above 16 (`TooLong`, before the text is read), length 0 or a bad character (`InvalidText`) |
//! | `MarketId` | `u8` length 3 to 33, then `BASE-QUOTE` | a length above 33 (`TooLong`), any grammar failure (`InvalidText`) |
//! | `Side` | tag 1 `Bid` (buy), tag 2 `Ask` (sell) | any other tag (`InvalidTag`) |
//! | `Tif` | tag 1 `Gtc`, tag 2 `Ioc` | `Fok`, tag 3 and any other tag (`InvalidTag`) |
//! | `Price` | `u64`, 1 to 2^63 - 1 | a raw value below 1, a `u64` above `i64::MAX` (`OutOfRange`) |
//! | `Qty` | `u64`, at least 1 | 0 (`OutOfRange`) |
//! | `Amount` | `u128` | nothing |
//! | `OrderId` | `u64` | nothing |

use niscoa_types::{Amount, AssetId, MarketId, OrderId, Price, Qty, Side, Tif};

use super::{Canonical, Decoder, Encoder, NceError};

/// Longest `AssetId` text (PROTOCOL 7.2).
const ASSET_MAX: u8 = 16;
/// Longest `MarketId` text: two longest assets and the separator (PROTOCOL 7.2).
const MARKET_MAX: u8 = 33;

/// Writes `u8` length, then the ASCII bytes. The types are valid by construction, so only the
/// length can fail, and only if a type ever allowed a longer text.
fn encode_short_text(enc: &mut Encoder, text: &str, max: u8) -> Result<(), NceError> {
    let len = u8::try_from(text.len()).map_err(|_| NceError::TooLong)?;
    if len > max {
        return Err(NceError::TooLong);
    }
    enc.u8(len);
    enc.raw(text.as_bytes());
    Ok(())
}

/// Reads a `u8` length and that many bytes as UTF-8. The length is compared with `max` before
/// anything is read or allocated. An empty text is `InvalidText`.
fn decode_short_text(dec: &mut Decoder<'_>, max: u8) -> Result<String, NceError> {
    let len = dec.u8()?;
    if len > max {
        return Err(NceError::TooLong);
    }
    if len == 0 {
        return Err(NceError::InvalidText);
    }
    let bytes = dec.raw_vec(usize::from(len))?;
    String::from_utf8(bytes).map_err(|_| NceError::InvalidUtf8)
}

impl Canonical for AssetId {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_short_text(enc, self.as_str(), ASSET_MAX)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        let text = decode_short_text(dec, ASSET_MAX)?;
        Self::try_from(text).map_err(|_| NceError::InvalidText)
    }
}

impl Canonical for MarketId {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_short_text(enc, self.as_str(), MARKET_MAX)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        let text = decode_short_text(dec, MARKET_MAX)?;
        Self::try_from(text).map_err(|_| NceError::InvalidText)
    }
}

impl Canonical for Side {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.u8(match self {
            Self::Bid => 1,
            Self::Ask => 2,
        });
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        match dec.u8()? {
            1 => Ok(Self::Bid),
            2 => Ok(Self::Ask),
            _ => Err(NceError::InvalidTag),
        }
    }
}

impl Canonical for Tif {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        match self {
            Self::Gtc => enc.u8(1),
            Self::Ioc => enc.u8(2),
            // Tag 3 is reserved (PROTOCOL 7.3, 12): a signed object cannot carry fill-or-kill.
            Self::Fok => return Err(NceError::InvalidTag),
        }
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        match dec.u8()? {
            1 => Ok(Self::Gtc),
            2 => Ok(Self::Ioc),
            _ => Err(NceError::InvalidTag),
        }
    }
}

impl Canonical for Price {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        let raw = u64::try_from(self.raw()).map_err(|_| NceError::OutOfRange)?;
        if raw == 0 {
            return Err(NceError::OutOfRange);
        }
        enc.u64(raw);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        let raw = i64::try_from(dec.u64()?).map_err(|_| NceError::OutOfRange)?;
        if raw == 0 {
            return Err(NceError::OutOfRange);
        }
        Ok(Self::from_raw(raw))
    }
}

impl Canonical for Qty {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        if self.is_zero() {
            return Err(NceError::OutOfRange);
        }
        enc.u64(self.raw());
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        match dec.u64()? {
            0 => Err(NceError::OutOfRange),
            raw => Ok(Self::from_raw(raw)),
        }
    }
}

impl Canonical for Amount {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.u128(self.raw());
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.u128().map(Self::from_raw)
    }
}

impl Canonical for OrderId {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.u64(self.0);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.u64().map(Self)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use crate::nce::{from_bytes, to_bytes};

    fn asset(s: &str) -> AssetId {
        s.parse().unwrap()
    }

    #[test]
    fn asset_id() {
        assert_eq!(to_bytes(&asset("NIS")), Ok(vec![3, b'N', b'I', b'S']));
        assert_eq!(from_bytes::<AssetId>(&[3, b'N', b'I', b'S']), Ok(asset("NIS")));
        let longest = asset("ABCDEFGHIJKLMNOP");
        let bytes = to_bytes(&longest).unwrap();
        assert_eq!(bytes[0], 16);
        assert_eq!(from_bytes::<AssetId>(&bytes), Ok(longest));
        // The length is refused before the text is read: there is no text at all here.
        assert_eq!(from_bytes::<AssetId>(&[17]), Err(NceError::TooLong));
        assert_eq!(from_bytes::<AssetId>(&[255]), Err(NceError::TooLong));
        assert_eq!(from_bytes::<AssetId>(&[0]), Err(NceError::InvalidText));
        assert_eq!(
            from_bytes::<AssetId>(&[3, b'n', b'i', b's']),
            Err(NceError::InvalidText)
        );
        assert_eq!(from_bytes::<AssetId>(&[1, b'-']), Err(NceError::InvalidText));
        assert_eq!(from_bytes::<AssetId>(&[1, 0xff]), Err(NceError::InvalidUtf8));
        assert_eq!(from_bytes::<AssetId>(&[3, b'N']), Err(NceError::UnexpectedEnd));
        assert_eq!(
            from_bytes::<AssetId>(&[1, b'N', b'X']),
            Err(NceError::TrailingBytes)
        );
    }

    #[test]
    fn market_id() {
        let m: MarketId = "NIS-USD".parse().unwrap();
        let bytes = to_bytes(&m).unwrap();
        assert_eq!(bytes, b"\x07NIS-USD".to_vec());
        assert_eq!(from_bytes::<MarketId>(&bytes), Ok(m));
        let longest: MarketId = "ABCDEFGHIJKLMNOP-ABCDEFGHIJKLMNOQ".parse().unwrap();
        assert_eq!(to_bytes(&longest).unwrap()[0], 33);
        assert_eq!(from_bytes::<MarketId>(&[34]), Err(NceError::TooLong));
        assert_eq!(from_bytes::<MarketId>(&[0]), Err(NceError::InvalidText));
        for bad in [
            &b"\x06NISUSD"[..],
            b"\x07NIS-NIS",
            b"\x09NIS-USD-X",
            b"\x07nis-usd",
            b"\x01-",
            b"\x04NIS-",
        ] {
            assert_eq!(from_bytes::<MarketId>(bad), Err(NceError::InvalidText), "{bad:?}");
        }
    }

    #[test]
    fn side_and_tif() {
        assert_eq!(to_bytes(&Side::Bid), Ok(vec![1]));
        assert_eq!(to_bytes(&Side::Ask), Ok(vec![2]));
        assert_eq!(from_bytes::<Side>(&[1]), Ok(Side::Bid));
        assert_eq!(from_bytes::<Side>(&[2]), Ok(Side::Ask));
        for tag in [0u8, 3, 255] {
            assert_eq!(from_bytes::<Side>(&[tag]), Err(NceError::InvalidTag));
        }
        assert_eq!(to_bytes(&Tif::Gtc), Ok(vec![1]));
        assert_eq!(to_bytes(&Tif::Ioc), Ok(vec![2]));
        assert_eq!(to_bytes(&Tif::Fok), Err(NceError::InvalidTag));
        assert_eq!(from_bytes::<Tif>(&[1]), Ok(Tif::Gtc));
        assert_eq!(from_bytes::<Tif>(&[2]), Ok(Tif::Ioc));
        for tag in [0u8, 3, 4, 255] {
            assert_eq!(from_bytes::<Tif>(&[tag]), Err(NceError::InvalidTag));
        }
    }

    #[test]
    fn price_range() {
        assert_eq!(to_bytes(&Price::from_raw(1)), Ok(vec![0, 0, 0, 0, 0, 0, 0, 1]));
        assert_eq!(
            to_bytes(&Price::MAX),
            Ok(vec![0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff])
        );
        assert_eq!(to_bytes(&Price::ZERO), Err(NceError::OutOfRange));
        assert_eq!(to_bytes(&Price::from_raw(-1)), Err(NceError::OutOfRange));
        assert_eq!(to_bytes(&Price::MIN), Err(NceError::OutOfRange));
        assert_eq!(from_bytes::<Price>(&[0; 8]), Err(NceError::OutOfRange));
        assert_eq!(
            from_bytes::<Price>(&[0x80, 0, 0, 0, 0, 0, 0, 0]),
            Err(NceError::OutOfRange),
            "2^63"
        );
        assert_eq!(from_bytes::<Price>(&[0xff; 8]), Err(NceError::OutOfRange));
        assert_eq!(
            from_bytes::<Price>(&[0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]),
            Ok(Price::MAX)
        );
    }

    #[test]
    fn qty_amount_order_id() {
        assert_eq!(to_bytes(&Qty::ZERO), Err(NceError::OutOfRange));
        assert_eq!(from_bytes::<Qty>(&[0; 8]), Err(NceError::OutOfRange));
        assert_eq!(from_bytes::<Qty>(&[0xff; 8]), Ok(Qty::MAX));
        assert_eq!(to_bytes(&Qty::from_raw(1)), Ok(vec![0, 0, 0, 0, 0, 0, 0, 1]));
        assert_eq!(to_bytes(&Amount::ZERO), Ok(vec![0; 16]));
        assert_eq!(from_bytes::<Amount>(&[0xff; 16]), Ok(Amount::MAX));
        assert_eq!(to_bytes(&OrderId(42)), Ok(vec![0, 0, 0, 0, 0, 0, 0, 42]));
        assert_eq!(from_bytes::<OrderId>(&[0; 8]), Ok(OrderId(0)));
    }
}
