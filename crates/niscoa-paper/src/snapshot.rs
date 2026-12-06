//! The versioned JSON snapshot of an account and its consistency checks.

use niscoa_types::{Amount, OrderId};
use serde::{Deserialize, Deserializer, Serialize};

use crate::config::PaperConfig;
use crate::events::{PaperEvent, PaperOrder, PaperOrderStatus};
use crate::journal::{JOURNAL_CAPACITY, JournalEntry, MAX_SEQ};
use crate::money::{MAX_MONEY, pnl_in_range};
use crate::positions::Position;
use crate::stats::{EQUITY_CURVE_CAPACITY, EquityPoint, PaperStats};
use crate::wire::{MAX_SAFE, bounded_seq};

/// The snapshot version this crate writes and reads.
pub const SNAPSHOT_VERSION: u32 = 1;

/// The whole paper account: the persistence format in the browser and the export and import format.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperSnapshot {
    /// Always 1 when written by this crate.
    pub version: u32,
    /// The settings of the account.
    pub config: PaperConfig,
    /// Cash in the quote asset, reservations of open orders included.
    pub cash: Amount,
    /// In market order.
    pub positions: Vec<Position>,
    /// The open orders by ascending id.
    pub orders: Vec<PaperOrder>,
    /// The id the next order gets.
    pub next_order_id: OrderId,
    /// The newest entries, oldest first. Reading more than `JOURNAL_CAPACITY` is an error.
    #[serde(deserialize_with = "journal")]
    pub journal: Vec<JournalEntry>,
    /// How many older entries were dropped.
    #[serde(with = "crate::wire::safe_u64")]
    pub journal_dropped: u64,
    /// The newest points, oldest first. Reading more than `EQUITY_CURVE_CAPACITY` is an error.
    #[serde(deserialize_with = "equity_curve")]
    pub equity_curve: Vec<EquityPoint>,
    /// How many older points were dropped.
    #[serde(with = "crate::wire::safe_u64")]
    pub equity_curve_dropped: u64,
    /// The totals.
    pub stats: PaperStats,
}

/// Why `restore` refused a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum PaperError {
    /// `version` is not 1.
    #[error("unsupported snapshot version")]
    UnsupportedVersion,
    /// The snapshot contradicts itself.
    #[error("inconsistent snapshot")]
    Inconsistent,
}

fn journal<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<JournalEntry>, D::Error> {
    bounded_seq(deserializer, JOURNAL_CAPACITY)
}

fn equity_curve<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<EquityPoint>, D::Error> {
    bounded_seq(deserializer, EQUITY_CURVE_CAPACITY)
}

impl PaperSnapshot {
    /// Checks the version, that every value is in a range the account can produce and encode, and
    /// that the parts agree with each other.
    pub(crate) fn validate(&self) -> Result<(), PaperError> {
        if self.version != SNAPSHOT_VERSION {
            return Err(PaperError::UnsupportedVersion);
        }
        // Ids count up from 1, so a next id above 2^53 - 1 cannot come from an account. The bound
        // keeps the id counter far from overflow, so ids are never reused.
        let consistent = (1..=MAX_SAFE).contains(&self.next_order_id.0)
            && self.journal.len() <= JOURNAL_CAPACITY
            && self.equity_curve.len() <= EQUITY_CURVE_CAPACITY
            && self.config.in_range()
            && self.cash <= MAX_MONEY
            && self.counts_ok()
            && self.stats_ok()
            && self.curve_ok()
            && self.positions_ok()
            && self.orders_ok()
            && self.journal_ok();
        if consistent {
            Ok(())
        } else {
            Err(PaperError::Inconsistent)
        }
    }

    /// Every count fits a JSON number, and the account stops each one at 2^53 - 1, so the counts
    /// it keeps raising after a restore still encode. Orders placed are the ids given out.
    fn counts_ok(&self) -> bool {
        let stats = &self.stats;
        self.journal_dropped <= MAX_SAFE
            && self.equity_curve_dropped <= MAX_SAFE
            && stats.orders_placed < self.next_order_id.0
            && stats.fills <= MAX_SAFE
            && stats.closing_fills <= stats.fills
            && stats.winning_fills <= stats.closing_fills
    }

    /// Totals in the range the account keeps them in. A fee is never more than the quote amount of
    /// its fill, so the fees never pass the volume.
    fn stats_ok(&self) -> bool {
        let stats = &self.stats;
        stats.volume_quote <= MAX_MONEY
            && stats.fees_paid <= stats.volume_quote
            && stats.max_drawdown <= MAX_MONEY
            && pnl_in_range(stats.realized_pnl)
    }

    fn curve_ok(&self) -> bool {
        self.equity_curve
            .iter()
            .all(|point| point.time_ms <= MAX_SAFE && point.equity <= MAX_MONEY)
    }

    fn positions_ok(&self) -> bool {
        let quote = self.config.quote.as_str();
        let sorted = self
            .positions
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a.market < b.market));
        sorted
            && self.positions.iter().all(|p| {
                p.market.quote() == quote
                    && p.avg_cost.raw() >= 0
                    && (!p.qty.is_zero() || p.avg_cost.is_zero())
                    && pnl_in_range(p.realized_pnl)
                    && p.fees <= self.stats.fees_paid
            })
    }

    fn orders_ok(&self) -> bool {
        let quote = self.config.quote.as_str();
        let ascending = self
            .orders
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a.id < b.id));
        ascending
            && self.orders.iter().all(|order| {
                order.id.0 >= 1
                    && order.id < self.next_order_id
                    && order.status == PaperOrderStatus::Open
                    && !order.remaining.is_zero()
                    && order.filled.checked_add(order.remaining) == Some(order.request.qty)
                    && order.request.market.quote() == quote
                    && order.created_at_ms <= MAX_SAFE
            })
    }

    fn journal_ok(&self) -> bool {
        let (Some(first), Some(last)) = (self.journal.first(), self.journal.last()) else {
            return true;
        };
        // The dropped count stops at 2^53 - 1 while the seq goes on, so a stopped count only says
        // that the first entry comes later.
        let starts_right = self.journal_dropped.checked_add(1) == Some(first.seq)
            || (self.journal_dropped == MAX_SAFE && first.seq > MAX_SAFE);
        let entries_ok = self.journal.iter().all(|entry| {
            event_order_id(&entry.event) < self.next_order_id
                && entry.time_ms <= MAX_SAFE
                && event_times_ok(&entry.event)
        });
        starts_right
            && entries_ok
            // The account never writes a seq above MAX_SEQ, so a higher one is crafted.
            && last.seq <= MAX_SEQ
            && self
                .journal
                .windows(2)
                .all(|pair| matches!(pair, [a, b] if a.seq.checked_add(1) == Some(b.seq)))
    }
}

/// The times an event carries fit a JSON number.
fn event_times_ok(event: &PaperEvent) -> bool {
    match event {
        PaperEvent::Accepted { order } | PaperEvent::Cancelled { order, .. } => {
            order.created_at_ms <= MAX_SAFE
        }
        PaperEvent::Filled { fill, order } => fill.time_ms <= MAX_SAFE && order.created_at_ms <= MAX_SAFE,
        PaperEvent::EstimatedChanged { .. } => true,
    }
}

fn event_order_id(event: &PaperEvent) -> OrderId {
    match event {
        PaperEvent::Accepted { order }
        | PaperEvent::Filled { order, .. }
        | PaperEvent::Cancelled { order, .. } => order.id,
        PaperEvent::EstimatedChanged { order_id, .. } => *order_id,
    }
}
