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
//! 68      37      ciphertext  of NCE(KeystorePayload)
//! 105     16      tag
//!
//! key = Argon2id(UTF-8 of NFKC(password), salt, m_kib, t, p, 32 bytes)
//! AAD = bytes 0 to 67
//! ```
//!
//! [`open`] checks the file in this order and reports the first failure:
//!
//! 1. the magic (a file shorter than 9 bytes fails here too): [`KeystoreError::NotAKeystore`];
//! 2. the version byte, before any length, because a later version may change the layout:
//!    [`KeystoreError::Unsupported`] (a file that ends before it is [`KeystoreError::BadLength`]);
//! 3. a header shorter than 68 bytes: [`KeystoreError::BadLength`];
//! 4. the kdf and aead bytes: [`KeystoreError::Unsupported`];
//! 5. `m_kib`, `t` and `p` against the bounds of PROTOCOL 6.4 and the reader's
//!    [`ReaderLimits`]: [`KeystoreError::ParamsOutOfRange`];
//! 6. `ct_len` not 37, or a file length other than 121: [`KeystoreError::BadLength`];
//! 7. an empty password: [`KeystoreError::EmptyPassword`];
//! 8. the Argon2 memory cannot be reserved: [`KeystoreError::OutOfMemory`];
//! 9. authentication fails, or the payload does not decode under PROTOCOL 7.4:
//!    [`KeystoreError::WrongPasswordOrDamaged`].
//!
//! Steps 1 to 7 look at the bytes only. A hostile file is refused before any memory is reserved
//! and before any Argon2 work. The bounds of step 5 cap what an accepted file can ask for: at most
//! 1 GiB natively and 256 MiB in a browser, 16 passes and 4 lanes. The Argon2 memory is reserved
//! with `try_reserve_exact`, so a failure is an error value and never an abort.
//!
//! [`seal`] refuses parameters that any reader rejects, the browser cap included, so every file it
//! writes opens in every reader (PROTOCOL 6.4: browser and CLI keystores are interchangeable). It
//! checks all its inputs before it draws the salt and the nonce.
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
use zeroize::{Zeroize, Zeroizing};

use crate::Entropy;
use crate::entropy::draw;
use crate::nce::{self, Canonical, Decoder, Encoder, NceError};

/// The length of a v1 keystore file in bytes.
pub const FILE_LEN: usize = 121;

const MAGIC: &[u8; 9] = b"NISCOA-KS";
const VERSION: u8 = 0x01;
const KDF_ARGON2ID: u8 = 0x01;
const AEAD_XCHACHA20_POLY1305: u8 = 0x01;
/// Everything before the ciphertext. It is also the AAD.
const HEADER_LEN: usize = 68;
/// The length of `NCE(KeystorePayload)` and of the ciphertext.
const PAYLOAD_LEN: usize = 37;
const CT_LEN: u32 = 37;
const TAG_LEN: usize = 16;
const KEY_LEN: usize = 32;

const _: () = assert!(HEADER_LEN + PAYLOAD_LEN + TAG_LEN == FILE_LEN);

/// Reader bounds of PROTOCOL 6.4. The lower bounds are the OWASP minimum.
const M_KIB_MIN: u32 = 19_456;
const M_KIB_MAX: u32 = 1_048_576;
const M_KIB_BROWSER_MAX: u32 = 262_144;
const T_MIN: u32 = 2;
const T_MAX: u32 = 16;
const P_MIN: u32 = 1;
const P_MAX: u32 = 4;

/// The content of a keystore (PROTOCOL 6.4): the BIP-39 entropy of the 24-word phrase and the
/// account index of PROTOCOL 6.1.
///
/// `Debug` writes the type name only. There is no `Clone`, `Serialize` or `Display`. The entropy
/// is wiped on drop.
pub struct KeystorePayload {
    /// Always [`KeystorePayload::VERSION`].
    pub version: u8,
    /// The BIP-39 entropy.
    pub entropy: Zeroizing<[u8; 32]>,
    /// The `account_index` of PROTOCOL 6.1.
    pub account_index: u32,
}

impl KeystorePayload {
    /// The `version` of a v1 payload.
    pub const VERSION: u8 = 1;

    /// `NCE(self)`, written straight into a buffer that is wiped on drop. `nce::to_bytes` would
    /// grow a `Vec` and leave copies of the entropy in freed memory.
    fn to_plaintext(&self) -> Result<Zeroizing<[u8; PAYLOAD_LEN]>, KeystoreError> {
        if self.version != Self::VERSION {
            return Err(KeystoreError::Unsupported);
        }
        let mut out = Zeroizing::new([0u8; PAYLOAD_LEN]);
        let (version, rest) = out.split_at_mut(1);
        let (entropy, index) = rest.split_at_mut(32);
        version.copy_from_slice(&[self.version]);
        entropy.copy_from_slice(self.entropy.as_slice());
        index.copy_from_slice(&self.account_index.to_be_bytes());
        Ok(out)
    }
}

impl fmt::Debug for KeystorePayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeystorePayload")
    }
}

/// `version u8 = 1 || entropy [32] || account_index u32` (37 bytes).
impl Canonical for KeystorePayload {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        if self.version != Self::VERSION {
            return Err(NceError::UnsupportedVersion);
        }
        enc.u8(self.version);
        enc.raw(self.entropy.as_slice());
        enc.u32(self.account_index);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(Self::VERSION)?;
        let read = Zeroizing::new(dec.raw_vec(32)?);
        let mut entropy = Zeroizing::new([0u8; 32]);
        for (o, b) in entropy.iter_mut().zip(read.iter()) {
            *o = *b;
        }
        let account_index = dec.u32()?;
        Ok(Self {
            version: Self::VERSION,
            entropy,
            account_index,
        })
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

/// Where a keystore is read. A browser reader also rejects `m_kib` above 262 144.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderLimits {
    /// A native reader: `m_kib` up to 1 048 576.
    Native,
    /// A reader in a browser: `m_kib` up to 262 144.
    Browser,
}

impl ReaderLimits {
    const fn max_m_kib(self) -> u32 {
        match self {
            Self::Native => M_KIB_MAX,
            Self::Browser => M_KIB_BROWSER_MAX,
        }
    }
}

/// Why a keystore could not be written or read. No variant carries a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KeystoreError {
    /// The password is empty, or empty after NFKC.
    #[error("the password is empty")]
    EmptyPassword,
    /// The file does not start with the keystore magic.
    #[error("not a Niscoa keystore")]
    NotAKeystore,
    /// An unknown version, kdf or aead byte. `seal` also reports a payload of another version.
    #[error("unsupported keystore version, key derivation or cipher")]
    Unsupported,
    /// Argon2 parameters outside the bounds of PROTOCOL 6.4 for this reader, or for every reader
    /// when writing. Also a password of 2^32 bytes or more, which Argon2id does not take.
    #[error("Argon2 parameters out of range")]
    ParamsOutOfRange,
    /// A header shorter than 68 bytes, a `ct_len` other than 37, or a file length other than 121.
    #[error("wrong keystore length")]
    BadLength,
    /// The Argon2 memory could not be reserved.
    #[error("not enough memory for Argon2")]
    OutOfMemory,
    /// Authentication failed, or the payload does not decode.
    #[error("wrong password or damaged file")]
    WrongPasswordOrDamaged,
    /// The random number generator failed. Nothing was written.
    #[error("the random number generator failed")]
    Entropy,
}

/// Encrypts `payload` under `password` into a v1 keystore file.
///
/// Salt and nonce are fresh bytes from `rng` on every call.
///
/// # Errors
///
/// - [`KeystoreError::Unsupported`]: `payload.version` is not 1.
/// - [`KeystoreError::ParamsOutOfRange`]: a parameter that any reader would reject, `m_kib` above
///   262 144 included.
/// - [`KeystoreError::EmptyPassword`].
/// - [`KeystoreError::Entropy`]: `rng` failed.
/// - [`KeystoreError::OutOfMemory`]: the Argon2 memory could not be reserved.
pub fn seal(
    payload: &KeystorePayload,
    password: &str,
    params: Argon2Params,
    rng: &mut dyn Entropy,
) -> Result<[u8; FILE_LEN], KeystoreError> {
    let mut buffer = payload.to_plaintext()?;
    check_params(params, ReaderLimits::Browser)?;
    let password = normalise(password)?;
    let salt = draw::<16>(rng).map_err(|_| KeystoreError::Entropy)?;
    let nonce = draw::<24>(rng).map_err(|_| KeystoreError::Entropy)?;
    let header = write_header(params, &salt, &nonce);
    let key = argon2id(password.as_bytes(), &salt, params)?;
    drop(password);
    // In place: `buffer` holds the plaintext before and the ciphertext after. The cipher refuses
    // only messages too long for its block counter, and this one is 37 bytes.
    let tag = cipher(&key)
        .encrypt_inout_detached(<&XNonce>::from(&*nonce), &header, buffer.as_mut_slice().into())
        .map_err(|_| KeystoreError::BadLength)?;
    let mut enc = Encoder::new();
    enc.raw(&header);
    enc.raw(buffer.as_slice());
    enc.raw(&tag);
    <[u8; FILE_LEN]>::try_from(enc.finish().as_slice()).map_err(|_| KeystoreError::BadLength)
}

/// Decrypts a keystore file. Applies every reader rule of PROTOCOL 6.4 in the order of the module
/// documentation.
///
/// # Errors
///
/// The first failing check, as listed in the module documentation.
pub fn open(file: &[u8], password: &str, limits: ReaderLimits) -> Result<KeystorePayload, KeystoreError> {
    let header = read_header(file, limits)?;
    let password = normalise(password)?;
    let key = argon2id(password.as_bytes(), &header.salt, header.params)?;
    drop(password);
    decrypt(file, &header.nonce, &key)
}

/// The fields of a v1 header that the reader uses after its checks.
struct Header {
    params: Argon2Params,
    salt: [u8; 16],
    nonce: [u8; 24],
}

/// Steps 1 to 6 of the reader. Looks at the bytes only.
fn read_header(file: &[u8], limits: ReaderLimits) -> Result<Header, KeystoreError> {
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
    check_params(raw.params, limits)?;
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

/// The reader bounds of PROTOCOL 6.4 under `limits`.
fn check_params(params: Argon2Params, limits: ReaderLimits) -> Result<(), KeystoreError> {
    let in_range = (M_KIB_MIN..=limits.max_m_kib()).contains(&params.m_kib)
        && (T_MIN..=T_MAX).contains(&params.t)
        && (P_MIN..=P_MAX).contains(&params.p);
    if in_range {
        Ok(())
    } else {
        Err(KeystoreError::ParamsOutOfRange)
    }
}

/// NFKC of `password` (PROTOCOL 6.4), in a buffer that is wiped on drop.
///
/// The length is counted first and the buffer reserved exactly, so the text is never moved to a
/// larger buffer and no unwiped copy is left behind.
fn normalise(password: &str) -> Result<Zeroizing<String>, KeystoreError> {
    if password.is_empty() {
        return Err(KeystoreError::EmptyPassword);
    }
    let len = password
        .nfkc()
        .fold(0usize, |n, c| n.saturating_add(c.len_utf8()));
    let mut out = Zeroizing::new(String::new());
    out.try_reserve_exact(len)
        .map_err(|_| KeystoreError::OutOfMemory)?;
    out.extend(password.nfkc());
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
    // With the parameters checked, the salt 16 bytes and the output 32 bytes, Argon2 can refuse
    // only a password of 2^32 bytes or more.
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
    nce::from_bytes::<KeystorePayload>(buffer.as_slice()).map_err(|_| KeystoreError::WrongPasswordOrDamaged)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;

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
        assert_eq!(normalise("").err(), Some(KeystoreError::EmptyPassword));
        let n = normalise("\u{FB01}\u{FDFA}").unwrap();
        assert_eq!(n.as_str(), "\u{FB01}\u{FDFA}".nfkc().collect::<String>());
        assert!(n.starts_with("fi"));
        assert_eq!(n.capacity(), n.len(), "no reallocation");
        let n = normalise("plain").unwrap();
        assert_eq!((n.as_str(), n.capacity()), ("plain", 5));
    }

    #[test]
    fn plaintext_is_the_nce_of_the_payload() {
        let p = KeystorePayload {
            version: 1,
            entropy: Zeroizing::new([0x33; 32]),
            account_index: 0x0102_0304,
        };
        let plain = p.to_plaintext().unwrap();
        assert_eq!(plain.to_vec(), nce::to_bytes(&p).unwrap());
        assert_eq!(&plain[33..], &[1, 2, 3, 4]);
        let p = KeystorePayload { version: 0, ..p };
        assert_eq!(p.to_plaintext().err(), Some(KeystoreError::Unsupported));
    }

    #[test]
    fn parameter_bounds() {
        use ReaderLimits::{Browser, Native};
        let ok = |m_kib, t, p, l| check_params(Argon2Params { m_kib, t, p }, l).is_ok();
        assert!(ok(19_456, 2, 1, Native));
        assert!(ok(1_048_576, 16, 4, Native));
        assert!(ok(262_144, 16, 4, Browser));
        assert!(!ok(262_145, 2, 1, Browser));
        assert!(!ok(19_455, 2, 1, Native));
        assert!(!ok(1_048_577, 2, 1, Native));
        assert!(!ok(19_456, 1, 1, Native));
        assert!(!ok(19_456, 17, 1, Native));
        assert!(!ok(19_456, 2, 0, Native));
        assert!(!ok(19_456, 2, 5, Native));
        assert!(ok(Argon2Params::NATIVE.m_kib, 3, 1, Browser));
        assert!(ok(Argon2Params::BROWSER.m_kib, 3, 1, Browser));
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
