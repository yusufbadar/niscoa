//! `state_hash`: 64-bit FNV-1a over every resting order, the same on every target.

use niscoa_types::Side;

use crate::book::Book;

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

struct Fnv(u64);

impl Fnv {
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(PRIME);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.write(&value.to_le_bytes());
    }
}

impl Book {
    /// A hash of every resting order in price and queue order. Equal books give equal hashes.
    ///
    /// A test aid: the value is not part of any protocol and may change between versions.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hash = Fnv(OFFSET);
        for side in [Side::Bid, Side::Ask] {
            // The count frames each side, so bids and asks cannot run into each other.
            hash.write_u64(u64::try_from(self.order_count(side)).unwrap_or(u64::MAX));
            for level in self.levels(side) {
                for order in self.orders_at(side, level.price) {
                    hash.write_u64(order.id.0);
                    hash.write(&order.price.raw().to_le_bytes());
                    hash.write_u64(order.qty.raw());
                }
            }
        }
        hash.0
    }
}
