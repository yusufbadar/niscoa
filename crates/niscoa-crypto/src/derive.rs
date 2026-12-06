//! Key derivation from a BIP-39 seed (PROTOCOL 6.1).
//!
//! ```text
//! PRK  = HKDF-Extract(SHA-512, salt = "NISCOA-KDF-V1", ikm = seed)
//! out  = HKDF-Expand(PRK, info, L)
//! info = "niscoa/v1/" || account_index_be32 || "/" || generation_be32 || "/" || label
//! ```
//!
//! `seed` is the 64-byte BIP-39 seed. Turning a phrase into a seed is the job of niscoa-wallet.
//!
//! Only the three labels of PROTOCOL 6.1 are derived. The private `Label` enum lists them and
//! nothing else, so no code in this crate can derive under another label. PROTOCOL 12 reserves
//! one more label, and nothing here derives with it.
//!
//! Secrets: every output is written straight into a buffer that is wiped on drop. The PRK that
//! the extract step returns is wiped at once. The HMAC state inside the `Hkdf` value is wiped on
//! drop through the `zeroize` feature of `sha2`. Temporaries that `hkdf` keeps on its own stack
//! while it expands are out of reach of this crate.

use hkdf::Hkdf;
use sha2::Sha512;
use zeroize::{Zeroize, Zeroizing};

use crate::{AccountSecret, RecoverySecret};

/// Label of `xi`, the ML-DSA-87 seed of the account key (32 bytes, `account_generation`).
pub const LABEL_MLDSA87: &str = "mldsa87/xi";
/// Label of the Ed25519 seed of the account key (32 bytes, `account_generation`).
pub const LABEL_ED25519: &str = "ed25519/seed";
/// Label of the SLH-DSA-SHA2-256s seed of the recovery key (96 bytes, `recovery_generation`).
pub const LABEL_SLHDSA: &str = "slhdsa-sha2-256s/seed";

/// The HKDF salt. It is not a hash tag (PROTOCOL 7.6).
const SALT: &[u8] = b"NISCOA-KDF-V1";
const INFO_PREFIX: &[u8] = b"niscoa/v1/";

/// The labels this crate derives with. There is no other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    MlDsa87Xi,
    Ed25519Seed,
    SlhDsaSeed,
}

impl Label {
    const fn text(self) -> &'static str {
        match self {
            Self::MlDsa87Xi => LABEL_MLDSA87,
            Self::Ed25519Seed => LABEL_ED25519,
            Self::SlhDsaSeed => LABEL_SLHDSA,
        }
    }

    /// `L` of PROTOCOL 6.1.
    const fn len(self) -> usize {
        match self {
            Self::MlDsa87Xi | Self::Ed25519Seed => 32,
            Self::SlhDsaSeed => 96,
        }
    }
}

/// The `info` bytes of PROTOCOL 6.1: `"niscoa/v1/" || account_index_be32 || "/" ||
/// generation_be32 || "/" || label`, with no other separators or length bytes.
pub fn info(account_index: u32, generation: u32, label: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(INFO_PREFIX.len().saturating_add(10).saturating_add(label.len()));
    out.extend_from_slice(INFO_PREFIX);
    out.extend_from_slice(&account_index.to_be_bytes());
    out.push(b'/');
    out.extend_from_slice(&generation.to_be_bytes());
    out.push(b'/');
    out.extend_from_slice(label.as_bytes());
    out
}

/// The account secret `xi || ed_seed` at `account_generation` (PROTOCOL 6.1, 6.2).
pub fn account_secret(seed: &[u8; 64], account_index: u32, account_generation: u32) -> AccountSecret {
    crate::scrub::scrubbed::<{ crate::scrub::ACCOUNT_FROM_SEED }, _>(|| {
        let mut secret = Zeroizing::new([0u8; 64]);
        account_seed_into(seed, account_index, account_generation, &mut secret);
        AccountSecret::from_seed(&secret)
    })
}

/// The recovery secret `SK.seed || SK.prf || PK.seed` at `recovery_generation` (PROTOCOL 6.1,
/// 6.2). Computing its public key builds a full SLH-DSA top tree.
pub fn recovery_secret(seed: &[u8; 64], account_index: u32, recovery_generation: u32) -> RecoverySecret {
    crate::scrub::scrubbed::<{ crate::scrub::RECOVERY_FROM_SEED }, _>(|| {
        let mut secret = Zeroizing::new([0u8; 96]);
        recovery_seed_into(seed, account_index, recovery_generation, &mut secret);
        RecoverySecret::from_seed(&secret)
    })
}

fn account_seed_into(seed: &[u8; 64], account_index: u32, generation: u32, out: &mut [u8; 64]) {
    let prk = extract(seed);
    let mut xi = Zeroizing::new([0u8; 32]);
    let mut ed_seed = Zeroizing::new([0u8; 32]);
    expand(&prk, Label::MlDsa87Xi, account_index, generation, &mut xi);
    expand(&prk, Label::Ed25519Seed, account_index, generation, &mut ed_seed);
    for (o, b) in out.iter_mut().zip(xi.iter().chain(ed_seed.iter())) {
        *o = *b;
    }
}

fn recovery_seed_into(seed: &[u8; 64], account_index: u32, generation: u32, out: &mut [u8; 96]) {
    let prk = extract(seed);
    expand(&prk, Label::SlhDsaSeed, account_index, generation, out);
}

/// HKDF-Extract with the Niscoa salt. The PRK copy it returns is wiped here.
fn extract(seed: &[u8; 64]) -> Hkdf<Sha512> {
    let (mut prk, hkdf) = Hkdf::<Sha512>::extract(Some(SALT), seed);
    prk.as_mut_slice().zeroize();
    hkdf
}

/// HKDF-Expand under one of the three labels, `L` = `N`.
///
/// RFC 5869 section 2.3 allows `L` up to 255 * HashLen, which is 255 * 64 bytes for SHA-512, and
/// `hkdf` refuses only a longer output. The inline const assertion makes a larger `N` a build
/// error, so no build can reach that refusal and return a zeroed seed.
fn expand<const N: usize>(
    prk: &Hkdf<Sha512>,
    label: Label,
    account_index: u32,
    generation: u32,
    out: &mut [u8; N],
) {
    const {
        assert!(
            N <= 255 * 64,
            "HKDF-SHA-512 output longer than 255 * 64 bytes (RFC 5869 section 2.3)"
        );
    }
    debug_assert_eq!(N, label.len());
    let info = info(account_index, generation, label.text());
    let expanded = prk.expand(&info, out);
    debug_assert!(expanded.is_ok(), "HKDF-SHA-512 output too long");
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;

    // HKDF-SHA-512 outputs for seed 00 01 .. 3f, computed with Python's `hmac` and with OpenSSL
    // 4.1.1 `kdf HKDF` (digest SHA512). tests/crosscheck/keys.py recomputes them.
    const XI_0_0: &str = "f096661bafafe061db2619ff728e7b198983fcf236b87c7d3cde88ccbf0c3fb6";
    const ED_0_0: &str = "dd19c137897862b948dc9c4c3b6e5ea6fa707ce58233c27ed8db6c50a99405cb";
    const REC_0_0: &str = "1eb85933d53c7b4f740f068c85e364b2f40f561b0524da6c4fe19635115f5693\
                           94e3ddd7e3509fb814acc7019ce5ced22689250773ff41451fe989bc8a06c83d\
                           2a3f03b8d407a8e85fdb4fe54568954f1707472a98c31e4d9060fd07d4e09a11";
    const XI_1_2: &str = "efa97573e743ca7c55ca811f18225959fd8a3a4f003516bef5cf67aa98de0f2a";
    const ED_1_2: &str = "9848762cdedc9e530c321c4e0003a8c555553d567082e304a5ea25bd3f13d42c";
    const REC_1_2: &str = "af01b25a9e2b1a83214362bd6d7ee57aec31af3b9d6f49ae0c730041c66cc6c6\
                           9b583717ba0a276e4e0a40904935464f506b2ba626c9f2c643167e70eb982394\
                           d02ef14c831cc3faaab322be5b7ffab43c9c8d4e56563895dd2459d48ae06e80";

    fn seed() -> [u8; 64] {
        core::array::from_fn(|i| u8::try_from(i).unwrap())
    }

    #[test]
    fn expand_takes_its_length_from_the_type() {
        let prk = extract(&seed());
        let mut xi = [0u8; 32];
        expand::<32>(&prk, Label::MlDsa87Xi, 0, 0, &mut xi);
        assert_eq!(hex::encode(xi), XI_0_0);
        let mut rec = [0u8; 96];
        expand::<96>(&prk, Label::SlhDsaSeed, 0, 0, &mut rec);
        assert_eq!(hex::encode(rec), REC_0_0);
    }

    #[test]
    fn raw_outputs_match_python_and_openssl() {
        for (index, generation, xi, ed, rec) in
            [(0, 0, XI_0_0, ED_0_0, REC_0_0), (1, 2, XI_1_2, ED_1_2, REC_1_2)]
        {
            let mut account = [0u8; 64];
            account_seed_into(&seed(), index, generation, &mut account);
            assert_eq!(hex::encode(&account[..32]), xi);
            assert_eq!(hex::encode(&account[32..]), ed);
            let mut recovery = [0u8; 96];
            recovery_seed_into(&seed(), index, generation, &mut recovery);
            assert_eq!(hex::encode(recovery), rec);
        }
    }

    #[test]
    fn public_secrets_use_the_raw_outputs() {
        let mut account = [0u8; 64];
        account_seed_into(&seed(), 1, 2, &mut account);
        assert_eq!(
            account_secret(&seed(), 1, 2).public_key(),
            AccountSecret::from_seed(&account).public_key()
        );
        let mut recovery = [0u8; 96];
        recovery_seed_into(&seed(), 1, 2, &mut recovery);
        assert_eq!(
            recovery_secret(&seed(), 1, 2).public_key(),
            RecoverySecret::from_seed(&recovery).public_key()
        );
    }

    #[test]
    fn labels_and_lengths() {
        assert_eq!(Label::MlDsa87Xi.text(), "mldsa87/xi");
        assert_eq!(Label::Ed25519Seed.text(), "ed25519/seed");
        assert_eq!(Label::SlhDsaSeed.text(), "slhdsa-sha2-256s/seed");
        assert_eq!(
            [Label::MlDsa87Xi, Label::Ed25519Seed, Label::SlhDsaSeed].map(Label::len),
            [32, 32, 96]
        );
    }
}
