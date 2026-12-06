//! The NCE core (PROTOCOL 7) through the public API: the byte layout of the building blocks, one
//! case per error the core can raise, and decoders that never panic and accept only canonical bytes.
//! The `niscoa-types` and `proto` types are tested by the encoding slice (`tests/nce.rs`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use niscoa_crypto::nce::{self, Canonical, Decoder, Encoder, NceError};
use niscoa_crypto::proto::Reason;
use niscoa_crypto::{
    AccountPublicKey, AccountSignature, Address, Hash32, RecoveryPublicKey, RecoverySignature,
    SessionPublicKey, SessionSignature,
};
use proptest::prelude::*;

/// A test object with one field of each building block of PROTOCOL 7.1 and 7.2.
#[derive(Debug, Clone, PartialEq)]
struct Sample {
    small: u8,
    word: u16,
    count: u32,
    amount: u64,
    big: u128,
    flag: bool,
    maybe: Option<u64>,
    fixed: [u8; 3],
    blob: Vec<u8>,
    text: String,
    items: Vec<u16>,
    sorted: Vec<[u8; 2]>,
}

const VERSION: u8 = 1;
const BLOB_MAX: u32 = 8;
const TEXT_MAX: u32 = 6;
const ITEMS_MAX: u32 = 3;
const SORTED_MAX: u32 = 4;

fn key(v: &[u8; 2]) -> Vec<u8> {
    v.to_vec()
}

impl Canonical for Sample {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.u8(VERSION);
        enc.u8(self.small);
        enc.u16(self.word);
        enc.u32(self.count);
        enc.u64(self.amount);
        enc.u128(self.big);
        enc.bool(self.flag);
        enc.option(&self.maybe)?;
        enc.raw(&self.fixed);
        enc.bytes(&self.blob, BLOB_MAX)?;
        enc.string(&self.text, TEXT_MAX)?;
        enc.list(&self.items, ITEMS_MAX)?;
        enc.sorted_list(&self.sorted, SORTED_MAX, key)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(VERSION)?;
        Ok(Self {
            small: dec.u8()?,
            word: dec.u16()?,
            count: dec.u32()?,
            amount: dec.u64()?,
            big: dec.u128()?,
            flag: dec.bool()?,
            maybe: dec.option()?,
            fixed: dec.raw()?,
            blob: dec.bytes(BLOB_MAX)?,
            text: dec.string(TEXT_MAX)?,
            items: dec.list(ITEMS_MAX)?,
            sorted: dec.sorted_list(SORTED_MAX, key)?,
        })
    }
}

fn sample() -> Sample {
    Sample {
        small: 0xab,
        word: 0x0102,
        count: 0x0304_0506,
        amount: 0x0708_090a_0b0c_0d0e,
        big: 0x0f10_1112_1314_1516_1718_191a_1b1c_1d1e,
        flag: true,
        maybe: Some(7),
        fixed: [0xc0, 0xc1, 0xc2],
        blob: vec![0xee, 0xff],
        text: "é1".to_string(),
        items: vec![9, 8],
        sorted: vec![[0, 1], [0, 2], [1, 0]],
    }
}

/// The encoding of `sample()`, written out by hand from the tables of PROTOCOL 7.1 and 7.2.
fn sample_bytes() -> Vec<u8> {
    let mut b = vec![
        0x01, // version
        0xab, // u8
        0x01, 0x02, // u16, big-endian
        0x03, 0x04, 0x05, 0x06, // u32
        0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, // u64
    ];
    b.extend_from_slice(&[
        0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d,
        0x1e, // u128
    ]);
    b.push(0x01); // bool true
    b.extend_from_slice(&[0x01, 0, 0, 0, 0, 0, 0, 0, 7]); // option: marker 1, then u64 7
    b.extend_from_slice(&[0xc0, 0xc1, 0xc2]); // [3], no length
    b.extend_from_slice(&[0, 0, 0, 2, 0xee, 0xff]); // bytes: u32 length, then bytes
    b.extend_from_slice(&[0, 0, 0, 3, 0xc3, 0xa9, b'1']); // string: length in bytes of UTF-8
    b.extend_from_slice(&[0, 0, 0, 2, 0, 9, 0, 8]); // list: u32 count, then items
    b.extend_from_slice(&[0, 0, 0, 3, 0, 1, 0, 2, 1, 0]); // sorted list
    b
}

#[test]
fn layout_matches_the_tables() {
    assert_eq!(nce::to_bytes(&sample()).unwrap(), sample_bytes());
    assert_eq!(nce::from_bytes::<Sample>(&sample_bytes()).unwrap(), sample());
}

#[test]
fn absent_option_and_empty_containers() {
    let s = Sample {
        flag: false,
        maybe: None,
        blob: vec![],
        text: String::new(),
        items: vec![],
        sorted: vec![],
        ..sample()
    };
    let b = nce::to_bytes(&s).unwrap();
    // version 1, then 1 + 2 + 4 + 8 + 16 bytes of integers, bool 0, marker 0, 3 raw bytes, four
    // zero lengths.
    assert_eq!(b.len(), 1 + 31 + 1 + 1 + 3 + 16);
    assert_eq!(b[32..34], [0, 0]);
    assert_eq!(b[37..], [0u8; 16]);
    assert_eq!(nce::from_bytes::<Sample>(&b).unwrap(), s);
}

/// Bytes of `sample()` with the field at `offset` (of `sample_bytes()`) replaced by `with`.
fn patched(offset: usize, len: usize, with: &[u8]) -> Vec<u8> {
    let mut b = sample_bytes();
    b.splice(offset..offset + len, with.iter().copied());
    b
}

// Offsets of the fields in `sample_bytes()`.
const AT_BOOL: usize = 32;
const AT_OPTION: usize = 33;
const AT_BLOB: usize = 45;
const AT_TEXT: usize = 51;
const AT_ITEMS: usize = 58;
const AT_SORTED: usize = 66;

#[test]
fn every_core_error() {
    let all = sample_bytes();
    assert_eq!(all[AT_BOOL], 1);
    assert_eq!(all[AT_OPTION], 1);
    assert_eq!(all[AT_BLOB..AT_BLOB + 4], [0, 0, 0, 2]);
    assert_eq!(all[AT_TEXT..AT_TEXT + 4], [0, 0, 0, 3]);
    assert_eq!(all[AT_ITEMS..AT_ITEMS + 4], [0, 0, 0, 2]);
    assert_eq!(all[AT_SORTED..AT_SORTED + 4], [0, 0, 0, 3]);
    let cases: Vec<(&str, Vec<u8>, NceError)> = vec![
        ("empty input", vec![], NceError::UnexpectedEnd),
        ("version 2", patched(0, 1, &[2]), NceError::UnsupportedVersion),
        ("version 0", patched(0, 1, &[0]), NceError::UnsupportedVersion),
        (
            "ends one byte early",
            all[..all.len() - 1].to_vec(),
            NceError::UnexpectedEnd,
        ),
        (
            "ends inside the u128",
            all[..20].to_vec(),
            NceError::UnexpectedEnd,
        ),
        (
            "trailing byte",
            [&all[..], &[0]].concat(),
            NceError::TrailingBytes,
        ),
        ("bool 2", patched(AT_BOOL, 1, &[2]), NceError::InvalidMarker),
        ("bool ff", patched(AT_BOOL, 1, &[0xff]), NceError::InvalidMarker),
        (
            "option marker 2",
            patched(AT_OPTION, 1, &[2]),
            NceError::InvalidMarker,
        ),
        (
            "bytes over max",
            patched(AT_BLOB, 4, &[0, 0, 0, 9]),
            NceError::TooLong,
        ),
        (
            "bytes length u32 max on a short input",
            patched(AT_BLOB, 4, &[0xff; 4]),
            NceError::TooLong,
        ),
        (
            "string over max",
            patched(AT_TEXT, 4, &[0, 0, 0, 7]),
            NceError::TooLong,
        ),
        (
            "string not UTF-8 (lone continuation byte)",
            patched(AT_TEXT + 4, 1, &[0x80]),
            NceError::InvalidUtf8,
        ),
        (
            "string not UTF-8 (overlong encoding)",
            patched(AT_TEXT + 4, 2, &[0xc0, 0x80]),
            NceError::InvalidUtf8,
        ),
        (
            "string not UTF-8 (surrogate)",
            patched(AT_TEXT + 4, 3, &[0xed, 0xa0, 0x80]),
            NceError::InvalidUtf8,
        ),
        (
            "list count over max",
            patched(AT_ITEMS, 4, &[0, 0, 0, 4]),
            NceError::TooLong,
        ),
        (
            "list count u32 max on a short input",
            patched(AT_ITEMS, 4, &[0xff; 4]),
            NceError::TooLong,
        ),
        (
            "sorted list out of order",
            patched(AT_SORTED + 4, 4, &[0, 2, 0, 1]),
            NceError::NotSorted,
        ),
        (
            "sorted list with a duplicate",
            patched(AT_SORTED + 4, 4, &[0, 1, 0, 1]),
            NceError::NotSorted,
        ),
        (
            "sorted list count over max",
            patched(AT_SORTED, 4, &[0, 0, 0, 5]),
            NceError::TooLong,
        ),
    ];
    for (name, bytes, want) in cases {
        assert_eq!(nce::from_bytes::<Sample>(&bytes), Err(want), "{name}");
    }
}

#[test]
fn huge_lengths_on_short_input_fail_before_allocating() {
    // With the largest maximum, a 4 GiB length or count on five bytes of input fails at the end of
    // the input. A decoder that reserved the length first would abort here.
    let short = [0xff, 0xff, 0xff, 0xff, 1];
    assert_eq!(Decoder::new(&short).bytes(u32::MAX), Err(NceError::UnexpectedEnd));
    assert_eq!(
        Decoder::new(&short).string(u32::MAX),
        Err(NceError::UnexpectedEnd)
    );
    assert_eq!(
        Decoder::new(&short).list::<u64>(u32::MAX),
        Err(NceError::UnexpectedEnd)
    );
    assert_eq!(
        Decoder::new(&short).raw_vec(usize::MAX),
        Err(NceError::UnexpectedEnd)
    );
    assert_eq!(Decoder::new(&short).bytes(0xffff_fffe), Err(NceError::TooLong));
}

#[test]
fn encode_refuses_what_decode_rejects() {
    let over = |f: fn(&mut Sample)| {
        let mut s = sample();
        f(&mut s);
        nce::to_bytes(&s)
    };
    assert_eq!(over(|s| s.blob = vec![0; 9]), Err(NceError::TooLong));
    assert_eq!(over(|s| s.text = "abcdefg".into()), Err(NceError::TooLong));
    // Six bytes of UTF-8, three characters: the maximum counts bytes.
    assert!(over(|s| s.text = "ééé".into()).is_ok());
    assert_eq!(over(|s| s.text = "éééa".into()), Err(NceError::TooLong));
    assert_eq!(over(|s| s.items = vec![1, 2, 3, 4]), Err(NceError::TooLong));
    assert_eq!(
        over(|s| s.sorted = vec![[1, 0], [0, 1]]),
        Err(NceError::NotSorted)
    );
    assert_eq!(
        over(|s| s.sorted = vec![[0, 1], [0, 1]]),
        Err(NceError::NotSorted)
    );
    assert_eq!(
        over(|s| s.sorted = vec![[0, 1], [0, 2], [0, 3], [0, 4], [0, 5]]),
        Err(NceError::TooLong)
    );
    // At the maximum is fine.
    assert!(over(|s| s.blob = vec![0; 8]).is_ok());
    assert!(over(|s| s.sorted = vec![[0, 1], [0, 2], [0, 3], [0, 4]]).is_ok());
}

#[test]
fn reasons() {
    let all = [
        NceError::UnexpectedEnd,
        NceError::TrailingBytes,
        NceError::InvalidTag,
        NceError::InvalidMarker,
        NceError::TooLong,
        NceError::InvalidUtf8,
        NceError::InvalidText,
        NceError::NotSorted,
        NceError::OutOfRange,
        NceError::UnsupportedVersion,
    ];
    for e in all {
        let want = if e == NceError::UnsupportedVersion {
            Reason::UnsupportedVersion
        } else {
            Reason::Malformed
        };
        assert_eq!(e.reason(), want, "{e:?}");
    }
    assert_eq!(Reason::Malformed.as_str(), "malformed");
    assert_eq!(Reason::UnsupportedVersion.as_str(), "unsupported_version");
}

#[test]
fn fixed_size_types_of_this_slice() {
    let h = Hash32([7; 32]);
    assert_eq!(nce::to_bytes(&h).unwrap(), vec![7; 32]);
    assert_eq!(nce::from_bytes::<Hash32>(&[7; 32]).unwrap(), h);
    assert_eq!(nce::from_bytes::<Hash32>(&[7; 31]), Err(NceError::UnexpectedEnd));
    assert_eq!(nce::from_bytes::<Hash32>(&[7; 33]), Err(NceError::TrailingBytes));

    let mut payload = [0u8; 33];
    payload[0] = 1;
    payload[1] = 0x99;
    let a = Address::from_payload(payload).unwrap();
    assert_eq!(nce::to_bytes(&a).unwrap(), payload.to_vec());
    assert_eq!(nce::from_bytes::<Address>(&payload).unwrap(), a);
    for suite in [0u8, 2, 0xff] {
        payload[0] = suite;
        assert_eq!(
            nce::from_bytes::<Address>(&payload),
            Err(NceError::OutOfRange),
            "suite {suite}"
        );
    }
    assert_eq!(nce::from_bytes::<Address>(&[1; 32]), Err(NceError::UnexpectedEnd));

    macro_rules! raw_type {
        ($t:ty, $len:expr) => {{
            let bytes = vec![0x5a; $len];
            let v = nce::from_bytes::<$t>(&bytes).unwrap();
            assert_eq!(v.as_bytes()[..], bytes[..]);
            assert_eq!(nce::to_bytes(&v).unwrap(), bytes);
            assert_eq!(
                nce::from_bytes::<$t>(&bytes[..$len - 1]),
                Err(NceError::UnexpectedEnd)
            );
            assert_eq!(
                nce::from_bytes::<$t>(&[&bytes[..], &[0]].concat()),
                Err(NceError::TrailingBytes)
            );
        }};
    }
    raw_type!(AccountPublicKey, 2624);
    raw_type!(AccountSignature, 4691);
    raw_type!(SessionPublicKey, 1984);
    raw_type!(SessionSignature, 3373);
    raw_type!(RecoveryPublicKey, 64);
    raw_type!(RecoverySignature, 29792);
}

/// Decodes `bytes` as `T`. When that succeeds, the bytes must be the one encoding of the value.
fn decode_is_canonical<T: Canonical>(bytes: &[u8]) {
    if let Ok(v) = nce::from_bytes::<T>(bytes) {
        assert_eq!(nce::to_bytes(&v).unwrap(), bytes);
    }
}

fn sample_strategy() -> impl Strategy<Value = Sample> {
    (
        (
            any::<u8>(),
            any::<u16>(),
            any::<u32>(),
            any::<u64>(),
            any::<u128>(),
            any::<bool>(),
        ),
        (
            any::<Option<u64>>(),
            any::<[u8; 3]>(),
            proptest::collection::vec(any::<u8>(), 0..=8),
            "\\PC{0,2}",
            proptest::collection::vec(any::<u16>(), 0..=3),
            proptest::collection::btree_set(any::<[u8; 2]>(), 0..=4),
        ),
    )
        .prop_filter("text fits", |(_, (_, _, _, t, _, _))| t.len() <= 6)
        .prop_map(
            |((small, word, count, amount, big, flag), (maybe, fixed, blob, text, items, sorted))| Sample {
                small,
                word,
                count,
                amount,
                big,
                flag,
                maybe,
                fixed,
                blob,
                text,
                items,
                sorted: sorted.into_iter().collect(),
            },
        )
}

proptest! {
    #[test]
    fn round_trip(s in sample_strategy()) {
        let b = nce::to_bytes(&s).unwrap();
        prop_assert_eq!(nce::from_bytes::<Sample>(&b).unwrap(), s);
    }

    #[test]
    fn decoders_never_panic_and_accept_only_canonical_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..96)) {
        decode_is_canonical::<Sample>(&bytes);
        decode_is_canonical::<Hash32>(&bytes);
        decode_is_canonical::<Address>(&bytes);
        decode_is_canonical::<RecoveryPublicKey>(&bytes);
        decode_is_canonical::<AccountPublicKey>(&bytes);
        decode_is_canonical::<SessionSignature>(&bytes);
    }

    #[test]
    fn one_changed_byte_never_panics(s in sample_strategy(), at in any::<prop::sample::Index>(), x in 1u8..=255) {
        let mut b = nce::to_bytes(&s).unwrap();
        let i = at.index(b.len());
        b[i] ^= x;
        decode_is_canonical::<Sample>(&b);
    }
}
