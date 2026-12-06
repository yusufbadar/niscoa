//! Addresses (PROTOCOL 5): `bech32m(hrp, suite_id || commitment)`.

use core::fmt;
use core::str::FromStr;

use bech32::primitives::decode::CheckedHrpstring;
use bech32::{Bech32m, Hrp};

use crate::hash::TAG_ADDRESS;
use crate::hexfmt;
use crate::keys::AccountPublicKey;
use crate::nce::{Canonical, Decoder, Encoder, NceError};
use crate::{Hash32, sha3_256};

/// Suite id of S1, the first payload byte.
pub const SUITE_S1: u8 = 0x01;
/// The human-readable part of every testnet and devnet address.
pub const HRP: &str = "tnis";

/// Length of a `tnis` address in characters.
const TEXT_LEN: usize = 64;

/// An address: the 33 payload bytes `suite_id || commitment`. The suite id is always `0x01`.
///
/// Display writes the lower-case 64-character `tnis` form. FromStr applies every decoder rule of
/// PROTOCOL 5. Ord compares the payload bytes. NCE is the 33 bytes. serde is the text form.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Address([u8; 33]);

/// Why a text or payload is not an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    /// Not a bech32m string. This includes a checksum valid only under the original bech32
    /// constant.
    #[error("not a bech32m string")]
    NotBech32m,
    /// The text contains an upper-case character.
    #[error("the address must be lower case")]
    NotLowerCase,
    /// The hrp is not `tnis`. A `nis` address is refused here.
    #[error("wrong network prefix")]
    WrongHrp,
    /// The text is not 64 characters long.
    #[error("wrong length")]
    WrongLength,
    /// The padding bit of the last data symbol is not zero.
    #[error("non-zero padding")]
    NonZeroPadding,
    /// The suite id is not `0x01`.
    #[error("unknown suite id")]
    UnknownSuite,
}

impl Address {
    /// The address of an account key and a recovery commitment (both of generation 0).
    pub fn from_keys(account_pk: &AccountPublicKey, recovery_commit: &Hash32) -> Self {
        let commitment = sha3_256(&[
            TAG_ADDRESS,
            &[SUITE_S1],
            account_pk.as_bytes(),
            recovery_commit.as_bytes(),
        ]);
        let mut payload = [0u8; 33];
        for (o, b) in payload
            .iter_mut()
            .zip(core::iter::once(&SUITE_S1).chain(commitment.as_bytes().iter()))
        {
            *o = *b;
        }
        Self(payload)
    }

    /// Takes 33 payload bytes.
    ///
    /// # Errors
    ///
    /// [`AddressError::UnknownSuite`] unless the first byte is `0x01`.
    pub fn from_payload(payload: [u8; 33]) -> Result<Self, AddressError> {
        if payload.first() == Some(&SUITE_S1) {
            Ok(Self(payload))
        } else {
            Err(AddressError::UnknownSuite)
        }
    }

    /// The 33 payload bytes.
    pub const fn payload(&self) -> &[u8; 33] {
        &self.0
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        bech32::encode_lower_to_fmt::<Bech32m, _>(f, Hrp::parse_unchecked(HRP), &self.0)
            .map_err(|_| fmt::Error)
    }
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Address({self})")
    }
}

impl FromStr for Address {
    type Err = AddressError;

    /// Checks in this order: longer than 64 bytes, upper case, bech32m checksum, hrp, exact
    /// length, padding, suite id. The hrp comes before the exact length so that a `nis` address
    /// (63 characters) is `WrongHrp`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.len() > TEXT_LEN {
            return Err(AddressError::WrongLength);
        }
        if s.bytes().any(|b| b.is_ascii_uppercase()) {
            return Err(AddressError::NotLowerCase);
        }
        let checked = CheckedHrpstring::new::<Bech32m>(s).map_err(|_| AddressError::NotBech32m)?;
        if checked.hrp().as_bytes() != HRP.as_bytes() {
            return Err(AddressError::WrongHrp);
        }
        if s.len() != TEXT_LEN {
            return Err(AddressError::WrongLength);
        }
        checked
            .validate_segwit_padding()
            .map_err(|_| AddressError::NonZeroPadding)?;
        let mut payload = [0u8; 33];
        let mut count = 0usize;
        for b in checked.byte_iter() {
            let Some(slot) = payload.get_mut(count) else {
                return Err(AddressError::WrongLength);
            };
            *slot = b;
            count = count.saturating_add(1);
        }
        if count != payload.len() {
            return Err(AddressError::WrongLength);
        }
        Self::from_payload(payload)
    }
}

impl serde::Serialize for Address {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Address {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_str(hexfmt::StrVisitor {
            expecting: "a lower-case tnis address",
            parse: |text: &str| text.parse().ok(),
        })
    }
}

impl Canonical for Address {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.raw(&self.0);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Self::from_payload(dec.raw::<33>()?).map_err(|_| NceError::OutOfRange)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use crate::nce;

    const ZERO: &str = "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha";

    #[test]
    fn zero_payload() {
        let mut payload = [0u8; 33];
        payload[0] = 1;
        let a = Address::from_payload(payload).unwrap();
        assert_eq!(a.to_string(), ZERO);
        assert_eq!(ZERO.parse::<Address>(), Ok(a));
        assert_eq!(format!("{a:?}"), format!("Address({ZERO})"));
        assert_eq!(serde_json::to_string(&a).unwrap(), format!("\"{ZERO}\""));
        assert_eq!(
            serde_json::from_str::<Address>(&format!("\"{ZERO}\"")).unwrap(),
            a
        );
        assert_eq!(nce::to_bytes(&a).unwrap(), payload.to_vec());
        assert_eq!(nce::from_bytes::<Address>(&payload).unwrap(), a);
    }

    #[test]
    fn suite_is_checked_everywhere() {
        let payload = [0u8; 33];
        assert_eq!(Address::from_payload(payload), Err(AddressError::UnknownSuite));
        assert_eq!(nce::from_bytes::<Address>(&payload), Err(NceError::OutOfRange));
    }
}
