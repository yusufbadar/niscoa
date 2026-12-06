//! One price level: a first-in, first-out list threaded through the slab, with its totals.

use niscoa_types::md::L3Order;
use niscoa_types::{Amount, Price, Qty};
use serde::{Deserialize, Serialize};

use crate::slab::{NIL, Slab};

/// The totals of one price level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelView {
    /// The price of the level.
    pub price: Price,
    /// The total quantity resting at this price.
    pub qty: Amount,
    /// The number of orders at this price.
    pub orders: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct Level {
    pub(crate) head: usize,
    tail: usize,
    qty: Amount,
    count: usize,
}

impl Level {
    pub(crate) const fn new() -> Self {
        Self {
            head: NIL,
            tail: NIL,
            qty: Amount::ZERO,
            count: 0,
        }
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(crate) fn view(&self, price: Price) -> LevelView {
        LevelView {
            price,
            qty: self.qty,
            orders: u32::try_from(self.count).unwrap_or(u32::MAX),
        }
    }

    /// Links the unlinked node at `index` behind the tail and counts its quantity.
    pub(crate) fn push_back(&mut self, slab: &mut Slab, index: usize) {
        let old_tail = self.tail;
        let Some(node) = slab.get_mut(index) else {
            return;
        };
        node.prev = old_tail;
        node.next = NIL;
        let qty = node.order.qty;
        match slab.get_mut(old_tail) {
            Some(tail) => tail.next = index,
            None => self.head = index,
        }
        self.tail = index;
        self.count = self.count.saturating_add(1);
        self.add_qty(qty);
    }

    /// Unlinks the node at `index` and stops counting its quantity. The node stays in the slab.
    pub(crate) fn unlink(&mut self, slab: &mut Slab, index: usize) {
        let Some(node) = slab.get_mut(index) else {
            return;
        };
        let (prev, next, qty) = (node.prev, node.next, node.order.qty);
        node.prev = NIL;
        node.next = NIL;
        match slab.get_mut(prev) {
            Some(p) => p.next = next,
            None => self.head = next,
        }
        match slab.get_mut(next) {
            Some(n) => n.prev = prev,
            None => self.tail = prev,
        }
        self.count = self.count.saturating_sub(1);
        self.sub_qty(qty);
    }

    // The total cannot overflow: it is at most usize::MAX orders of u64::MAX each, below u128::MAX.
    pub(crate) fn add_qty(&mut self, qty: Qty) {
        self.qty = self.qty.checked_add(Amount::from(qty)).unwrap_or(Amount::MAX);
    }

    pub(crate) fn sub_qty(&mut self, qty: Qty) {
        self.qty = self.qty.checked_sub(Amount::from(qty)).unwrap_or(Amount::ZERO);
    }
}

/// The orders of one level in queue order.
pub(crate) struct QueueIter<'a> {
    pub(crate) slab: &'a Slab,
    pub(crate) next: usize,
}

impl Iterator for QueueIter<'_> {
    type Item = L3Order;

    fn next(&mut self) -> Option<L3Order> {
        let node = self.slab.get(self.next)?;
        self.next = node.next;
        Some(node.order)
    }
}
