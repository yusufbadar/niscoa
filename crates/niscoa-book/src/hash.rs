//! `state_hash`: 64-bit FNV-1a over every resting order, the same on every target.

use niscoa_types::Side;
use niscoa_types::md::L3Order;

use crate::book::Book;
use crate::matching::MatchingBook;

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
    /// Every resting order of `side` in price and queue order.
    fn hash_order(&self, side: Side) -> impl Iterator<Item = L3Order> + '_ {
        self.levels(side)
            .flat_map(move |level| self.orders_at(side, level.price))
    }

    /// A hash of every resting order in price and queue order. Equal books give equal hashes.
    ///
    /// A test aid: the value is not part of any protocol and may change between versions.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hash = Fnv(OFFSET);
        for side in [Side::Bid, Side::Ask] {
            // The count frames each side, so bids and asks cannot run into each other.
            hash.write_u64(u64::try_from(self.order_count(side)).unwrap_or(u64::MAX));
            for order in self.hash_order(side) {
                hash.write_u64(order.id.0);
                hash.write(&order.price.raw().to_le_bytes());
                hash.write_u64(order.qty.raw());
            }
        }
        hash.0
    }
}

impl MatchingBook {
    /// [`Book::state_hash`] extended with the owner of each resting order, in the same order.
    ///
    /// The owner decides self-trade prevention, so two books with equal `Book` hashes but different
    /// owners can match differently. A test aid like [`Book::state_hash`].
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let book = self.book();
        let mut hash = Fnv(book.state_hash());
        for side in [Side::Bid, Side::Ask] {
            for order in book.hash_order(side) {
                // A tag byte keeps a missing owner apart from every owner number.
                match self.owner(order.id) {
                    Some(owner) => {
                        hash.write(&[1]);
                        hash.write_u64(owner);
                    }
                    None => hash.write(&[0]),
                }
            }
        }
        hash.0
    }
}
