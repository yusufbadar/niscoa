//! The raw-book mirror kept for the checksum: order id to side, price and amount token.

use core::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use niscoa_types::{OrderId, Side};

use crate::checksum::{CHECKSUM_DEPTH, raw_book_checksum};

struct Entry {
    side: Side,
    price: i64,
    /// The signed amount exactly as the venue wrote it.
    token: String,
}

/// One raw book as the venue last described it.
#[derive(Default)]
pub(crate) struct Mirror {
    orders: BTreeMap<u64, Entry>,
    bids: BTreeSet<(Reverse<i64>, u64)>,
    asks: BTreeSet<(i64, u64)>,
}

impl Mirror {
    pub(crate) fn len(&self) -> usize {
        self.orders.len()
    }

    pub(crate) fn contains(&self, id: u64) -> bool {
        self.orders.contains_key(&id)
    }

    /// Adds the order, or replaces it wherever it was.
    pub(crate) fn set(&mut self, id: u64, side: Side, price: i64, token: &str) {
        self.remove(id);
        match side {
            Side::Bid => self.bids.insert((Reverse(price), id)),
            Side::Ask => self.asks.insert((price, id)),
        };
        self.orders.insert(
            id,
            Entry {
                side,
                price,
                token: token.to_owned(),
            },
        );
    }

    /// Removes the order if it is there.
    pub(crate) fn remove(&mut self, id: u64) {
        if let Some(old) = self.orders.remove(&id) {
            match old.side {
                Side::Bid => self.bids.remove(&(Reverse(old.price), id)),
                Side::Ask => self.asks.remove(&(old.price, id)),
            };
        }
    }

    /// The checksum over the best 25 orders per side.
    pub(crate) fn checksum(&self) -> i32 {
        let token = |id: u64| self.orders.get(&id).map_or("", |e| e.token.as_str());
        let bids: Vec<(OrderId, &str)> = self
            .bids
            .iter()
            .take(CHECKSUM_DEPTH)
            .map(|&(_, id)| (OrderId(id), token(id)))
            .collect();
        let asks: Vec<(OrderId, &str)> = self
            .asks
            .iter()
            .take(CHECKSUM_DEPTH)
            .map(|&(_, id)| (OrderId(id), token(id)))
            .collect();
        raw_book_checksum(&bids, &asks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_leaves_no_trace_at_the_old_price() {
        let mut m = Mirror::default();
        m.set(1, Side::Bid, 100, "1");
        m.set(2, Side::Bid, 99, "2");
        m.set(1, Side::Bid, 98, "1");
        assert_eq!(m.len(), 2);
        assert_eq!(
            m.checksum(),
            raw_book_checksum(&[(OrderId(2), "2"), (OrderId(1), "1")], &[])
        );
        m.set(1, Side::Ask, 101, "-1");
        assert_eq!(
            m.checksum(),
            raw_book_checksum(&[(OrderId(2), "2")], &[(OrderId(1), "-1")])
        );
        m.remove(1);
        m.remove(7);
        assert_eq!(m.checksum(), raw_book_checksum(&[(OrderId(2), "2")], &[]));
    }
}
