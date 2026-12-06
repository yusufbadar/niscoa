//! The stack scrub of the secret entry points (PROTOCOL 6.5, ARCHITECTURE 3.2).
//!
//! The libraries this crate calls keep secret temporaries in their own stack frames: the Argon2
//! output in `full_out`, the expanded ML-DSA key, the SLH-DSA seeds, the HKDF state and the
//! Ed25519 expanded key. No wiping inside this crate reaches those frames, and the stack is reused
//! by whatever runs next.
//!
//! Each secret entry point runs its body through [`scrubbed`]: the body runs in a frame of its own,
//! and a [`Guard`] in the entry point drops after it. When the entry point returns or unwinds, the
//! guard runs [`scrub`], which writes zeros over a local buffer of `L` lines of [`LINE`] bytes in a
//! new frame just below the entry point. That is where the body and its callees ran.
//! No profile sets `panic = abort`, so the guard also runs on unwind. There is no unsafe code.
//!
//! The scrub calls nothing. On x86_64 a call stores its return address just below the caller's
//! frame. A call from the scrub would leave that word below the buffer, out of the scrub's reach,
//! and the callee's frame below it. So the buffer starts uninitialised, and no `memset` fills it
//! first. Each line is written with zeros, and its address then goes to `black_box`. The compiler
//! must keep every write, and it cannot merge the lines into one large `memset`, which it would
//! lower to a call. rustc passes the value given to `black_box` through a stack slot of the scrub's
//! frame, and that slot may lie below the buffer. The last value given is a null pointer, so the
//! slot ends as zeros. This relies on inlining, so it holds at opt-level 1 and above, which every
//! profile of the workspace sets for this crate. `tests/residue.rs` disassembles every instance of
//! the scrub and fails on any call.
//!
//! Each size below is the peak stack depth that `tests/residue.rs` measured for that entry point,
//! in debug and release builds, plus a margin, rounded up to 4 KiB. There is no fixed floor. The
//! residue test is the acceptance check. It runs every entry point, fails when the stack below it
//! is touched deeper than [`RESIDUE_DEPTH_BOUND`], and searches that stack for the secrets. Every
//! size is larger than that bound, so a body that runs deeper than its scrub fails the test.
//!
//! What the scrub does not reach: CPU registers, the buffers of the NFKC normaliser, memory the
//! operating system paged out, and the memory of a WebAssembly worker until the worker is ended.

use core::hint::black_box;
use core::mem::MaybeUninit;

/// Bytes in one line of the scrub buffer. The compiler writes a line with a few vector stores.
const LINE: usize = 64;

/// The size in lines of a scrub of `bytes` bytes, which must be a whole number of lines.
const fn lines(bytes: usize) -> usize {
    assert!(
        bytes.is_multiple_of(LINE),
        "a scrub size is a whole number of lines"
    );
    bytes / LINE
}

/// Writes zeros over `L` lines of stack in a new frame below the caller. It calls nothing.
#[inline(never)]
fn scrub<const L: usize>() {
    let mut buffer = [MaybeUninit::<[u8; LINE]>::uninit(); L];
    let mut rest = buffer.iter_mut();
    loop {
        // After the last line `black_box` gets a null pointer, so its stack slot ends as zeros.
        let (written, done): (*const [u8; LINE], bool) = match rest.next() {
            Some(line) => (line.write([0; LINE]), false),
            None => (core::ptr::null(), true),
        };
        black_box(written);
        if done {
            break;
        }
    }
}

/// Runs [`scrub`] of `L` lines when dropped, on return and on unwind.
#[must_use = "the scrub runs when the guard is dropped"]
struct Guard<const L: usize>;

impl<const L: usize> Guard<L> {
    /// A guard that scrubs `L` lines when it is dropped.
    const fn new() -> Self {
        Self
    }
}

impl<const L: usize> Drop for Guard<L> {
    fn drop(&mut self) {
        scrub::<L>();
    }
}

/// Runs `f` in a frame of its own below the caller, then scrubs `L` lines of [`LINE`] bytes below
/// the caller, on return and on unwind. The sizes below give `L`.
///
/// The frame of its own matters: work that the optimiser inlines into the entry point itself
/// would sit above the scrub. With `f` behind a call that is never inlined, the entry point keeps
/// only the guard, the arguments and the result.
#[inline(always)]
pub(crate) fn scrubbed<const L: usize, R>(f: impl FnOnce() -> R) -> R {
    let _guard = Guard::<L>::new();
    call(f)
}

#[inline(never)]
fn call<R>(f: impl FnOnce() -> R) -> R {
    f()
}

// Sizes, one per entry point, written in bytes and held in lines. The peak depths measured on
// aarch64-apple-darwin with Rust 1.100.1, the larger of debug and release, were: seal 9 735, open
// 9 223, account from seed 296 152, session from seed 228 472, recovery from seed 8 455, account
// signers 362 955, session signers 263 627, recovery signer 224 935. Each size is that peak times
// 1.25, rounded up to 4 KiB.
// ACCOUNT_SIGN must stay at least SESSION_SIGN: the composite signer under both uses it.
//
// x86_64-unknown-linux-gnu, the CI runner: no peak is recorded yet. The residue test runs there in
// debug and in release, and a failure on depth has one of two causes. The first is a store by the
// scrub below its own buffer: a call, which `the_scrub_calls_nothing` reports, or a nonzero slot.
// The deepest byte then lies just below the reach of a scrub, and larger sizes only move it deeper.
// Fix the scrub and check its x86_64 code. The second is a body that runs deeper than its scrub,
// and the deepest byte lies further down. Then record the peaks of both builds here and size each
// scrub from the larger peak of the two platforms, times 1.25.

/// The deepest nonzero stack byte that `tests/residue.rs` allows below an entry point after it
/// returns, in bytes. That test holds the same value. Every size below must be larger.
const RESIDUE_DEPTH_BOUND: usize = 8 * 1024;

/// `keystore::seal`.
pub(crate) const SEAL: usize = lines(12_288);
/// `keystore::open`.
pub(crate) const OPEN: usize = lines(12_288);
/// `AccountSecret::from_seed` and `derive::account_secret`.
pub(crate) const ACCOUNT_FROM_SEED: usize = lines(372_736);
/// `SessionSecret::from_seed` and `SessionSecret::generate`.
pub(crate) const SESSION_FROM_SEED: usize = lines(286_720);
/// `RecoverySecret::from_seed`, `derive::recovery_secret` and the recovery public key.
pub(crate) const RECOVERY_FROM_SEED: usize = lines(12_288);
/// The account signers and the composite signer under them.
pub(crate) const ACCOUNT_SIGN: usize = lines(454_656);
/// The session signers and the composite signer under them.
pub(crate) const SESSION_SIGN: usize = lines(331_776);
/// `sign_tx_recovery` and the SLH-DSA signer under it.
pub(crate) const RECOVERY_SIGN: usize = lines(282_624);

const _: () = assert!(ACCOUNT_SIGN >= SESSION_SIGN);
const _: () = assert!(
    SEAL * LINE > RESIDUE_DEPTH_BOUND
        && OPEN * LINE > RESIDUE_DEPTH_BOUND
        && ACCOUNT_FROM_SEED * LINE > RESIDUE_DEPTH_BOUND
        && SESSION_FROM_SEED * LINE > RESIDUE_DEPTH_BOUND
        && RECOVERY_FROM_SEED * LINE > RESIDUE_DEPTH_BOUND
        && ACCOUNT_SIGN * LINE > RESIDUE_DEPTH_BOUND
        && SESSION_SIGN * LINE > RESIDUE_DEPTH_BOUND
        && RECOVERY_SIGN * LINE > RESIDUE_DEPTH_BOUND
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubbed_returns_the_result_and_passes_an_unwind_on() {
        // What is left on the stack is checked by tests/residue.rs. Here: the body runs once, its
        // result comes back, and an unwind out of the body still runs the drop without a panic.
        assert_eq!(scrubbed::<{ lines(4096) }, _>(|| 7), 7);
        let unwound = std::panic::catch_unwind(|| {
            scrubbed::<{ lines(4096) }, ()>(|| std::panic::resume_unwind(Box::new(())));
        });
        assert!(unwound.is_err());
    }
}
