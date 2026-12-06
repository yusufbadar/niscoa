//! The L3 book: storage, delta application and the plain views.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use niscoa_types::md::{L3Delta, L3Order};
use niscoa_types::{OrderId, Price, Qty, Side};
use rustc_hash::FxHashMap;

use crate::error::BookError;
use crate::level::{Level, LevelView, QueueIter};
use crate::slab::{NIL, Slab};

/// What one delta, snapshot step or match did to one resting order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BookChange {
    /// A new order joined the tail of its level.
    Added(L3Order),
    /// The order's quantity fell by `by` and it kept its place. `order` is the state after the change.
    Reduced {
        /// The order after the change.
        order: L3Order,
        /// How much its quantity fell.
        by: Qty,
    },
    /// The order's quantity rose by `by` and it kept its place. `order` is the state after the change.
    Increased {
        /// The order after the change.
        order: L3Order,
        /// How much its quantity rose.
        by: Qty,
    },
    /// The order changed price or side and joined the tail of its new level.
    Moved {
        /// The order before the move.
        from: L3Order,
        /// The order after the move.
        to: L3Order,
    },
    /// The order left the book. This is the order as it was.
    Removed(L3Order),
}

/// Levels of both sides keyed by price, and the order count of each side.
#[derive(Clone, Debug, Default)]
struct Sides {
    bids: BTreeMap<Price, Level>,
    asks: BTreeMap<Price, Level>,
    bid_orders: usize,
    ask_orders: usize,
}

impl Sides {
    const fn map(&self, side: Side) -> &BTreeMap<Price, Level> {
        match side {
            Side::Bid => &self.bids,
            Side::Ask => &self.asks,
        }
    }

    const fn map_mut(&mut self, side: Side) -> &mut BTreeMap<Price, Level> {
        match side {
            Side::Bid => &mut self.bids,
            Side::Ask => &mut self.asks,
        }
    }

    const fn count_mut(&mut self, side: Side) -> &mut usize {
        match side {
            Side::Bid => &mut self.bid_orders,
            Side::Ask => &mut self.ask_orders,
        }
    }

    /// The best level of `side`: the highest bid or the lowest ask.
    fn best(&self, side: Side) -> Option<(&Price, &Level)> {
        match side {
            Side::Bid => self.bids.last_key_value(),
            Side::Ask => self.asks.first_key_value(),
        }
    }
}

/// An L3 (order by order) book.
///
/// Orders sit in a slab. Each price level is a first-in, first-out list threaded through the slab.
/// The id index is a hash map with a fixed seed and is never iterated.
#[derive(Clone, Debug, Default)]
pub struct Book {
    slab: Slab,
    sides: Sides,
    index: FxHashMap<OrderId, usize>,
}

fn validate(delta: &L3Delta) -> Result<(), BookError> {
    match delta {
        L3Delta::Set(order) => validate_order(order),
        L3Delta::Remove { .. } => Ok(()),
    }
}

fn validate_order(order: &L3Order) -> Result<(), BookError> {
    if order.qty.is_zero() {
        Err(BookError::ZeroQty)
    } else if !order.price.is_positive() {
        Err(BookError::InvalidPrice)
    } else {
        Ok(())
    }
}

impl Book {
    /// An empty book.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Removes every order and frees the memory the book held, so one large snapshot does not pin it.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Replaces the whole book with `orders`, added in the order given.
    ///
    /// A repeated id in `orders` is applied as a `Set` of a known id.
    ///
    /// # Errors
    ///
    /// The first invalid order's error. The book is then unchanged.
    pub fn apply_snapshot(&mut self, orders: &[L3Order]) -> Result<(), BookError> {
        orders.iter().try_for_each(validate_order)?;
        self.clear();
        for order in orders {
            self.set(*order);
        }
        Ok(())
    }

    /// Applies one delta and appends what it changed to `out`.
    ///
    /// # Errors
    ///
    /// [`BookError::ZeroQty`] or [`BookError::InvalidPrice`] for a bad `Set`. The book is then unchanged.
    pub fn apply_delta(&mut self, delta: &L3Delta, out: &mut Vec<BookChange>) -> Result<(), BookError> {
        validate(delta)?;
        self.apply_valid(delta, out);
        Ok(())
    }

    /// Applies every delta in order, or none of them.
    ///
    /// # Errors
    ///
    /// The first invalid delta's error. The book and `out` are then unchanged.
    pub fn apply_batch(&mut self, deltas: &[L3Delta], out: &mut Vec<BookChange>) -> Result<(), BookError> {
        deltas.iter().try_for_each(validate)?;
        for delta in deltas {
            self.apply_valid(delta, out);
        }
        Ok(())
    }

    fn apply_valid(&mut self, delta: &L3Delta, out: &mut Vec<BookChange>) {
        let change = match *delta {
            L3Delta::Set(order) => self.set(order),
            L3Delta::Remove { id, .. } => self.remove(id).map(BookChange::Removed),
        };
        out.extend(change);
    }

    /// The number of resting orders.
    #[must_use]
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Whether no order rests.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// The number of resting orders on `side`.
    #[must_use]
    pub const fn order_count(&self, side: Side) -> usize {
        match side {
            Side::Bid => self.sides.bid_orders,
            Side::Ask => self.sides.ask_orders,
        }
    }

    /// The resting order with this id.
    #[must_use]
    pub fn order(&self, id: OrderId) -> Option<L3Order> {
        let index = *self.index.get(&id)?;
        Some(self.slab.get(index)?.order)
    }

    /// The best level of `side`: the highest bid or the lowest ask.
    #[must_use]
    pub fn best(&self, side: Side) -> Option<LevelView> {
        self.sides.best(side).map(|(price, level)| level.view(*price))
    }

    /// The worst level of `side`: the lowest bid or the highest ask.
    #[must_use]
    pub fn worst(&self, side: Side) -> Option<LevelView> {
        let map = self.sides.map(side);
        let entry = match side {
            Side::Bid => map.first_key_value(),
            Side::Ask => map.last_key_value(),
        };
        entry.map(|(price, level)| level.view(*price))
    }

    /// The level of `side` at `price`, if any order rests there.
    #[must_use]
    pub fn level(&self, side: Side, price: Price) -> Option<LevelView> {
        self.sides.map(side).get(&price).map(|level| level.view(price))
    }

    /// The levels of `side`, best price first.
    pub fn levels(&self, side: Side) -> impl Iterator<Item = LevelView> + '_ {
        let map = self.sides.map(side);
        let (ascending, descending) = match side {
            Side::Ask => (Some(map.iter()), None),
            Side::Bid => (None, Some(map.iter().rev())),
        };
        ascending
            .into_iter()
            .flatten()
            .chain(descending.into_iter().flatten())
            .map(|(price, level)| level.view(*price))
    }

    /// The orders of `side` at `price` in queue order.
    pub fn orders_at(&self, side: Side, price: Price) -> impl Iterator<Item = L3Order> + '_ {
        let head = self.sides.map(side).get(&price).map_or(NIL, |level| level.head);
        QueueIter {
            slab: &self.slab,
            next: head,
        }
    }

    /// The order at the front of the best level of `side`.
    pub(crate) fn front(&self, side: Side) -> Option<L3Order> {
        let (_, level) = self.sides.best(side)?;
        Some(self.slab.get(level.head)?.order)
    }

    fn slot(&self, id: OrderId) -> Option<usize> {
        self.index.get(&id).copied()
    }

    /// Applies a validated `Set` and returns the change, if any.
    pub(crate) fn set(&mut self, order: L3Order) -> Option<BookChange> {
        let Some(index) = self.slot(order.id) else {
            self.insert_tail(order);
            return Some(BookChange::Added(order));
        };
        let old = self.slab.get(index)?.order;
        if old.side != order.side || old.price != order.price {
            self.detach(index);
            self.insert_tail(order);
            return Some(BookChange::Moved { from: old, to: order });
        }
        let change = match order.qty.cmp(&old.qty) {
            Ordering::Equal => return None,
            Ordering::Less => BookChange::Reduced {
                order,
                by: old.qty.checked_sub(order.qty)?,
            },
            Ordering::Greater => BookChange::Increased {
                order,
                by: order.qty.checked_sub(old.qty)?,
            },
        };
        if let Some(node) = self.slab.get_mut(index) {
            node.order.qty = order.qty;
        }
        if let Some(level) = self.sides.map_mut(order.side).get_mut(&order.price) {
            level.sub_qty(old.qty);
            level.add_qty(order.qty);
        }
        Some(change)
    }

    /// Removes the order with this id and returns it as it was.
    pub(crate) fn remove(&mut self, id: OrderId) -> Option<L3Order> {
        let index = self.slot(id)?;
        self.detach(index)
    }

    fn insert_tail(&mut self, order: L3Order) {
        let index = self.slab.insert(order);
        let level = self
            .sides
            .map_mut(order.side)
            .entry(order.price)
            .or_insert_with(Level::new);
        level.push_back(&mut self.slab, index);
        self.index.insert(order.id, index);
        let count = self.sides.count_mut(order.side);
        *count = count.saturating_add(1);
    }

    fn detach(&mut self, index: usize) -> Option<L3Order> {
        let order = self.slab.get(index)?.order;
        let map = self.sides.map_mut(order.side);
        if let Some(level) = map.get_mut(&order.price) {
            level.unlink(&mut self.slab, index);
            if level.is_empty() {
                map.remove(&order.price);
            }
        }
        self.slab.remove(index);
        self.index.remove(&order.id);
        let count = self.sides.count_mut(order.side);
        *count = count.saturating_sub(1);
        Some(order)
    }
}

#[cfg(test)]
mod tests {
    use niscoa_types::md::L3Order;
    use niscoa_types::{OrderId, Price, Qty, Side};

    use super::Book;

    fn bid(id: u64) -> L3Order {
        L3Order {
            id: OrderId(id),
            side: Side::Bid,
            price: Price::from_raw(100),
            qty: Qty::from_raw(1),
        }
    }

    #[test]
    fn a_small_snapshot_after_a_large_one_frees_the_memory() {
        let mut book = Book::new();
        let large: Vec<L3Order> = (0..10_000).map(bid).collect();
        assert_eq!(book.apply_snapshot(&large), Ok(()));
        assert_eq!(book.apply_snapshot(&[bid(1)]), Ok(()));
        assert!(book.slab.capacity() < 100, "slab keeps {}", book.slab.capacity());
        assert!(
            book.index.capacity() < 100,
            "index keeps {}",
            book.index.capacity()
        );
    }

    #[test]
    fn clear_frees_the_memory() {
        let mut book = Book::new();
        let large: Vec<L3Order> = (0..10_000).map(bid).collect();
        assert_eq!(book.apply_snapshot(&large), Ok(()));
        book.clear();
        assert_eq!(book.slab.capacity(), 0);
        assert_eq!(book.index.capacity(), 0);
    }
}
