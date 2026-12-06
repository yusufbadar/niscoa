//! The versioned JSON snapshot of an account and its consistency checks.

use niscoa_types::{Amount, OrderId};
use serde::{Deserialize, Serialize};

use crate::config::PaperConfig;
use crate::events::{PaperEvent, PaperOrder, PaperOrderStatus};
use crate::journal::{JOURNAL_CAPACITY, JournalEntry};
use crate::positions::Position;
use crate::stats::{EQUITY_CURVE_CAPACITY, EquityPoint, PaperStats};
use crate::wire::MAX_SAFE;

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
    /// The newest entries, oldest first.
    pub journal: Vec<JournalEntry>,
    /// How many older entries were dropped.
    #[serde(with = "crate::wire::safe_u64")]
    pub journal_dropped: u64,
    /// The newest points, oldest first.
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

impl PaperSnapshot {
    /// Checks the version and that the parts agree with each other.
    pub(crate) fn validate(&self) -> Result<(), PaperError> {
        if self.version != SNAPSHOT_VERSION {
            return Err(PaperError::UnsupportedVersion);
        }
        // Ids count up from 1, so a next id above 2^53 - 1 cannot come from an account. The bound
        // keeps the id counter far from overflow, so ids are never reused.
        let consistent = (1..=MAX_SAFE).contains(&self.next_order_id.0)
            && self.journal.len() <= JOURNAL_CAPACITY
            && self.equity_curve.len() <= EQUITY_CURVE_CAPACITY
            && self.positions_ok()
            && self.orders_ok()
            && self.journal_ok();
        if consistent {
            Ok(())
        } else {
            Err(PaperError::Inconsistent)
        }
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
            })
    }

    fn journal_ok(&self) -> bool {
        let Some(first) = self.journal.first() else {
            return true;
        };
        let starts_right = self.journal_dropped.checked_add(1) == Some(first.seq);
        let ids_used = self
            .journal
            .iter()
            .all(|entry| event_order_id(&entry.event) < self.next_order_id);
        starts_right
            && ids_used
            && self
                .journal
                .windows(2)
                .all(|pair| matches!(pair, [a, b] if a.seq.checked_add(1) == Some(b.seq)))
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
