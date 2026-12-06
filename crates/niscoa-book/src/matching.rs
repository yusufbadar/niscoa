//! Price-time matching with cancel-taker self-trade prevention (PROTOCOL 10.7).

use std::collections::{BTreeMap, BTreeSet};

use niscoa_types::md::L3Order;
use niscoa_types::{OrderId, Price, Qty, Side, Tif};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::book::{Book, BookChange};
use crate::error::CancelError;

/// An order handed to the matching engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NewOrder {
    /// Chosen by the caller and unique among resting orders.
    pub id: OrderId,
    /// Opaque owner number. Orders of one owner never trade with each other.
    pub owner: u64,
    /// The side of the incoming order.
    pub side: Side,
    /// The limit price.
    pub price: Price,
    /// The quantity to trade.
    pub qty: Qty,
    /// `Gtc` or `Ioc`. `Fok` is rejected.
    pub tif: Tif,
    /// Rest only: reject instead of taking liquidity.
    pub post_only: bool,
}

/// One trade between a resting order and the incoming one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MatchFill {
    /// The resting order.
    pub maker_order: OrderId,
    /// The incoming order.
    pub taker_order: OrderId,
    /// Owner of the resting order.
    pub maker_owner: u64,
    /// Owner of the incoming order.
    pub taker_owner: u64,
    /// Side of the incoming order.
    pub taker_side: Side,
    /// The resting order's price.
    pub price: Price,
    /// The traded quantity.
    pub qty: Qty,
    /// What is left of the resting order after this fill.
    pub maker_remaining: Qty,
    /// What is left of the incoming order after this fill.
    pub taker_remaining: Qty,
}

/// Why an order's remainder was cancelled. `IocRemainder` and `SelfTrade` come only from `submit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelReason {
    /// The owner asked for it.
    Requested,
    /// The unfilled part of an `Ioc` order.
    IocRemainder,
    /// The next resting order to match had the same owner.
    SelfTrade,
    /// The order reached its expiry.
    OrderExpired,
    /// The grant that placed the order expired.
    GrantExpired,
    /// The grant that placed the order was revoked.
    GrantRevoked,
}

/// Why `submit` refused an order. A refused order changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RejectReason {
    /// Quantity 0.
    ZeroQty,
    /// The price is zero or negative.
    InvalidPrice,
    /// `Tif::Fok`.
    UnsupportedTif,
    /// A post-only order whose time in force is not `Gtc`.
    PostOnlyNeedsGtc,
    /// A post-only order that would take liquidity.
    PostOnlyWouldCross,
    /// An order with this id is resting.
    DuplicateId,
}

/// What happened to an incoming order or a cancelled one, in the order it happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchEvent {
    /// The order was refused. Nothing else follows.
    Rejected {
        /// The refused order.
        id: OrderId,
        /// Why.
        reason: RejectReason,
    },
    /// A trade.
    Fill(MatchFill),
    /// The remainder rests on the book.
    Rested {
        /// The order now resting.
        id: OrderId,
        /// Its resting quantity.
        remaining: Qty,
    },
    /// The remainder was cancelled.
    Cancelled {
        /// The cancelled order.
        id: OrderId,
        /// The quantity that will not trade.
        remaining: Qty,
        /// Why.
        reason: CancelReason,
    },
}

/// A [`Book`] with matching, and the owner of each resting order.
#[derive(Clone, Debug, Default)]
pub struct MatchingBook {
    book: Book,
    // Never iterated: `by_owner` serves every listing.
    owners: FxHashMap<OrderId, u64>,
    by_owner: BTreeMap<u64, BTreeSet<OrderId>>,
}

/// Whether an incoming order on `side` with limit `limit` can trade with a resting order at `resting`.
fn crosses(side: Side, limit: Price, resting: Price) -> bool {
    match side {
        Side::Bid => resting <= limit,
        Side::Ask => resting >= limit,
    }
}

impl MatchingBook {
    /// An empty matching book.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The resting orders.
    #[must_use]
    pub const fn book(&self) -> &Book {
        &self.book
    }

    /// The owner of a resting order.
    #[must_use]
    pub fn owner(&self, id: OrderId) -> Option<u64> {
        self.owners.get(&id).copied()
    }

    /// The resting quantity of an order.
    #[must_use]
    pub fn remaining(&self, id: OrderId) -> Option<Qty> {
        self.book.order(id).map(|order| order.qty)
    }

    /// The resting orders of `owner`, by ascending id.
    #[must_use]
    pub fn orders_of(&self, owner: u64) -> Vec<OrderId> {
        self.by_owner
            .get(&owner)
            .map(|ids| ids.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Whether an incoming order on `side` at `price` would trade with a resting order
    /// (PROTOCOL 10.6, step 19).
    #[must_use]
    pub fn would_cross(&self, side: Side, price: Price) -> bool {
        self.book
            .best(side.opposite())
            .is_some_and(|best| crosses(side, price, best.price))
    }

    /// The first failure, checked in this order: `ZeroQty`, `InvalidPrice`, `UnsupportedTif`,
    /// `PostOnlyNeedsGtc`, `DuplicateId`, `PostOnlyWouldCross`.
    fn check(&self, order: &NewOrder) -> Option<RejectReason> {
        if order.qty.is_zero() {
            Some(RejectReason::ZeroQty)
        } else if !order.price.is_positive() {
            Some(RejectReason::InvalidPrice)
        } else if order.tif == Tif::Fok {
            Some(RejectReason::UnsupportedTif)
        } else if order.post_only && order.tif != Tif::Gtc {
            Some(RejectReason::PostOnlyNeedsGtc)
        } else if self.book.order(order.id).is_some() {
            Some(RejectReason::DuplicateId)
        } else if order.post_only && self.would_cross(order.side, order.price) {
            Some(RejectReason::PostOnlyWouldCross)
        } else {
            None
        }
    }

    /// Matches `order` against the book, then rests or cancels its remainder.
    ///
    /// `events` receives one `Fill` per match and then one final event for the order: `Rested`,
    /// `Cancelled`, or none when it filled completely. A refused order gives one `Rejected` event and
    /// nothing else. `changes` receives the book changes in the same order.
    pub fn submit(&mut self, order: NewOrder, events: &mut Vec<MatchEvent>, changes: &mut Vec<BookChange>) {
        if let Some(reason) = self.check(&order) {
            events.push(MatchEvent::Rejected { id: order.id, reason });
            return;
        }
        let mut remaining = order.qty;
        let maker_side = order.side.opposite();
        while !remaining.is_zero() {
            let Some(maker) = self.book.front(maker_side) else {
                break;
            };
            if !crosses(order.side, order.price, maker.price) {
                break;
            }
            let maker_owner = self.owner(maker.id);
            debug_assert!(maker_owner.is_some(), "resting order has no owner");
            // Every resting order has an owner. If one were missing, matching stops instead of
            // trading with an unknown party, and `SelfTrade` is only a fallback reason.
            let maker_owner = maker_owner.unwrap_or(order.owner);
            if maker_owner == order.owner {
                events.push(MatchEvent::Cancelled {
                    id: order.id,
                    remaining,
                    reason: CancelReason::SelfTrade,
                });
                return;
            }
            let qty = remaining.min(maker.qty);
            let maker_remaining = maker.qty.checked_sub(qty).unwrap_or(Qty::ZERO);
            remaining = remaining.checked_sub(qty).unwrap_or(Qty::ZERO);
            events.push(MatchEvent::Fill(MatchFill {
                maker_order: maker.id,
                taker_order: order.id,
                maker_owner,
                taker_owner: order.owner,
                taker_side: order.side,
                price: maker.price,
                qty,
                maker_remaining,
                taker_remaining: remaining,
            }));
            if maker_remaining.is_zero() {
                changes.extend(self.book.remove(maker.id).map(BookChange::Removed));
                self.forget(maker.id);
            } else {
                changes.extend(self.book.set(L3Order {
                    qty: maker_remaining,
                    ..maker
                }));
            }
        }
        if remaining.is_zero() {
            return;
        }
        if order.tif == Tif::Gtc {
            changes.extend(self.book.set(L3Order {
                id: order.id,
                side: order.side,
                price: order.price,
                qty: remaining,
            }));
            self.owners.insert(order.id, order.owner);
            self.by_owner.entry(order.owner).or_default().insert(order.id);
            events.push(MatchEvent::Rested {
                id: order.id,
                remaining,
            });
        } else {
            events.push(MatchEvent::Cancelled {
                id: order.id,
                remaining,
                reason: CancelReason::IocRemainder,
            });
        }
    }

    /// Cancels a resting order of `owner`. Nothing is emitted or changed on an error.
    ///
    /// `reason` is `Requested` (PROTOCOL 10.9), `OrderExpired`, `GrantExpired` or `GrantRevoked`
    /// (PROTOCOL 10.10).
    ///
    /// # Errors
    ///
    /// [`CancelError::ReasonNotAllowed`] for `IocRemainder` or `SelfTrade`, which only `submit` gives;
    /// this is checked first. [`CancelError::NotFound`] when no order with `id` rests for `owner`:
    /// the id is unknown, another owner's, or an order of `owner` that already filled or was
    /// cancelled. The book cannot tell these apart, so the node answers PROTOCOL 10.9 steps 8
    /// (`order_not_found`) and 9 (`order_not_open`) from its own order record before calling this.
    pub fn cancel_owned(
        &mut self,
        id: OrderId,
        owner: u64,
        reason: CancelReason,
        events: &mut Vec<MatchEvent>,
        changes: &mut Vec<BookChange>,
    ) -> Result<(), CancelError> {
        if matches!(reason, CancelReason::IocRemainder | CancelReason::SelfTrade) {
            return Err(CancelError::ReasonNotAllowed);
        }
        if self.owner(id) != Some(owner) {
            return Err(CancelError::NotFound);
        }
        let Some(order) = self.book.remove(id) else {
            return Err(CancelError::NotFound);
        };
        self.forget(id);
        events.push(MatchEvent::Cancelled {
            id,
            remaining: order.qty,
            reason,
        });
        changes.push(BookChange::Removed(order));
        Ok(())
    }

    fn forget(&mut self, id: OrderId) {
        let Some(owner) = self.owners.remove(&id) else {
            return;
        };
        if let Some(ids) = self.by_owner.get_mut(&owner) {
            ids.remove(&id);
            if ids.is_empty() {
                self.by_owner.remove(&owner);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use niscoa_types::{OrderId, Price, Qty, Side, Tif};

    use super::{CancelError, CancelReason, MatchingBook, NewOrder};

    fn order(id: u64, owner: u64, side: Side) -> NewOrder {
        NewOrder {
            id: OrderId(id),
            owner,
            side,
            price: Price::from_raw(100),
            qty: Qty::from_raw(1),
            tif: Tif::Gtc,
            post_only: false,
        }
    }

    // A resting order without an owner record means the book and the owners map have drifted apart.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "resting order has no owner")]
    fn a_resting_order_without_an_owner_is_caught_in_debug_builds() {
        let mut book = MatchingBook::new();
        let (mut events, mut changes) = (Vec::new(), Vec::new());
        book.submit(order(1, 7, Side::Ask), &mut events, &mut changes);
        book.owners.clear();
        book.submit(order(2, 8, Side::Bid), &mut events, &mut changes);
    }

    // An owner record without a resting order means the two maps drifted apart. The cancel finds
    // nothing and emits nothing.
    #[test]
    fn cancel_owned_of_an_owner_record_without_an_order_is_not_found() {
        let mut book = MatchingBook::new();
        book.owners.insert(OrderId(1), 7);
        book.by_owner.entry(7).or_default().insert(OrderId(1));
        let (mut events, mut changes) = (Vec::new(), Vec::new());
        assert_eq!(
            book.cancel_owned(OrderId(1), 7, CancelReason::Requested, &mut events, &mut changes),
            Err(CancelError::NotFound)
        );
        assert!(events.is_empty() && changes.is_empty());
    }
}
