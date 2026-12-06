//! The keystore file (PROTOCOL 6.4): the phrase entropy under Argon2id and XChaCha20-Poly1305.
//!
//! ```text
//! offset  length  field
//!  0       9      magic       "NISCOA-KS"
//!  9       1      version     0x01
//! 10       1      kdf         0x01 = Argon2id, version 0x13
//! 11       4      m_kib       u32, big-endian
//! 15       4      t           u32, big-endian
//! 19       4      p           u32, big-endian
//! 23      16      salt
//! 39       1      aead        0x01 = XChaCha20-Poly1305
//! 40      24      nonce
//! 64       4      ct_len      u32, big-endian, 37
//! 68      37      ciphertext  of the payload: version 0x01, entropy (32), account_index (u32, BE)
//! 105     16      tag
//!
//! key = Argon2id(UTF-8 of NFKC(password), salt, m_kib, t, p, 32 bytes)
//! AAD = bytes 0 to 67
//! ```
//!
//! [`open`] checks the file in this order and reports the first failure:
//!
//! 1. the magic (a file shorter than 9 bytes fails here too): [`KeystoreError::NotAKeystore`].
//! 2. the version byte, before any length, because a later version may change the layout:
//!    [`KeystoreError::Unsupported`] (a file that ends before it is [`KeystoreError::BadLength`]).
//! 3. a header shorter than 68 bytes: [`KeystoreError::BadLength`].
//! 4. the kdf and aead bytes: [`KeystoreError::Unsupported`].
//! 5. `m_kib`, `t` and `p` outside the one range of PROTOCOL 6.4, which writers and readers share:
//!    [`KeystoreError::ParamsOutOfRange`].
//! 6. `ct_len` not 37, or a file length other than 121: [`KeystoreError::BadLength`].
//! 7. the password: empty ([`KeystoreError::EmptyPassword`]), then longer than
//!    [`MAX_PASSWORD_BYTES`] bytes of UTF-8 before or after NFKC
//!    ([`KeystoreError::PasswordTooLong`]).
//! 8. memory: the NFKC buffer, then the Argon2 memory: [`KeystoreError::OutOfMemory`].
//! 9. authentication fails, or the payload is not version 1:
//!    [`KeystoreError::WrongPasswordOrDamaged`].
//!
//! The grouping is normative and is what the API shows: steps 1 to 6 are `invalid_keystore`, step
//! 7 `invalid_request`, step 8 `out_of_memory` and step 9 `wrong_password`. The order inside steps
//! 1 to 6 is the reference order of this crate and is informative.
//!
//! Steps 1 to 7 look at the bytes only. A hostile file is refused before any memory is reserved
//! and before any Argon2 work. The range of step 5 caps what an accepted file can ask for at
//! 256 MiB, 16 passes and 4 lanes. The raw password length is checked first and the NFKC length is
//! counted only up to 1025 bytes, so the work of the normaliser is bounded too. Both buffers of
//! step 8 are reserved with `try_reserve_exact`, so a failure is an error value and never an
//! abort. Where the system overcommits memory, the process can still be ended when the pages are
//! first written.
//!
//! [`seal`] checks the same range and every password rule of step 7 before it draws the salt and
//! the nonce. It also refuses a password with a code point that is unassigned or private use in
//! Unicode 18.0.0 ([`KeystoreError::UnassignedCharacter`]), because only such code points could
//! normalise differently in a later Unicode version. [`open`] never refuses a password for its
//! characters.
//!
//! Secrets: the normalised password, the Argon2 memory, the key and the plaintext sit in buffers
//! that are wiped on drop. The Argon2 memory is wiped before it is freed. The NFKC normaliser of
//! `unicode-normalization` keeps a few characters in buffers of its own that are not wiped, and it
//! is not constant time in the password. Both stay on the device. XChaCha20-Poly1305 is not
//! key-committing (PROTOCOL 11 accepts this).

use core::fmt;

use argon2::{Algorithm, Argon2, Block, Version};
use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{Key, Tag, XChaCha20Poly1305, XNonce};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_public_assigned;
use zeroize::{Zeroize, Zeroizing};

use crate::Entropy;
use crate::entropy::draw;
use crate::nce::{Decoder, Encoder, NceError};

/// The length of a v1 keystore file in bytes.
pub const FILE_LEN: usize = 121;

/// The longest password in bytes of UTF-8, before and after NFKC (PROTOCOL 6.4).
pub const MAX_PASSWORD_BYTES: usize = 1024;

const MAGIC: &[u8; 9] = b"NISCOA-KS";
const VERSION: u8 = 0x01;
const KDF_ARGON2ID: u8 = 0x01;
const AEAD_XCHACHA20_POLY1305: u8 = 0x01;
/// Everything before the ciphertext. It is also the AAD.
const HEADER_LEN: usize = 68;
/// The length of the payload and of the ciphertext.
const PAYLOAD_LEN: usize = 37;
/// The version byte of a v1 payload.
const PAYLOAD_VERSION: u8 = 1;
const CT_LEN: u32 = 37;
const TAG_LEN: usize = 16;
const KEY_LEN: usize = 32;

const _: () = assert!(HEADER_LEN + PAYLOAD_LEN + TAG_LEN == FILE_LEN);

/// The one range of PROTOCOL 6.4, for writers and readers. 65 536 KiB and 3 passes are the
/// memory and passes of the second recommended option of RFC 9106 section 4.
const M_KIB_MIN: u32 = 65_536;
const M_KIB_MAX: u32 = 262_144;
const T_MIN: u32 = 3;
const T_MAX: u32 = 16;
const P_MIN: u32 = 1;
const P_MAX: u32 = 4;

/// The content of a keystore (PROTOCOL 6.4): the BIP-39 entropy of the 24-word phrase and the
/// account index of PROTOCOL 6.1.
///
/// The entropy sits in a boxed array that is wiped on drop. `Debug` writes the type name only.
/// There is no `Clone`, `Serialize`, `Display` or NCE: the 37 plaintext bytes are written and read
/// by private functions only, in a wiped buffer of exact length.
pub struct KeystorePayload {
    entropy: Box<Zeroizing<[u8; 32]>>,
    account_index: u32,
}

impl KeystorePayload {
    /// A payload that holds a copy of `entropy`.
    pub fn new(entropy: &[u8; 32], account_index: u32) -> Self {
        let mut boxed = Box::new(Zeroizing::new([0u8; 32]));
        for (o, b) in boxed.iter_mut().zip(entropy) {
            *o = *b;
        }
        Self {
            entropy: boxed,
            account_index,
        }
    }

    /// The BIP-39 entropy.
    pub fn entropy(&self) -> &[u8; 32] {
        &self.entropy
    }

    /// The `account_index` of PROTOCOL 6.1.
    pub fn account_index(&self) -> u32 {
        self.account_index
    }

    /// `version 1 || entropy || account_index` (big-endian), in a buffer that is wiped on drop.
    fn to_plaintext(&self) -> Zeroizing<[u8; PAYLOAD_LEN]> {
        let mut out = Zeroizing::new([0u8; PAYLOAD_LEN]);
        let index = self.account_index.to_be_bytes();
        let bytes = core::iter::once(&PAYLOAD_VERSION)
            .chain(self.entropy.iter())
            .chain(index.iter());
        for (o, b) in out.iter_mut().zip(bytes) {
            *o = *b;
        }
        out
    }

    /// Reads the 37 plaintext bytes. Every failure is the single error of step 9.
    fn from_plaintext(plain: &[u8; PAYLOAD_LEN]) -> Result<Self, KeystoreError> {
        let damaged = KeystoreError::WrongPasswordOrDamaged;
        let (version, rest) = plain.split_first().ok_or(damaged)?;
        let (entropy, index) = rest.split_first_chunk::<32>().ok_or(damaged)?;
        let index = <[u8; 4]>::try_from(index).map_err(|_| damaged)?;
        if *version != PAYLOAD_VERSION {
            return Err(damaged);
        }
        Ok(Self::new(entropy, u32::from_be_bytes(index)))
    }
}

impl fmt::Debug for KeystorePayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeystorePayload")
    }
}

/// Argon2id cost parameters (PROTOCOL 6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Argon2Params {
    /// Memory in KiB.
    pub m_kib: u32,
    /// Passes.
    pub t: u32,
    /// Lanes.
    pub p: u32,
}

impl Argon2Params {
    /// What a native writer uses: 256 MiB, 3 passes, 1 lane.
    pub const NATIVE: Self = Self {
        m_kib: 262_144,
        t: 3,
        p: 1,
    };
    /// What a browser writer uses: 64 MiB, 3 passes, 1 lane.
    pub const BROWSER: Self = Self {
        m_kib: 65_536,
        t: 3,
        p: 1,
    };
}

/// Why a keystore could not be written or read. No variant carries a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KeystoreError {
    /// The password is empty, or empty after NFKC.
    #[error("the password is empty")]
    EmptyPassword,
    /// The password is longer than [`MAX_PASSWORD_BYTES`] bytes of UTF-8, before or after NFKC.
    #[error("the password is too long")]
    PasswordTooLong,
    /// `seal` only: the password has a code point that is unassigned or private use in Unicode
    /// 18.0.0. `open` never refuses a password for its characters.
    #[error("the password has an unassigned or private-use character")]
    UnassignedCharacter,
    /// The file does not start with the keystore magic.
    #[error("not a Niscoa keystore")]
    NotAKeystore,
    /// An unknown version, kdf or aead byte.
    #[error("unsupported keystore version, key derivation or cipher")]
    Unsupported,
    /// Argon2 parameters outside the range of PROTOCOL 6.4.
    #[error("Argon2 parameters out of range")]
    ParamsOutOfRange,
    /// A header shorter than 68 bytes, a `ct_len` other than 37, or a file length other than 121.
    #[error("wrong keystore length")]
    BadLength,
    /// The NFKC buffer or the Argon2 memory could not be reserved.
    #[error("not enough memory for Argon2")]
    OutOfMemory,
    /// Authentication failed, or the payload is not version 1.
    #[error("wrong password or damaged file")]
    WrongPasswordOrDamaged,
    /// The random number generator failed. Nothing was written.
    #[error("the random number generator failed")]
    Entropy,
}

/// Encrypts `payload` under `password` into a v1 keystore file.
///
/// Salt and nonce are fresh bytes from `rng` on every call. Every check runs before they are
/// drawn.
///
/// # Errors
///
/// - [`KeystoreError::ParamsOutOfRange`]: a parameter outside the range of PROTOCOL 6.4.
/// - [`KeystoreError::EmptyPassword`], [`KeystoreError::PasswordTooLong`] and
///   [`KeystoreError::UnassignedCharacter`]: the password rules of PROTOCOL 6.4.
/// - [`KeystoreError::OutOfMemory`]: the NFKC buffer or the Argon2 memory could not be reserved.
/// - [`KeystoreError::Entropy`]: `rng` failed.
pub fn seal(
    payload: &KeystorePayload,
    password: &str,
    params: Argon2Params,
    rng: &mut dyn Entropy,
) -> Result<[u8; FILE_LEN], KeystoreError> {
    crate::scrub::scrubbed::<{ crate::scrub::SEAL }, _>(|| {
        check_params(params)?;
        let password = normalise(password, true)?;
        let salt = draw::<16>(rng).map_err(|_| KeystoreError::Entropy)?;
        let nonce = draw::<24>(rng).map_err(|_| KeystoreError::Entropy)?;
        let header = write_header(params, &salt, &nonce);
        let key = argon2id(password.as_bytes(), &salt, params)?;
        drop(password);
        // In place: `buffer` holds the plaintext before and the ciphertext after. The cipher refuses
        // only messages too long for its block counter, and this one is 37 bytes.
        let mut buffer = payload.to_plaintext();
        let tag = cipher(&key)
            .encrypt_inout_detached(<&XNonce>::from(&*nonce), &header, buffer.as_mut_slice().into())
            .map_err(|_| KeystoreError::BadLength)?;
        let mut file = [0u8; FILE_LEN];
        let bytes = header.iter().chain(buffer.iter()).chain(tag.iter());
        for (o, b) in file.iter_mut().zip(bytes) {
            *o = *b;
        }
        Ok(file)
    })
}

/// Decrypts a keystore file. Applies every reader rule of PROTOCOL 6.4 in the order of the module
/// documentation.
///
/// # Errors
///
/// The first failing check, as listed in the module documentation.
pub fn open(file: &[u8], password: &str) -> Result<KeystorePayload, KeystoreError> {
    crate::scrub::scrubbed::<{ crate::scrub::OPEN }, _>(|| {
        let header = read_header(file)?;
        let password = normalise(password, false)?;
        let key = argon2id(password.as_bytes(), &header.salt, header.params)?;
        drop(password);
        decrypt(file, &header.nonce, &key)
    })
}

/// The fields of a v1 header that the reader uses after its checks.
struct Header {
    params: Argon2Params,
    salt: [u8; 16],
    nonce: [u8; 24],
}

/// Steps 1 to 6 of the reader. Looks at the bytes only.
fn read_header(file: &[u8]) -> Result<Header, KeystoreError> {
    if file.get(..MAGIC.len()) != Some(MAGIC.as_slice()) {
        return Err(KeystoreError::NotAKeystore);
    }
    match file.get(MAGIC.len()) {
        None => return Err(KeystoreError::BadLength),
        Some(&v) if v != VERSION => return Err(KeystoreError::Unsupported),
        Some(_) => {}
    }
    let bytes = file.get(..HEADER_LEN).ok_or(KeystoreError::BadLength)?;
    // 68 bytes are there, so the reads below cannot run out.
    let raw = RawHeader::decode(bytes).map_err(|_| KeystoreError::BadLength)?;
    if raw.kdf != KDF_ARGON2ID || raw.aead != AEAD_XCHACHA20_POLY1305 {
        return Err(KeystoreError::Unsupported);
    }
    check_params(raw.params)?;
    if raw.ct_len != CT_LEN || file.len() != FILE_LEN {
        return Err(KeystoreError::BadLength);
    }
    Ok(Header {
        params: raw.params,
        salt: raw.salt,
        nonce: raw.nonce,
    })
}

/// The 68 header bytes, field by field.
struct RawHeader {
    kdf: u8,
    params: Argon2Params,
    salt: [u8; 16],
    aead: u8,
    nonce: [u8; 24],
    ct_len: u32,
}

impl RawHeader {
    fn decode(bytes: &[u8]) -> Result<Self, NceError> {
        let mut dec = Decoder::new(bytes);
        let _magic: [u8; 9] = dec.raw()?;
        let _version = dec.u8()?;
        let kdf = dec.u8()?;
        let m_kib = dec.u32()?;
        let t = dec.u32()?;
        let p = dec.u32()?;
        let salt = dec.raw()?;
        let aead = dec.u8()?;
        let nonce = dec.raw()?;
        let ct_len = dec.u32()?;
        dec.finish()?;
        Ok(Self {
            kdf,
            params: Argon2Params { m_kib, t, p },
            salt,
            aead,
            nonce,
            ct_len,
        })
    }
}

/// The 68 header bytes of a new file.
fn write_header(params: Argon2Params, salt: &[u8; 16], nonce: &[u8; 24]) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.raw(MAGIC);
    enc.u8(VERSION);
    enc.u8(KDF_ARGON2ID);
    enc.u32(params.m_kib);
    enc.u32(params.t);
    enc.u32(params.p);
    enc.raw(salt);
    enc.u8(AEAD_XCHACHA20_POLY1305);
    enc.raw(nonce);
    enc.u32(CT_LEN);
    enc.finish()
}

/// The range of PROTOCOL 6.4, the same for writers and readers.
fn check_params(params: Argon2Params) -> Result<(), KeystoreError> {
    let in_range = (M_KIB_MIN..=M_KIB_MAX).contains(&params.m_kib)
        && (T_MIN..=T_MAX).contains(&params.t)
        && (P_MIN..=P_MAX).contains(&params.p);
    if in_range {
        Ok(())
    } else {
        Err(KeystoreError::ParamsOutOfRange)
    }
}

/// The password rules of PROTOCOL 6.4, then NFKC in a buffer that is wiped on drop.
///
/// In order: empty, more than [`MAX_PASSWORD_BYTES`] raw bytes, for a writer a code point that
/// is unassigned or private use, then the NFKC length, counted only up to one byte past the limit.
/// Only then is the buffer reserved, at its exact length, so the text is never moved to a larger
/// buffer and no unwiped copy is left behind.
fn normalise(password: &str, writer: bool) -> Result<Zeroizing<String>, KeystoreError> {
    if password.is_empty() {
        return Err(KeystoreError::EmptyPassword);
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(KeystoreError::PasswordTooLong);
    }
    if writer && !password.chars().all(is_public_assigned) {
        return Err(KeystoreError::UnassignedCharacter);
    }
    let mut len = 0usize;
    for c in password.nfkc() {
        len = len.saturating_add(c.len_utf8());
        if len > MAX_PASSWORD_BYTES {
            return Err(KeystoreError::PasswordTooLong);
        }
    }
    let mut out = Zeroizing::new(String::new());
    out.try_reserve_exact(len)
        .map_err(|_| KeystoreError::OutOfMemory)?;
    out.extend(password.nfkc());
    // NFKC never empties a non-empty string. This line is defensive.
    if out.is_empty() {
        return Err(KeystoreError::EmptyPassword);
    }
    Ok(out)
}

/// Argon2 memory, reserved fallibly and wiped before it is freed.
struct Memory(Vec<Block>);

impl Memory {
    fn reserve(blocks: usize) -> Result<Self, KeystoreError> {
        let mut memory = Vec::new();
        memory
            .try_reserve_exact(blocks)
            .map_err(|_| KeystoreError::OutOfMemory)?;
        // The capacity is there, so this does not reallocate.
        memory.resize(blocks, Block::new());
        Ok(Self(memory))
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        for block in &mut self.0 {
            block.zeroize();
        }
    }
}

/// `Argon2id(password, salt, m_kib, t, p)`, version 0x13, 32 bytes, no secret and no associated
/// data. `params` must already be in range.
fn argon2id(
    password: &[u8],
    salt: &[u8; 16],
    params: Argon2Params,
) -> Result<Zeroizing<[u8; KEY_LEN]>, KeystoreError> {
    let params = argon2::Params::new(params.m_kib, params.t, params.p, Some(KEY_LEN))
        .map_err(|_| KeystoreError::ParamsOutOfRange)?;
    let mut memory = Memory::reserve(params.block_count())?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    // With the parameters checked, the salt 16 bytes, the output 32 bytes and the password at most
    // MAX_PASSWORD_BYTES long, Argon2 refuses nothing here. Any error is still reported.
    argon2
        .hash_password_into_with_memory(password, salt, key.as_mut_slice(), memory.0.as_mut_slice())
        .map_err(|_| KeystoreError::ParamsOutOfRange)?;
    Ok(key)
}

fn cipher(key: &Zeroizing<[u8; KEY_LEN]>) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(<&Key>::from(&**key))
}

/// Step 9: authenticate and decrypt, then decode the payload. Every failure is one error.
fn decrypt(
    file: &[u8],
    nonce: &[u8; 24],
    key: &Zeroizing<[u8; KEY_LEN]>,
) -> Result<KeystorePayload, KeystoreError> {
    let (aad, rest) = file
        .split_at_checked(HEADER_LEN)
        .ok_or(KeystoreError::BadLength)?;
    let (ciphertext, tag) = rest
        .split_at_checked(PAYLOAD_LEN)
        .ok_or(KeystoreError::BadLength)?;
    let ciphertext: &[u8; PAYLOAD_LEN] = ciphertext.try_into().map_err(|_| KeystoreError::BadLength)?;
    let tag: &[u8; TAG_LEN] = tag.try_into().map_err(|_| KeystoreError::BadLength)?;
    // The tag is checked before anything is decrypted, so `buffer` holds plaintext only after a
    // successful check.
    let mut buffer = Zeroizing::new(*ciphertext);
    cipher(key)
        .decrypt_inout_detached(
            <&XNonce>::from(nonce),
            aad,
            buffer.as_mut_slice().into(),
            <&Tag>::from(tag),
        )
        .map_err(|_| KeystoreError::WrongPasswordOrDamaged)?;
    KeystorePayload::from_plaintext(&buffer)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use crate::entropy::testing::{Counting, Failing, FailsAfterWriting};

    fn payload() -> KeystorePayload {
        KeystorePayload::new(&[0x33; 32], 0x0102_0304)
    }

    /// Parameters in range. The unit tests that use them stop before Argon2 runs.
    const IN_RANGE: Argon2Params = Argon2Params::BROWSER;

    #[test]
    fn the_normaliser_is_unicode_18() {
        // Ruling 32: `is_public_assigned` follows the crate's own Unicode version.
        assert_eq!(unicode_normalization::UNICODE_VERSION, (18, 0, 0));
    }

    #[test]
    fn memory_that_cannot_be_reserved_is_an_error() {
        // Capacity overflow, and a request no allocator can meet (2^60 bytes).
        assert_eq!(
            Memory::reserve(usize::MAX).err(),
            Some(KeystoreError::OutOfMemory)
        );
        assert_eq!(
            Memory::reserve(1usize << 50).err(),
            Some(KeystoreError::OutOfMemory)
        );
        assert_eq!(Memory::reserve(8).unwrap().0.len(), 8);
    }

    #[test]
    fn normalise_is_nfkc_in_an_exact_buffer() {
        for writer in [true, false] {
            assert_eq!(normalise("", writer).err(), Some(KeystoreError::EmptyPassword));
            let n = normalise("\u{FB01}\u{FDFA}", writer).unwrap();
            assert_eq!(n.as_str(), "\u{FB01}\u{FDFA}".nfkc().collect::<String>());
            assert!(n.starts_with("fi"));
            assert_eq!(n.capacity(), n.len(), "no reallocation");
            let n = normalise("plain", writer).unwrap();
            assert_eq!((n.as_str(), n.capacity()), ("plain", 5));
        }
    }

    #[test]
    fn password_length_is_bounded_before_and_after_nfkc() {
        assert_eq!(MAX_PASSWORD_BYTES, 1024);
        for writer in [true, false] {
            let ok = "a".repeat(1024);
            assert_eq!(normalise(&ok, writer).unwrap().len(), 1024);
            let raw = "a".repeat(1025);
            assert_eq!(
                normalise(&raw, writer).err(),
                Some(KeystoreError::PasswordTooLong)
            );
            // U+FDFA is 3 bytes and 33 after NFKC: 50 of them are 150 bytes, then 1650.
            let grows = "\u{FDFA}".repeat(50);
            assert_eq!(grows.len(), 150);
            assert_eq!(
                normalise(&grows, writer).err(),
                Some(KeystoreError::PasswordTooLong)
            );
            // 31 of them are 1023 bytes after NFKC, plus one byte is 1024.
            let edge = format!("{}a", "\u{FDFA}".repeat(31));
            assert_eq!(normalise(&edge, writer).unwrap().len(), 1024);
            let over = format!("{}ab", "\u{FDFA}".repeat(31));
            assert_eq!(
                normalise(&over, writer).err(),
                Some(KeystoreError::PasswordTooLong)
            );
            // Over the limit before NFKC only: "e" and U+0301 are 3 bytes, and NFKC makes them
            // U+00E9 of 2 bytes. 342 of them are 1026 bytes, then 684. The raw check refuses it.
            let shrinks = "e\u{301}".repeat(342);
            assert_eq!(shrinks.len(), 1026);
            assert_eq!(shrinks.nfkc().collect::<String>().len(), 684);
            assert_eq!(
                normalise(&shrinks, writer).err(),
                Some(KeystoreError::PasswordTooLong)
            );
        }
    }

    #[test]
    fn only_the_writer_refuses_unassigned_characters() {
        for c in ['\u{FFFF}', '\u{E000}', '\u{10FFFD}', '\u{50000}'] {
            let password = format!("pass{c}");
            assert_eq!(
                normalise(&password, true).err(),
                Some(KeystoreError::UnassignedCharacter),
                "{c:?}"
            );
            assert!(normalise(&password, false).is_ok(), "{c:?}");
        }
        // The raw length comes first.
        let long = format!("{}\u{FFFF}", "a".repeat(1025));
        assert_eq!(normalise(&long, true).err(), Some(KeystoreError::PasswordTooLong));
        assert_eq!(normalise("", true).err(), Some(KeystoreError::EmptyPassword));
    }

    #[test]
    fn plaintext_layout_and_round_trip() {
        let p = payload();
        let plain = p.to_plaintext();
        assert_eq!(plain[0], 1);
        assert_eq!(&plain[1..33], &[0x33; 32]);
        assert_eq!(&plain[33..], &[1, 2, 3, 4]);
        let back = KeystorePayload::from_plaintext(&plain).unwrap();
        assert_eq!((back.entropy(), back.account_index()), (&[0x33; 32], 0x0102_0304));
        for version in [0u8, 2, 255] {
            let mut other = *plain;
            other[0] = version;
            assert_eq!(
                KeystorePayload::from_plaintext(&other).err(),
                Some(KeystoreError::WrongPasswordOrDamaged)
            );
        }
        assert_eq!(format!("{p:?}"), "KeystorePayload");
    }

    #[test]
    fn parameter_bounds() {
        let ok = |m_kib, t, p| check_params(Argon2Params { m_kib, t, p }).is_ok();
        assert!(ok(65_536, 3, 1));
        assert!(ok(262_144, 16, 4));
        assert!(!ok(65_535, 3, 1));
        assert!(!ok(262_145, 3, 1));
        assert!(!ok(65_536, 2, 1));
        assert!(!ok(65_536, 17, 1));
        assert!(!ok(65_536, 3, 0));
        assert!(!ok(65_536, 3, 5));
        assert_eq!(
            Argon2Params::NATIVE,
            Argon2Params {
                m_kib: 262_144,
                t: 3,
                p: 1
            }
        );
        assert_eq!(
            Argon2Params::BROWSER,
            Argon2Params {
                m_kib: 65_536,
                t: 3,
                p: 1
            }
        );
    }

    #[test]
    fn seal_checks_everything_before_it_draws() {
        let p = payload();
        let low = Argon2Params {
            m_kib: 65_535,
            ..IN_RANGE
        };
        let long = "a".repeat(1025);
        let cases = [
            (low, "password", KeystoreError::ParamsOutOfRange),
            (IN_RANGE, "", KeystoreError::EmptyPassword),
            (IN_RANGE, long.as_str(), KeystoreError::PasswordTooLong),
            (IN_RANGE, "pass\u{E000}", KeystoreError::UnassignedCharacter),
        ];
        for (params, password, want) in cases {
            let mut rng = Counting::new();
            assert_eq!(seal(&p, password, params, &mut rng).err(), Some(want));
            assert_eq!(rng.drawn, 0, "{want:?}");
        }
    }

    #[test]
    fn a_failing_or_partial_fill_writes_nothing() {
        // Ruling 50: no byte of a failed fill is used.
        let p = payload();
        assert_eq!(
            seal(&p, "password", IN_RANGE, &mut Failing).err(),
            Some(KeystoreError::Entropy)
        );
        assert_eq!(
            seal(&p, "password", IN_RANGE, &mut FailsAfterWriting).err(),
            Some(KeystoreError::Entropy)
        );
    }

    #[test]
    fn header_round_trip() {
        let h = write_header(Argon2Params::NATIVE, &[7; 16], &[9; 24]);
        assert_eq!(h.len(), HEADER_LEN);
        let raw = RawHeader::decode(&h).unwrap();
        assert_eq!(raw.params, Argon2Params::NATIVE);
        assert_eq!((raw.kdf, raw.aead, raw.ct_len), (1, 1, 37));
        assert_eq!((raw.salt, raw.nonce), ([7; 16], [9; 24]));
    }
}
