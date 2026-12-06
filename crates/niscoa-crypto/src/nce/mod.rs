//! The Niscoa canonical encoding (NCE, PROTOCOL 7).
//!
//! Everything that is signed or hashed is NCE. Every value has exactly one encoding, and a decoder
//! accepts exactly those encodings.
//!
//! - `encode` refuses exactly the values that `decode` rejects.
//! - A length or count is compared with its maximum before any memory is reserved for the content.
//! - A sorted list is strictly ascending in the byte order of PROTOCOL 7.2, on both paths.
//! - The version byte of an object is read first ([`Decoder::version`]).
//!
//! This file is the core. `types.rs` implements [`Canonical`] for the `niscoa-types` types.

mod types;

use crate::proto::Reason;

/// Why bytes do not decode, or a value does not encode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NceError {
    /// The input ends before the object does.
    #[error("input ends early")]
    UnexpectedEnd,
    /// Bytes are left after the object.
    #[error("bytes left after the object")]
    TrailingBytes,
    /// An unknown or reserved enum tag, or tag 0.
    #[error("unknown, reserved or zero tag")]
    InvalidTag,
    /// A `bool` or option marker other than 0 or 1.
    #[error("marker is not 0 or 1")]
    InvalidMarker,
    /// A length or count above its maximum.
    #[error("length or count above its maximum")]
    TooLong,
    /// A string that is not well-formed UTF-8.
    #[error("not well-formed UTF-8")]
    InvalidUtf8,
    /// Text that breaks its grammar, or is empty where it may not be.
    #[error("text breaks its grammar")]
    InvalidText,
    /// A sorted list that is not strictly ascending.
    #[error("list is not strictly ascending")]
    NotSorted,
    /// A value outside the range its type or field states.
    #[error("value out of range")]
    OutOfRange,
    /// A `version` field with another value than the one PROTOCOL states.
    #[error("unsupported version")]
    UnsupportedVersion,
}

impl NceError {
    /// The refusal reason of PROTOCOL 7.4: `unsupported_version` for a wrong version, `malformed`
    /// for everything else.
    pub const fn reason(&self) -> Reason {
        match self {
            Self::UnsupportedVersion => Reason::UnsupportedVersion,
            _ => Reason::Malformed,
        }
    }
}

/// A type with a canonical encoding.
pub trait Canonical: Sized {
    /// The longest input [`from_bytes`] reads for this type. A longer input is
    /// [`NceError::TooLong`] before any byte of it is decoded. Types without a bound of their own
    /// keep the default.
    const MAX_LEN: usize = usize::MAX;

    /// Appends the encoding of `self`. Fails for exactly the values that [`Canonical::decode`]
    /// would reject.
    ///
    /// # Errors
    ///
    /// The value has no canonical encoding.
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError>;

    /// Reads one value.
    ///
    /// # Errors
    ///
    /// The bytes are not the canonical encoding of a value of this type.
    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError>;
}

/// Encodes `value`.
///
/// # Errors
///
/// The value has no canonical encoding.
pub fn to_bytes<T: Canonical>(value: &T) -> Result<Vec<u8>, NceError> {
    let mut enc = Encoder::new();
    value.encode(&mut enc)?;
    Ok(enc.finish())
}

/// Decodes one value that takes all of `bytes`.
///
/// # Errors
///
/// The bytes are not exactly one canonical encoding. Bytes left over give
/// [`NceError::TrailingBytes`]. More than [`Canonical::MAX_LEN`] bytes give
/// [`NceError::TooLong`], checked first.
pub fn from_bytes<T: Canonical>(bytes: &[u8]) -> Result<T, NceError> {
    if bytes.len() > T::MAX_LEN {
        return Err(NceError::TooLong);
    }
    let mut dec = Decoder::new(bytes);
    let value = T::decode(&mut dec)?;
    dec.finish()?;
    Ok(value)
}

/// Checks that `items` is strictly ascending under `key` (PROTOCOL 7.2 "Order"). `Vec<u8>`
/// compares as unsigned bytes from the first on, and a prefix sorts first.
fn strictly_ascending<T>(items: &[T], key: fn(&T) -> Vec<u8>) -> bool {
    let mut previous: Option<Vec<u8>> = None;
    for item in items {
        let k = key(item);
        if let Some(p) = &previous
            && *p >= k
        {
            return false;
        }
        previous = Some(k);
    }
    true
}

/// The output buffer of an encoding.
#[derive(Default)]
pub struct Encoder {
    out: Vec<u8>,
}

/// Shows the length only. The bytes may be a secret (a keystore payload).
impl core::fmt::Debug for Encoder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Encoder").field("len", &self.out.len()).finish()
    }
}

impl Encoder {
    /// An empty encoder.
    pub fn new() -> Self {
        Self { out: Vec::new() }
    }

    /// `u8`.
    pub fn u8(&mut self, v: u8) {
        self.out.push(v);
    }

    /// `u16`, big-endian.
    pub fn u16(&mut self, v: u16) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }

    /// `u32`, big-endian.
    pub fn u32(&mut self, v: u32) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }

    /// `u64`, big-endian.
    pub fn u64(&mut self, v: u64) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }

    /// `u128`, big-endian.
    pub fn u128(&mut self, v: u128) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }

    /// `bool`: `0x00` or `0x01`.
    pub fn bool(&mut self, v: bool) {
        self.out.push(u8::from(v));
    }

    /// `[n]`: the bytes, with no length prefix.
    pub fn raw(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    /// A `u32` length that is at most `max`.
    fn length(&mut self, len: usize, max: u32) -> Result<(), NceError> {
        let len = u32::try_from(len).map_err(|_| NceError::TooLong)?;
        if len > max {
            return Err(NceError::TooLong);
        }
        self.u32(len);
        Ok(())
    }

    /// `bytes(max)`: a `u32` length, then the bytes.
    ///
    /// # Errors
    ///
    /// [`NceError::TooLong`] when there are more than `max` bytes.
    pub fn bytes(&mut self, bytes: &[u8], max: u32) -> Result<(), NceError> {
        self.length(bytes.len(), max)?;
        self.raw(bytes);
        Ok(())
    }

    /// `string(max)`: a `u32` length in bytes, then the UTF-8 bytes.
    ///
    /// # Errors
    ///
    /// [`NceError::TooLong`] when the text has more than `max` bytes.
    pub fn string(&mut self, text: &str, max: u32) -> Result<(), NceError> {
        self.bytes(text.as_bytes(), max)
    }

    /// `option<T>`: `0x00`, or `0x01` then the value.
    ///
    /// # Errors
    ///
    /// The value does not encode.
    pub fn option<T: Canonical>(&mut self, value: &Option<T>) -> Result<(), NceError> {
        match value {
            None => {
                self.u8(0);
                Ok(())
            }
            Some(v) => {
                self.u8(1);
                v.encode(self)
            }
        }
    }

    /// `list<T>(max)`: a `u32` count, then the items.
    ///
    /// # Errors
    ///
    /// [`NceError::TooLong`] for more than `max` items, or an item does not encode.
    pub fn list<T: Canonical>(&mut self, items: &[T], max: u32) -> Result<(), NceError> {
        self.length(items.len(), max)?;
        for item in items {
            item.encode(self)?;
        }
        Ok(())
    }

    /// A list that PROTOCOL says is sorted: strictly ascending under `key`.
    ///
    /// # Errors
    ///
    /// [`NceError::NotSorted`], or the errors of [`Encoder::list`].
    pub fn sorted_list<T: Canonical>(
        &mut self,
        items: &[T],
        max: u32,
        key: fn(&T) -> Vec<u8>,
    ) -> Result<(), NceError> {
        if u32::try_from(items.len()).map_or(true, |n| n > max) {
            return Err(NceError::TooLong);
        }
        if !strictly_ascending(items, key) {
            return Err(NceError::NotSorted);
        }
        self.list(items, max)
    }

    /// The encoded bytes.
    pub fn finish(self) -> Vec<u8> {
        self.out
    }
}

/// Reads an encoding from a byte slice.
pub struct Decoder<'a> {
    input: &'a [u8],
}

/// Shows the number of bytes left only. The bytes may be a secret.
impl core::fmt::Debug for Decoder<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Decoder")
            .field("remaining", &self.input.len())
            .finish()
    }
}

impl<'a> Decoder<'a> {
    /// A decoder at the start of `bytes`.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { input: bytes }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], NceError> {
        if n > self.input.len() {
            return Err(NceError::UnexpectedEnd);
        }
        let (head, tail) = self.input.split_at(n);
        self.input = tail;
        Ok(head)
    }

    /// `[n]`.
    ///
    /// # Errors
    ///
    /// [`NceError::UnexpectedEnd`].
    pub fn raw<const N: usize>(&mut self) -> Result<[u8; N], NceError> {
        let (head, tail) = self
            .input
            .split_first_chunk::<N>()
            .ok_or(NceError::UnexpectedEnd)?;
        self.input = tail;
        Ok(*head)
    }

    /// `len` raw bytes. Fails before allocating when fewer bytes are left.
    ///
    /// # Errors
    ///
    /// [`NceError::UnexpectedEnd`].
    pub fn raw_vec(&mut self, len: usize) -> Result<Vec<u8>, NceError> {
        self.take(len).map(<[u8]>::to_vec)
    }

    /// `u8`.
    ///
    /// # Errors
    ///
    /// [`NceError::UnexpectedEnd`].
    pub fn u8(&mut self) -> Result<u8, NceError> {
        self.raw::<1>().map(u8::from_be_bytes)
    }

    /// `u16`, big-endian.
    ///
    /// # Errors
    ///
    /// [`NceError::UnexpectedEnd`].
    pub fn u16(&mut self) -> Result<u16, NceError> {
        self.raw::<2>().map(u16::from_be_bytes)
    }

    /// `u32`, big-endian.
    ///
    /// # Errors
    ///
    /// [`NceError::UnexpectedEnd`].
    pub fn u32(&mut self) -> Result<u32, NceError> {
        self.raw::<4>().map(u32::from_be_bytes)
    }

    /// `u64`, big-endian.
    ///
    /// # Errors
    ///
    /// [`NceError::UnexpectedEnd`].
    pub fn u64(&mut self) -> Result<u64, NceError> {
        self.raw::<8>().map(u64::from_be_bytes)
    }

    /// `u128`, big-endian.
    ///
    /// # Errors
    ///
    /// [`NceError::UnexpectedEnd`].
    pub fn u128(&mut self) -> Result<u128, NceError> {
        self.raw::<16>().map(u128::from_be_bytes)
    }

    /// `bool`.
    ///
    /// # Errors
    ///
    /// [`NceError::InvalidMarker`] for a byte other than 0 or 1.
    pub fn bool(&mut self) -> Result<bool, NceError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(NceError::InvalidMarker),
        }
    }

    /// The version byte of an object. It is read before anything else of the object.
    ///
    /// # Errors
    ///
    /// [`NceError::UnsupportedVersion`] when it is not `expected`.
    pub fn version(&mut self, expected: u8) -> Result<(), NceError> {
        if self.u8()? == expected {
            Ok(())
        } else {
            Err(NceError::UnsupportedVersion)
        }
    }

    /// A `u32` length or count that is at most `max`.
    fn length(&mut self, max: u32) -> Result<usize, NceError> {
        let len = self.u32()?;
        if len > max {
            return Err(NceError::TooLong);
        }
        usize::try_from(len).map_err(|_| NceError::TooLong)
    }

    /// `bytes(max)`.
    ///
    /// # Errors
    ///
    /// [`NceError::TooLong`] before any allocation, or [`NceError::UnexpectedEnd`].
    pub fn bytes(&mut self, max: u32) -> Result<Vec<u8>, NceError> {
        let len = self.length(max)?;
        self.raw_vec(len)
    }

    /// `string(max)`.
    ///
    /// # Errors
    ///
    /// The errors of [`Decoder::bytes`], or [`NceError::InvalidUtf8`].
    pub fn string(&mut self, max: u32) -> Result<String, NceError> {
        let len = self.length(max)?;
        let bytes = self.take(len)?;
        core::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| NceError::InvalidUtf8)
    }

    /// `option<T>`.
    ///
    /// # Errors
    ///
    /// [`NceError::InvalidMarker`], or the value does not decode.
    pub fn option<T: Canonical>(&mut self) -> Result<Option<T>, NceError> {
        match self.u8()? {
            0 => Ok(None),
            1 => T::decode(self).map(Some),
            _ => Err(NceError::InvalidMarker),
        }
    }

    /// `list<T>(max)`.
    ///
    /// # Errors
    ///
    /// [`NceError::TooLong`] before any allocation, or an item does not decode.
    pub fn list<T: Canonical>(&mut self, max: u32) -> Result<Vec<T>, NceError> {
        let count = self.length(max)?;
        // Every item takes at least one byte, so the bytes left bound the useful capacity.
        let mut items = Vec::with_capacity(count.min(self.input.len()));
        for _ in 0..count {
            items.push(T::decode(self)?);
        }
        Ok(items)
    }

    /// A list that PROTOCOL says is sorted.
    ///
    /// # Errors
    ///
    /// The errors of [`Decoder::list`], or [`NceError::NotSorted`].
    pub fn sorted_list<T: Canonical>(
        &mut self,
        max: u32,
        key: fn(&T) -> Vec<u8>,
    ) -> Result<Vec<T>, NceError> {
        let items = self.list(max)?;
        if strictly_ascending(&items, key) {
            Ok(items)
        } else {
            Err(NceError::NotSorted)
        }
    }

    /// Ends decoding.
    ///
    /// # Errors
    ///
    /// [`NceError::TrailingBytes`] when input is left.
    pub fn finish(self) -> Result<(), NceError> {
        if self.input.is_empty() {
            Ok(())
        } else {
            Err(NceError::TrailingBytes)
        }
    }
}

macro_rules! canonical_uint {
    ($($t:ident),*) => {$(
        impl Canonical for $t {
            fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
                enc.$t(*self);
                Ok(())
            }

            fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
                dec.$t()
            }
        }
    )*};
}

canonical_uint!(u8, u16, u32, u64, u128);

impl Canonical for bool {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.bool(*self);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.bool()
    }
}

impl<const N: usize> Canonical for [u8; N] {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.raw(self);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.raw::<N>()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn debug_shows_lengths_only() {
        let secret = [0x5a_u8, 0xa5, 0x3c];
        let mut enc = Encoder::new();
        enc.raw(&secret);
        let mut dec = Decoder::new(&secret);
        assert_eq!(dec.u8(), Ok(0x5a));
        assert_eq!(format!("{enc:?}"), "Encoder { len: 3 }");
        assert_eq!(format!("{dec:?}"), "Decoder { remaining: 2 }");
    }

    #[test]
    fn integers_are_big_endian() {
        let mut enc = Encoder::new();
        enc.u8(1);
        enc.u16(0x0203);
        enc.u32(0x0405_0607);
        enc.u64(0x0809_0a0b_0c0d_0e0f);
        enc.u128(1);
        enc.bool(true);
        enc.bool(false);
        let bytes = enc.finish();
        let mut expected = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        expected.extend_from_slice(&[0; 15]);
        expected.extend_from_slice(&[1, 1, 0]);
        assert_eq!(bytes, expected);

        let mut dec = Decoder::new(&bytes);
        assert_eq!(dec.u8(), Ok(1));
        assert_eq!(dec.u16(), Ok(0x0203));
        assert_eq!(dec.u32(), Ok(0x0405_0607));
        assert_eq!(dec.u64(), Ok(0x0809_0a0b_0c0d_0e0f));
        assert_eq!(dec.u128(), Ok(1));
        assert_eq!(dec.bool(), Ok(true));
        assert_eq!(dec.bool(), Ok(false));
        assert_eq!(dec.finish(), Ok(()));
    }

    #[test]
    fn markers() {
        assert_eq!(Decoder::new(&[2]).bool(), Err(NceError::InvalidMarker));
        assert_eq!(Decoder::new(&[2, 0]).option::<u8>(), Err(NceError::InvalidMarker));
        assert_eq!(Decoder::new(&[0]).option::<u8>(), Ok(None));
        assert_eq!(Decoder::new(&[1, 9]).option::<u8>(), Ok(Some(9)));
        let mut enc = Encoder::new();
        enc.option(&Some(9u8)).unwrap();
        enc.option::<u8>(&None).unwrap();
        assert_eq!(enc.finish(), vec![1, 9, 0]);
    }

    #[test]
    fn ends_and_trailing_bytes() {
        assert_eq!(Decoder::new(&[0, 0, 0]).u32(), Err(NceError::UnexpectedEnd));
        assert_eq!(from_bytes::<u16>(&[0]), Err(NceError::UnexpectedEnd));
        assert_eq!(from_bytes::<u16>(&[0, 1, 2]), Err(NceError::TrailingBytes));
        assert_eq!(from_bytes::<u16>(&[0, 1]), Ok(1));
        assert_eq!(to_bytes(&0x0102u16), Ok(vec![1, 2]));
    }

    #[test]
    fn lengths_are_checked_before_allocation() {
        // A length of u32::MAX on a four-byte input: refused by the maximum, then by the input end.
        let input = [0xff, 0xff, 0xff, 0xff];
        assert_eq!(Decoder::new(&input).bytes(128), Err(NceError::TooLong));
        assert_eq!(Decoder::new(&input).bytes(u32::MAX), Err(NceError::UnexpectedEnd));
        assert_eq!(
            Decoder::new(&input).list::<u8>(u32::MAX),
            Err(NceError::UnexpectedEnd)
        );
        assert_eq!(
            Decoder::new(&input).string(u32::MAX),
            Err(NceError::UnexpectedEnd)
        );
        let mut enc = Encoder::new();
        assert_eq!(enc.bytes(&[0; 3], 2), Err(NceError::TooLong));
        assert_eq!(enc.string("abc", 2), Err(NceError::TooLong));
        assert_eq!(enc.list(&[1u8, 2, 3], 2), Err(NceError::TooLong));
        assert_eq!(enc.finish(), Vec::<u8>::new(), "a refused value writes nothing");
    }

    #[test]
    fn strings() {
        let mut enc = Encoder::new();
        enc.string("hé", 8).unwrap();
        let bytes = enc.finish();
        assert_eq!(bytes, vec![0, 0, 0, 3, b'h', 0xc3, 0xa9]);
        assert_eq!(from_bytes_string(&bytes), Ok("hé".to_owned()));
        assert_eq!(from_bytes_string(&[0, 0, 0, 1, 0xff]), Err(NceError::InvalidUtf8));
        assert_eq!(
            from_bytes_string(&[0, 0, 0, 2, 0xc3]),
            Err(NceError::UnexpectedEnd)
        );
    }

    fn from_bytes_string(bytes: &[u8]) -> Result<String, NceError> {
        let mut dec = Decoder::new(bytes);
        let s = dec.string(8)?;
        dec.finish()?;
        Ok(s)
    }

    fn key(v: &[u8; 2]) -> Vec<u8> {
        v.to_vec()
    }

    #[test]
    fn sorted_lists() {
        let sorted = [[0u8, 1], [0, 2], [1, 0]];
        let mut enc = Encoder::new();
        enc.sorted_list(&sorted, 8, key).unwrap();
        let bytes = enc.finish();
        let mut dec = Decoder::new(&bytes);
        assert_eq!(dec.sorted_list(8, key), Ok(sorted.to_vec()));

        let duplicate = [[0u8, 1], [0, 1]];
        let unsorted = [[0u8, 2], [0, 1]];
        for items in [&duplicate[..], &unsorted[..]] {
            assert_eq!(
                Encoder::new().sorted_list(items, 8, key),
                Err(NceError::NotSorted)
            );
            let mut enc = Encoder::new();
            enc.list(items, 8).unwrap();
            let bytes = enc.finish();
            assert_eq!(Decoder::new(&bytes).sorted_list(8, key), Err(NceError::NotSorted));
        }
        assert_eq!(
            Encoder::new().sorted_list(&sorted, 2, key),
            Err(NceError::TooLong)
        );
    }

    #[test]
    fn prefix_sorts_first() {
        let shorter_first = [b"AB".to_vec(), b"ABC".to_vec()];
        assert!(strictly_ascending(&shorter_first, |v| v.clone()));
        let longer_first = [b"ABC".to_vec(), b"AB".to_vec()];
        assert!(!strictly_ascending(&longer_first, |v| v.clone()));
    }

    #[test]
    fn version_is_checked() {
        assert_eq!(Decoder::new(&[1]).version(1), Ok(()));
        assert_eq!(Decoder::new(&[2]).version(1), Err(NceError::UnsupportedVersion));
        assert_eq!(Decoder::new(&[]).version(1), Err(NceError::UnexpectedEnd));
        assert_eq!(NceError::UnsupportedVersion.reason(), Reason::UnsupportedVersion);
        assert_eq!(NceError::TooLong.reason(), Reason::Malformed);
    }
}
