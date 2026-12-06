//! The raw-book checksum.

use core::fmt::Write as _;

use niscoa_types::OrderId;

/// Orders per side that the venue's checksum covers.
pub(crate) const CHECKSUM_DEPTH: usize = 25;

/// CRC-32 (IEEE) of the checksum string, as a signed 32-bit value.
///
/// `bids` and `asks` are in book order: best price first, equal prices by ascending id. Only the
/// first 25 of each side count. The string interleaves bid id, bid amount, ask id and ask amount,
/// joined by `:`, and skips a side once it runs out. Amounts are the tokens exactly as the venue
/// wrote them, signed: asks are negative.
#[must_use]
pub fn raw_book_checksum(bids: &[(OrderId, &str)], asks: &[(OrderId, &str)]) -> i32 {
    let mut text = String::with_capacity(1024);
    let mut bids = bids.iter().take(CHECKSUM_DEPTH);
    let mut asks = asks.iter().take(CHECKSUM_DEPTH);
    loop {
        let bid = bids.next();
        let ask = asks.next();
        if bid.is_none() && ask.is_none() {
            break;
        }
        for (id, amount) in bid.into_iter().chain(ask) {
            if !text.is_empty() {
                text.push(':');
            }
            // Writing to a String cannot fail.
            let _ = write!(text, "{}:{amount}", id.0);
        }
    }
    i32::from_ne_bytes(crc32fast::hash(text.as_bytes()).to_ne_bytes())
}
