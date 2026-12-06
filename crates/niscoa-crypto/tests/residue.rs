//! Secret residue on the stack (PROTOCOL 6.5, ARCHITECTURE 3.2).
//!
//! Every secret entry point runs from a caller at a fixed depth. Before the call the stack window
//! below that caller is zeroed. After the call the window is read back and checked twice.
//!
//! - Depth. The deepest nonzero byte must lie less than [`DEPTH_BOUND`] below the caller. Every
//!   scrub in `src/scrub.rs` is larger than that bound. A body that runs deeper than its scrub leaves
//!   its frames below the scrubbed bytes, so it fails here whatever those frames hold.
//! - Needles. The window is searched for the secrets the entry point handled: seeds, `rho'` and
//!   `K` of FIPS 204 Algorithm 6, the Ed25519 expanded key, the HKDF PRK and outputs, the password,
//!   the Argon2 key, the XChaCha20 subkey, the keystore entropy and the signing randomness. This
//!   catches a secret left in the frames just below the caller, which no scrub reaches.
//!
//! Any failure of either check fails the test. Each touched depth is printed, so CI logs show
//! them when the test runs with `--nocapture`.
//!
//! The scrub itself must call nothing. On x86_64 a call from it stores a word below its buffer,
//! which the depth check then reports. `the_scrub_calls_nothing` checks the code of the scrub on
//! every platform: it disassembles the test binary with `objdump`.
//!
//! The window is read through `/proc/self/mem`. On Linux the search must run, and an unreadable
//! file fails the test. Elsewhere the test says it skipped and passes. CI runs it on Linux in debug
//! and in release.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

mod common;

use std::collections::HashMap;
use std::hint::black_box;
use std::io::{Read, Seek, SeekFrom};
use std::rc::Rc;

use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use niscoa_crypto::keystore::{self, Argon2Params, KeystorePayload};
use niscoa_crypto::proto::{
    sign_block_header, sign_cancel, sign_grant, sign_grant_revoke, sign_order, sign_session_open, sign_tx,
    sign_tx_recovery,
};
use niscoa_crypto::{AccountSecret, RecoverySecret, SessionSecret, derive, sha512};
use sha2::Sha512;
use shake::{ExtendableOutput, Shake256, Update, XofReader};
use zeroize::Zeroize;

use common::FixedEntropy;
use common::encoding::*;
use common::keys::hchacha20;

/// Depth of the fixed caller's own frame. The reads of the probe stay above the window.
const PAD: usize = 128 * 1024;
/// The window below the caller that is zeroed, then searched. Larger than every scrub size.
const WINDOW: usize = 2 * 1024 * 1024;
/// Needles are matched in pieces of this many bytes.
const PIECE: usize = 16;
/// The deepest nonzero byte allowed below the caller after an entry point returns.
///
/// It must stay below the smallest scrub of `src/scrub.rs` (12 288 bytes), which asserts the same
/// bound. What the caller's own frames leave is far smaller: at most 1 128 bytes on
/// aarch64-apple-darwin, in debug and in release.
const DEPTH_BOUND: usize = 8 * 1024;

/// `(name, k, l)` of an ML-DSA parameter set (FIPS 204 Table 1).
type MlDsaSet = (&'static str, u8, u8);
const ML_DSA_65: MlDsaSet = ("ML-DSA-65", 6, 5);
const ML_DSA_87: MlDsaSet = ("ML-DSA-87", 8, 7);

fn bytes<const N: usize>(label: &str) -> [u8; N] {
    let mut out = [0u8; N];
    for (i, chunk) in out.chunks_mut(64).enumerate() {
        let block = sha512(&[label.as_bytes(), &u32::try_from(i).unwrap().to_be_bytes()]);
        chunk.copy_from_slice(&block[..chunk.len()]);
    }
    out
}

type Needles = Vec<(String, Vec<u8>)>;

/// `rho'` and `K` of FIPS 204 Algorithm 6 (ML-DSA.KeyGen_internal):
/// `(rho, rho', K) = H(xi || IntegerToBytes(k, 1) || IntegerToBytes(l, 1), 128)` with `H` SHAKE256.
/// `rho'` gives `s1` and `s2` through ExpandS (Algorithm 33), so it is the private key. `K` seeds
/// the signing randomness. `rho` is public: it begins the public key, which is checked here so the
/// needles are known to be right.
fn ml_dsa_needles(set: MlDsaSet, xi: &[u8], public_key: &[u8]) -> Needles {
    let (name, k, l) = set;
    let mut h = Shake256::default();
    h.update(xi);
    h.update(&[k, l]);
    let mut out = [0u8; 128];
    h.finalize_xof().read(&mut out);
    assert_eq!(&out[..32], &public_key[..32], "rho begins the {name} public key");
    vec![
        (format!("{name} rho'"), out[32..96].to_vec()),
        (format!("{name} K"), out[96..].to_vec()),
    ]
}

/// The secrets of the test. Pseudo-random, so a match is never a coincidence.
struct Secrets {
    password: String,
    entropy: [u8; 32],
    salt: [u8; 16],
    nonce: [u8; 24],
    seed64: [u8; 64],
    seed96: [u8; 96],
    bip39_seed: [u8; 64],
    rnd: [u8; 64],
}

impl Secrets {
    fn new() -> Self {
        let password: String = bytes::<24>("residue password")
            .iter()
            .map(|b| char::from(b'a' + b % 26))
            .collect();
        Self {
            password,
            entropy: bytes("residue entropy"),
            salt: bytes("residue salt"),
            nonce: bytes("residue nonce"),
            seed64: bytes("residue seed64"),
            seed96: bytes("residue seed96"),
            bip39_seed: bytes("residue bip39 seed"),
            rnd: bytes("residue rnd"),
        }
    }

    fn keystore_rng(&self) -> FixedEntropy {
        FixedEntropy::new(&[&self.salt[..], &self.nonce[..]].concat())
    }

    /// Each signer draws 32 bytes, `SessionSecret::generate` 64.
    fn rng(&self) -> FixedEntropy {
        FixedEntropy::new(&self.rnd)
    }

    fn keystore_needles(&self) -> Needles {
        let params = Params::new(65_536, 3, 1, Some(32)).unwrap();
        let mut key = [0u8; 32];
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(self.password.as_bytes(), &self.salt, &mut key)
            .unwrap();
        let subkey = hchacha20(&key, self.nonce[..16].try_into().unwrap());
        vec![
            ("password".into(), self.password.as_bytes().to_vec()),
            ("keystore entropy".into(), self.entropy.to_vec()),
            ("Argon2 key".into(), key.to_vec()),
            ("XChaCha20 subkey".into(), subkey.to_vec()),
        ]
    }

    /// `xi`, `rho'` and `K` of its ML-DSA key, the Ed25519 seed and its SHA-512 expansion (scalar
    /// and prefix).
    fn composite_needles(seed: &[u8; 64], set: MlDsaSet, public_key: &[u8]) -> Needles {
        let mut out = vec![
            ("xi".into(), seed[..32].to_vec()),
            ("Ed25519 seed".into(), seed[32..].to_vec()),
            ("Ed25519 expanded key".into(), sha512(&[&seed[32..]]).to_vec()),
        ];
        out.extend(ml_dsa_needles(set, &seed[..32], public_key));
        out
    }

    /// `SK.seed` and `SK.prf`. `PK.seed` is public.
    fn recovery_needles(seed: &[u8; 96]) -> Needles {
        vec![
            ("SK.seed".into(), seed[..32].to_vec()),
            ("SK.prf".into(), seed[32..64].to_vec()),
        ]
    }

    /// The BIP-39 seed, the HKDF PRK, the secret part of each HKDF output, and `rho'` and `K` of
    /// the derived ML-DSA-87 key.
    fn derive_needles(&self) -> Needles {
        let (prk, hk) = Hkdf::<Sha512>::extract(Some(b"NISCOA-KDF-V1"), &self.bip39_seed);
        let mut out = vec![
            ("BIP-39 seed".into(), self.bip39_seed.to_vec()),
            ("HKDF PRK".into(), prk.to_vec()),
        ];
        // Bytes 64 to 95 of the SLH-DSA output are PK.seed. It is public and part of the public
        // key, so only the first 64 bytes are a needle.
        let mut xi = Vec::new();
        for (label, len, secret) in [
            (derive::LABEL_MLDSA87, 32, 32),
            (derive::LABEL_ED25519, 32, 32),
            (derive::LABEL_SLHDSA, 96, 64),
        ] {
            let mut okm = vec![0u8; len];
            hk.expand(&derive::info(1, 2, label), &mut okm).unwrap();
            okm.truncate(secret);
            if label == derive::LABEL_MLDSA87 {
                xi.clone_from(&okm);
            }
            out.push((format!("HKDF output {label}"), okm));
        }
        let public_key = derive::account_secret(&self.bip39_seed, 1, 2).public_key();
        for (name, needle) in ml_dsa_needles(ML_DSA_87, &xi, public_key.as_bytes()) {
            out.push((format!("derived {name}"), needle));
        }
        out
    }

    fn rnd_needle(&self) -> (String, Vec<u8>) {
        ("signing randomness".into(), self.rnd[..32].to_vec())
    }
}

struct EntryPoint {
    name: &'static str,
    run: Box<dyn Fn()>,
    needles: Needles,
}

fn entry_points(s: &Rc<Secrets>) -> Vec<EntryPoint> {
    let file = keystore::seal(
        &KeystorePayload::new(&s.entropy, 3),
        &s.password,
        Argon2Params::BROWSER,
        &mut s.keystore_rng(),
    )
    .unwrap();
    let account = Rc::new(AccountSecret::from_seed(&s.seed64));
    let session = Rc::new(SessionSecret::from_seed(&s.seed64));
    let recovery = Rc::new(RecoverySecret::from_seed(&s.seed96));
    let account_key = Secrets::composite_needles(&s.seed64, ML_DSA_87, account.public_key().as_bytes());
    let session_key = Secrets::composite_needles(&s.seed64, ML_DSA_65, session.public_key().as_bytes());
    let account_signer = [account_key.clone(), vec![s.rnd_needle()]].concat();
    let session_signer = [session_key.clone(), vec![s.rnd_needle()]].concat();
    let recovery_signer = [Secrets::recovery_needles(&s.seed96), vec![s.rnd_needle()]].concat();
    let entry = |name, run: Box<dyn Fn()>, needles: Needles| EntryPoint { name, run, needles };
    let (s1, s2, s3, s4, s5, s6, s7, s8, s9, s10) = (
        s.clone(),
        s.clone(),
        s.clone(),
        s.clone(),
        s.clone(),
        s.clone(),
        s.clone(),
        s.clone(),
        s.clone(),
        s.clone(),
    );
    let (a1, a2, a3, a4) = (account.clone(), account.clone(), account.clone(), account);
    let (n1, n2, n3) = (session.clone(), session.clone(), session);
    let (s11, s12, s13, s14, s15, s16) = (s.clone(), s.clone(), s.clone(), s.clone(), s.clone(), s.clone());
    vec![
        entry(
            "keystore::seal",
            Box::new(move || {
                let p = KeystorePayload::new(&s1.entropy, 3);
                keystore::seal(&p, &s1.password, Argon2Params::BROWSER, &mut s1.keystore_rng()).unwrap();
            }),
            s.keystore_needles(),
        ),
        entry(
            "keystore::open",
            Box::new(move || {
                let p = keystore::open(&file, &s2.password).unwrap();
                assert_eq!(p.entropy(), &s2.entropy);
            }),
            s.keystore_needles(),
        ),
        entry(
            "AccountSecret::from_seed",
            Box::new(move || drop(AccountSecret::from_seed(&s3.seed64))),
            account_key,
        ),
        entry(
            "SessionSecret::from_seed",
            Box::new(move || drop(SessionSecret::from_seed(&s4.seed64))),
            session_key.clone(),
        ),
        entry(
            "SessionSecret::generate",
            Box::new(move || {
                let mut rng = FixedEntropy::new(&s5.seed64);
                drop(SessionSecret::generate(&mut rng).unwrap());
            }),
            session_key,
        ),
        entry(
            "RecoverySecret::from_seed",
            Box::new(move || drop(RecoverySecret::from_seed(&s6.seed96))),
            Secrets::recovery_needles(&s.seed96),
        ),
        entry(
            "derive::account_secret",
            Box::new(move || drop(derive::account_secret(&s7.bip39_seed, 1, 2))),
            s.derive_needles(),
        ),
        entry(
            "derive::recovery_secret",
            Box::new(move || drop(derive::recovery_secret(&s8.bip39_seed, 1, 2))),
            s.derive_needles(),
        ),
        entry(
            "sign_tx",
            Box::new(move || drop(sign_tx(&a1, kat_transfer_body(), &mut s9.rng()).unwrap())),
            account_signer.clone(),
        ),
        entry(
            "sign_tx_recovery",
            Box::new(move || drop(sign_tx_recovery(&recovery, kat_recovery_body(), &mut s10.rng()).unwrap())),
            recovery_signer,
        ),
        entry(
            "sign_block_header",
            Box::new(move || {
                drop(sign_block_header(&a2, &block_header(kat_chain()), &mut s11.rng()).unwrap())
            }),
            account_signer.clone(),
        ),
        entry(
            "sign_grant",
            Box::new(move || drop(sign_grant(&a3, session_grant(), &mut s12.rng()).unwrap())),
            account_signer.clone(),
        ),
        entry(
            "sign_grant_revoke",
            Box::new(move || drop(sign_grant_revoke(&a4, &grant_revokes()[0].1, &mut s13.rng()).unwrap())),
            account_signer,
        ),
        entry(
            "sign_session_open",
            Box::new(move || drop(sign_session_open(&n1, &session_open(), &mut s14.rng()).unwrap())),
            session_signer.clone(),
        ),
        entry(
            "sign_order",
            Box::new(move || drop(sign_order(&n2, order_intents()[0].1.clone(), &mut s15.rng()).unwrap())),
            session_signer.clone(),
        ),
        entry(
            "sign_cancel",
            Box::new(move || drop(sign_cancel(&n3, &kat_cancel(), &mut s16.rng()).unwrap())),
            session_signer,
        ),
    ]
}

/// Reads `len` bytes of this process at `address` through `/proc/self/mem`. `None` where that file
/// does not exist or cannot be read.
fn read_own_memory(address: usize, len: usize) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open("/proc/self/mem").ok()?;
    file.seek(SeekFrom::Start(u64::try_from(address).ok()?)).ok()?;
    let mut out = vec![0u8; len];
    file.read_exact(&mut out).ok()?;
    Some(out)
}

/// Runs `f` below a frame of `PAD` bytes and returns the lowest address of that frame's buffer,
/// the top of the window.
#[inline(never)]
fn at_depth(f: &dyn Fn()) -> usize {
    let mut pad = [0u8; PAD];
    black_box(&mut pad);
    f();
    black_box(&pad);
    black_box(pad.as_ptr()) as usize
}

/// Zeroes the window.
#[inline(never)]
fn clean() {
    let mut buffer = [0u8; WINDOW];
    buffer.zeroize();
    black_box(&mut buffer);
}

/// Runs one entry point and reads the window back. Returns the window, lowest address first.
///
/// `None` where `/proc/self/mem` cannot be read. That is a failure on Linux, where the search must
/// run, and a skip elsewhere.
#[inline(never)]
fn run_and_read(run: &dyn Fn()) -> Option<Vec<u8>> {
    let top = at_depth(&clean);
    let again = at_depth(run);
    assert_eq!(top, again, "the fixed caller moved");
    let window = read_own_memory(top - WINDOW, WINDOW);
    if window.is_none() {
        #[cfg(target_os = "linux")]
        panic!("residue: /proc/self/mem is not readable, and on Linux the search must run");
        #[cfg(not(target_os = "linux"))]
        eprintln!("residue: skipped, /proc/self/mem is not readable on this system (Linux only)");
    }
    window
}

/// The needles in pieces of `PIECE` bytes, every 8 bytes along each needle and its last piece.
fn pieces(needles: &[(String, Vec<u8>)]) -> HashMap<[u8; PIECE], String> {
    let mut out = HashMap::new();
    for (name, bytes) in needles {
        assert!(bytes.len() >= PIECE, "{name} is shorter than a piece");
        let mut starts: Vec<usize> = (0..=bytes.len() - PIECE).step_by(8).collect();
        starts.push(bytes.len() - PIECE);
        for start in starts {
            let piece: [u8; PIECE] = bytes[start..start + PIECE].try_into().unwrap();
            out.insert(piece, format!("{name} (bytes {start} to {})", start + PIECE - 1));
        }
    }
    out
}

/// The first needle piece found in `window`, with its depth below the top of the window.
fn find(window: &[u8], pieces: &HashMap<[u8; PIECE], String>) -> Option<(String, usize)> {
    window.windows(PIECE).enumerate().find_map(|(i, w)| {
        let piece: [u8; PIECE] = w.try_into().unwrap();
        pieces.get(&piece).map(|name| (name.clone(), window.len() - i))
    })
}

/// How far below the top of the window the stack was touched: the deepest nonzero byte.
fn touched_depth(window: &[u8]) -> usize {
    window
        .iter()
        .position(|b| *b != 0)
        .map_or(0, |i| window.len() - i)
}

/// The failures of one entry point: a touched depth at or above [`DEPTH_BOUND`], a window too small
/// for it, and the first needle found.
fn check_window(name: &str, window: &[u8], needles: &[(String, Vec<u8>)]) -> Vec<String> {
    let mut failures = Vec::new();
    let depth = touched_depth(window);
    println!("residue: {name}: stack touched {depth} bytes below the caller");
    if depth >= DEPTH_BOUND {
        // The 8-byte word around the deepest nonzero byte. A code address there is a return address.
        let at = window.len() - depth;
        let word = &window[at - at % 8..(at - at % 8 + 8).min(window.len())];
        failures.push(format!(
            "{name}: the stack is touched {depth} bytes below the caller, the bound is {DEPTH_BOUND}: the body ran \
             deeper than its scrub, or the scrub stored something below its buffer. The deepest word: {}",
            ::hex::encode(word)
        ));
    }
    if depth + 4096 > WINDOW {
        failures.push(format!("{name}: the window of {WINDOW} bytes is too small"));
    }
    if let Some((needle, at)) = find(window, &pieces(needles)) {
        failures.push(format!("{name}: {needle} found {at} bytes below the caller"));
    }
    failures
}

fn check_all() {
    let secrets = Rc::new(Secrets::new());
    let mut failures = Vec::new();
    for e in entry_points(&secrets) {
        let Some(window) = run_and_read(&*e.run) else {
            return;
        };
        failures.extend(check_window(e.name, &window, &e.needles));
    }
    assert!(failures.is_empty(), "secret residue:\n{}", failures.join("\n"));
}

fn on_a_big_stack(f: fn()) {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn no_secret_is_left_on_the_stack() {
    on_a_big_stack(check_all);
}

/// The search itself finds what it looks for: a buffer that keeps a secret in the window.
#[test]
fn the_search_finds_a_planted_secret() {
    fn check() {
        let secret: [u8; 32] = bytes("residue planted");
        let needles = vec![("planted".to_string(), secret.to_vec())];
        #[inline(never)]
        fn plant(secret: &[u8; 32]) {
            let mut copy = [0u8; 4096];
            copy[1000..1032].copy_from_slice(secret);
            black_box(&mut copy);
        }
        let Some(window) = run_and_read(&|| plant(&secret)) else {
            return;
        };
        assert!(
            find(&window, &pieces(&needles)).is_some(),
            "the planted secret was not found"
        );
    }
    on_a_big_stack(check);
}

/// The depth check fails a body that runs deeper than its scrub, even when it holds no needle: here
/// a frame of four times the bound, filled with bytes that are not secret, and no scrub.
#[test]
fn the_depth_check_fails_an_unscrubbed_frame() {
    fn check() {
        #[inline(never)]
        fn deep() {
            let mut frame = [0xa5u8; 4 * DEPTH_BOUND];
            black_box(&mut frame);
        }
        let Some(window) = run_and_read(&deep) else {
            return;
        };
        assert!(touched_depth(&window) > 4 * DEPTH_BOUND - 64);
        let failures = check_window("deep", &window, &[]);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("deeper than its scrub"), "{failures:?}");
    }
    on_a_big_stack(check);
}

/// One function of an `objdump -d` listing: its name, and its instructions with their addresses.
struct Function {
    name: String,
    code: Vec<(u64, String)>,
}

/// `name` from a function header such as `0000000000012340 <name>:`.
fn function_header(line: &str) -> Option<&str> {
    let (address, rest) = line.split_once(' ')?;
    if address.is_empty() || !address.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    rest.strip_prefix('<')?.strip_suffix(">:")
}

/// The address and the text of an instruction line such as `  12340:  mov x0, sp`.
fn instruction(line: &str) -> Option<(u64, &str)> {
    let (address, text) = line.trim_start().split_once(':')?;
    let address = u64::from_str_radix(address, 16).ok()?;
    let text = text.trim();
    (!text.is_empty()).then_some((address, text))
}

/// An instance of `niscoa_crypto::scrub::scrub`, and not `scrubbed`. objdump demangles the name.
/// Where it cannot, the name stays mangled, legacy or v0, and holds the path in that form.
fn is_scrub(name: &str) -> bool {
    let demangled = name
        .strip_prefix("niscoa_crypto::scrub::scrub")
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'));
    demangled || name.contains("13niscoa_crypto5scrub5scrub")
}

/// The instances of the scrub in a demangled `objdump -d` listing.
fn scrub_functions(listing: &str) -> Vec<Function> {
    let mut out = Vec::new();
    let mut current: Option<Function> = None;
    for line in listing.lines() {
        if let Some(name) = function_header(line) {
            out.extend(current.take());
            current = is_scrub(name).then(|| Function {
                name: name.to_string(),
                code: Vec::new(),
            });
        } else if let (Some(function), Some((address, text))) = (current.as_mut(), instruction(line)) {
            function.code.push((address, text.to_string()));
        }
    }
    out.extend(current);
    out
}

/// Instruction prefixes that objdump prints before an x86 mnemonic.
const PREFIXES: [&str; 12] = [
    "notrack", "bnd", "lock", "rep", "repz", "repe", "repnz", "repne", "data16", "cs", "ds", "addr32",
];

/// The instructions of `function` that leave its own code: every call, every indirect branch, and
/// every direct branch whose target lies outside the function. x86_64 and aarch64 mnemonics.
fn exits(function: &Function) -> Vec<String> {
    let first = function.code.first().map_or(0, |c| c.0);
    let last = function.code.last().map_or(0, |c| c.0);
    let mut out = Vec::new();
    for (address, text) in &function.code {
        let mut words = text.split_whitespace().skip_while(|w| PREFIXES.contains(w));
        let Some(mnemonic) = words.next() else {
            continue;
        };
        let operands = words.collect::<Vec<_>>().join(" ");
        let call = mnemonic.starts_with("call") || mnemonic == "bl" || mnemonic.starts_with("blr");
        let indirect = mnemonic == "br" || mnemonic.starts_with("bra");
        let branch = mnemonic.starts_with('j')
            || mnemonic == "b"
            || mnemonic.starts_with("b.")
            || mnemonic.starts_with("bc.")
            || ["cbz", "cbnz", "tbz", "tbnz"].contains(&mnemonic);
        // The target is the last operand before the symbol that objdump prints in angle brackets.
        let target = operands
            .split('<')
            .next()
            .unwrap_or_default()
            .split(|c: char| c == ',' || c.is_whitespace())
            .rfind(|w| !w.is_empty())
            .and_then(|w| u64::from_str_radix(w.trim_start_matches("0x"), 16).ok());
        let inside = target.is_some_and(|t| (first..=last).contains(&t));
        if call || indirect || (branch && !inside) {
            out.push(format!("{address:x}: {text}"));
        }
    }
    out
}

/// The scrub calls nothing. On x86_64 a call stores its return address just below the caller's
/// frame, so a call from the scrub, to `memset` or to anything else, leaves a word below the buffer
/// that no scrub clears, with the callee's frame below that. The residue test sees it as a body
/// that ran deeper than its scrub, and larger sizes only move it deeper. On aarch64 a call writes
/// only the link register, so the residue test cannot see it there. This test can: it disassembles
/// the test binary with `objdump` and fails on any call or branch out of an instance of the scrub,
/// in the debug and the release build. On Linux the check must run.
#[test]
fn the_scrub_calls_nothing() {
    let exe = std::env::current_exe().unwrap();
    let output = std::process::Command::new("objdump")
        .args(["-d", "-C", "--no-show-raw-insn"])
        .arg(&exe)
        .output();
    let listing = match output {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
        failed => {
            #[cfg(target_os = "linux")]
            panic!("objdump cannot disassemble the test binary, and on Linux the check must run: {failed:?}");
            #[cfg(not(target_os = "linux"))]
            {
                eprintln!("the_scrub_calls_nothing: skipped, objdump is not available here: {failed:?}");
                return;
            }
        }
    };
    let scrubs = scrub_functions(&listing);
    assert!(
        !scrubs.is_empty(),
        "no instance of niscoa_crypto::scrub::scrub in the disassembly of {}",
        exe.display()
    );
    let mut failures = Vec::new();
    for function in &scrubs {
        println!(
            "the_scrub_calls_nothing: {}: {} instructions",
            function.name,
            function.code.len()
        );
        failures.extend(
            exits(function)
                .into_iter()
                .map(|e| format!("{}: {e}", function.name)),
        );
    }
    assert!(
        failures.is_empty(),
        "the scrub leaves its own code:\n{}",
        failures.join("\n")
    );
}

/// The parser of the test above finds the scrub under a demangled or a mangled name, a call, a
/// tail call and a branch out, and passes a branch inside the function, in both objdump formats.
#[test]
fn the_scrub_disassembly_check_finds_what_it_looks_for() {
    let listing = "\
Disassembly of section .text:

0000000000001000 <niscoa_crypto::scrub::scrubbed::<1>>:
    1000:\tcall   2000 <memset@plt>

0000000000001040 <_RINvNtCs1a2b3c_13niscoa_crypto5scrub8scrubbedKj1_EB4_>:
    1040:\tcall   2000 <memset@plt>

0000000000001080 <_RINvNtCs1a2b3c_13niscoa_crypto5scrub5scrubKjc0_EB4_.llvm.42>:
    1080:\tcall   2000 <memset@plt>

0000000000001100 <niscoa_crypto::scrub::scrub::<192>>:
    1100:\tsub    $0x1000,%rsp
    1104:\tmovq   $0x0,(%rsp)
    110c:\tjne    1100 <niscoa_crypto::scrub::scrub::<192>>
    1110:\tcall   2000 <memset@plt>
    1118:\tjmp    *%rax
    111c:\tje     3000 <other>
    1120:\tret

0000000100075314 <niscoa_crypto::scrub::scrub::<282624>>:
100075314:     \tsub\tsp, sp, #0x1, lsl #12   ; =0x1000
100075318:     \tcbz\tx0, 0x100075314 <niscoa_crypto::scrub::scrub::<282624>>
10007531c:     \tbl\t0x10009fa1c <<core::slice::iter::IterMut<u8> as zeroize::Zeroize>::zeroize>
100075320:     \ttbnz\tw8, #0x3, 0x100075324 <niscoa_crypto::scrub::scrub::<282624>+0x10>
100075324:     \tb\t0x1000e9f48 <bzero>
100075328:     \tret
";
    let scrubs = scrub_functions(listing);
    let names: Vec<&str> = scrubs.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "_RINvNtCs1a2b3c_13niscoa_crypto5scrub5scrubKjc0_EB4_.llvm.42",
            "niscoa_crypto::scrub::scrub::<192>",
            "niscoa_crypto::scrub::scrub::<282624>"
        ]
    );
    assert_eq!(exits(&scrubs[0]), ["1080: call   2000 <memset@plt>"]);
    assert_eq!(
        exits(&scrubs[1]),
        [
            "1110: call   2000 <memset@plt>",
            "1118: jmp    *%rax",
            "111c: je     3000 <other>"
        ]
    );
    assert_eq!(
        exits(&scrubs[2]),
        [
            "10007531c: bl\t0x10009fa1c <<core::slice::iter::IterMut<u8> as zeroize::Zeroize>::zeroize>",
            "100075324: b\t0x1000e9f48 <bzero>"
        ]
    );
}

/// The needles of `rho'` and `K` agree with values computed apart from this file: SHAKE256 of
/// `xi || k || l` with Python hashlib, for the `xi` of the account and session keys of the test.
#[test]
fn ml_dsa_needles_match_an_independent_shake256() {
    let s = Secrets::new();
    let account = AccountSecret::from_seed(&s.seed64);
    let session = SessionSecret::from_seed(&s.seed64);
    let hex =
        |needles: Needles| -> Vec<String> { needles.into_iter().map(|(_, b)| ::hex::encode(b)).collect() };
    assert_eq!(
        hex(ml_dsa_needles(
            ML_DSA_87,
            &s.seed64[..32],
            account.public_key().as_bytes()
        )),
        [
            "56a64e8b125e653ac198e9c14a983da1ceb4bb19bb61d3d24dae1014d084b4d1e62bcfde8ee19ea34aaed8b9bfb45fd6f39058fe025e70cf3c57a87fad2f958c",
            "1bf159672edaaad76d978702dc603546fdb514fad95881faddf012e2cd621ee2",
        ]
    );
    assert_eq!(
        hex(ml_dsa_needles(
            ML_DSA_65,
            &s.seed64[..32],
            session.public_key().as_bytes()
        )),
        [
            "f122c57a940ecb9f3db9aca8cf1205423e19d537c6b6d5ee14e6c0ed85bfa13a5a7b3df57bfc33ccb041d2b6efa9d45e796b239dfadf3ccf46ac011c42eacea7",
            "b8822f55154dd0f8adbfc56a0c3752a9dfc50d26a9fb0d706ed3a0f385e56753",
        ]
    );
}
