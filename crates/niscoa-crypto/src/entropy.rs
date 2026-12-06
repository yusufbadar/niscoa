//! Randomness. Every random byte this crate uses enters through [`Entropy`].

use core::fmt;

use zeroize::Zeroizing;

use crate::CryptoError;

/// A source of random bytes.
///
/// Signing and key generation take `&mut dyn Entropy`. Production code passes [`OsEntropy`]. Tests
/// pass a deterministic source. An implementation returns an error when it cannot fill `out`
/// completely. The caller then fails with [`CryptoError::Entropy`] and uses none of the bytes.
pub trait Entropy {
    /// Fills `out` with random bytes.
    ///
    /// # Errors
    ///
    /// Any error. Callers in this crate report every error as [`CryptoError::Entropy`].
    fn fill(&mut self, out: &mut [u8]) -> Result<(), CryptoError>;
}

/// The operating-system random number generator (`getrandom`).
///
/// This is the only place in the crate that reaches the operating system.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsEntropy;

impl Entropy for OsEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), CryptoError> {
        getrandom::fill(out).map_err(|_| CryptoError::Entropy)
    }
}

/// Draws `N` bytes from `rng` into a buffer that is wiped on drop.
///
/// Any error of `rng` becomes [`CryptoError::Entropy`].
pub(crate) fn draw<const N: usize>(rng: &mut dyn Entropy) -> Result<Zeroizing<[u8; N]>, CryptoError> {
    let mut out = Zeroizing::new([0u8; N]);
    rng.fill(out.as_mut_slice()).map_err(|_| CryptoError::Entropy)?;
    Ok(out)
}

/// Hands 32 bytes that were already drawn to `ml-dsa`, once.
///
/// `ml-dsa` reports a failing generator with an opaque error. Drawing `rnd` first, from
/// [`Entropy`], keeps an entropy failure distinct from a library failure. A second request is an
/// error, so the library can never fall back to fixed bytes.
pub(crate) struct OneShot<'a> {
    bytes: Option<&'a [u8; 32]>,
}

impl<'a> OneShot<'a> {
    pub(crate) fn new(bytes: &'a [u8; 32]) -> Self {
        Self { bytes: Some(bytes) }
    }
}

/// The error of a [`OneShot`] that was asked for more than its 32 bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spent;

impl fmt::Display for Spent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the one-shot generator has no bytes left")
    }
}

impl core::error::Error for Spent {}

impl rand_core::TryRng for OneShot<'_> {
    type Error = Spent;

    fn try_next_u32(&mut self) -> Result<u32, Spent> {
        Err(Spent)
    }

    fn try_next_u64(&mut self) -> Result<u64, Spent> {
        Err(Spent)
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Spent> {
        match self.bytes.take() {
            Some(bytes) if dst.len() == bytes.len() => {
                dst.copy_from_slice(bytes);
                Ok(())
            }
            _ => Err(Spent),
        }
    }
}

impl rand_core::TryCryptoRng for OneShot<'_> {}

#[cfg(test)]
pub(crate) mod testing {
    //! Deterministic sources for unit tests.

    use super::Entropy;
    use crate::{CryptoError, sha512};

    /// Bytes from SHA-512 of a label and a counter. Never fails.
    pub(crate) struct Counter {
        label: &'static [u8],
        counter: u64,
    }

    impl Counter {
        pub(crate) fn new(label: &'static [u8]) -> Self {
            Self { label, counter: 0 }
        }
    }

    impl Entropy for Counter {
        fn fill(&mut self, out: &mut [u8]) -> Result<(), CryptoError> {
            for chunk in out.chunks_mut(64) {
                let block = sha512(&[self.label, &self.counter.to_be_bytes()]);
                self.counter = self.counter.wrapping_add(1);
                for (o, b) in chunk.iter_mut().zip(block.iter()) {
                    *o = *b;
                }
            }
            Ok(())
        }
    }

    /// Always fails.
    pub(crate) struct Failing;

    impl Entropy for Failing {
        fn fill(&mut self, _out: &mut [u8]) -> Result<(), CryptoError> {
            Err(CryptoError::Entropy)
        }
    }

    /// Fails with an error other than `Entropy`, to show that callers still report `Entropy`.
    pub(crate) struct FailingOther;

    impl Entropy for FailingOther {
        fn fill(&mut self, _out: &mut [u8]) -> Result<(), CryptoError> {
            Err(CryptoError::InvalidLength)
        }
    }

    /// Writes `a5` into the first half of the buffer, then fails (ruling 50).
    pub(crate) struct FailsAfterWriting;

    impl Entropy for FailsAfterWriting {
        fn fill(&mut self, out: &mut [u8]) -> Result<(), CryptoError> {
            let half = out.len() / 2;
            for b in out.iter_mut().take(half) {
                *b = 0xa5;
            }
            Err(CryptoError::Entropy)
        }
    }

    /// Counts the bytes asked of it and gives them from [`Counter`].
    pub(crate) struct Counting {
        inner: Counter,
        pub(crate) drawn: usize,
    }

    impl Counting {
        pub(crate) fn new() -> Self {
            Self {
                inner: Counter::new(b"counting"),
                drawn: 0,
            }
        }
    }

    impl Entropy for Counting {
        fn fill(&mut self, out: &mut [u8]) -> Result<(), CryptoError> {
            self.drawn = self.drawn.saturating_add(out.len());
            self.inner.fill(out)
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use rand_core::TryRng;

    use super::testing::{Failing, FailingOther};
    use super::*;

    #[test]
    fn os_entropy_fills() {
        let mut a = [0u8; 32];
        let mut b = [0u8; 32];
        OsEntropy.fill(&mut a).unwrap();
        OsEntropy.fill(&mut b).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn draw_maps_every_error_to_entropy() {
        assert_eq!(draw::<32>(&mut Failing).err(), Some(CryptoError::Entropy));
        assert_eq!(draw::<32>(&mut FailingOther).err(), Some(CryptoError::Entropy));
    }

    #[test]
    fn one_shot_gives_its_bytes_once() {
        let bytes = [7u8; 32];
        let mut rng = OneShot::new(&bytes);
        let mut out = [0u8; 32];
        rng.try_fill_bytes(&mut out).unwrap();
        assert_eq!(out, bytes);
        assert!(rng.try_fill_bytes(&mut out).is_err());
        assert!(rng.try_next_u32().is_err());
        assert!(rng.try_next_u64().is_err());
    }

    #[test]
    fn one_shot_refuses_another_length() {
        let bytes = [7u8; 32];
        let mut rng = OneShot::new(&bytes);
        let mut out = [0u8; 16];
        assert!(rng.try_fill_bytes(&mut out).is_err());
        let mut out = [0u8; 32];
        assert!(
            rng.try_fill_bytes(&mut out).is_err(),
            "spent after a refused request"
        );
    }
}
