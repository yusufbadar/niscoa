//! Account totals and the equity curve.

use niscoa_types::{Amount, Notional};
use serde::{Deserialize, Serialize};

/// The equity curve keeps at most this many points.
pub const EQUITY_CURVE_CAPACITY: usize = 10_000;

/// `on_time` adds an equity point when this long has passed since its last one.
pub const EQUITY_INTERVAL_MS: u64 = 60_000;

/// Totals of the account.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperStats {
    /// Accepted orders.
    #[serde(with = "crate::wire::safe_u64")]
    pub orders_placed: u64,
    /// Fills.
    #[serde(with = "crate::wire::safe_u64")]
    pub fills: u64,
    /// Quote value of every fill: what a buy paid and what a sell received, fees excluded.
    pub volume_quote: Amount,
    /// Every fee paid.
    pub fees_paid: Amount,
    /// Realised profit of every sell, after every fee: the buy fees through the average cost, and the
    /// sell fee.
    pub realized_pnl: Notional,
    /// Sell fills.
    #[serde(with = "crate::wire::safe_u64")]
    pub closing_fills: u64,
    /// Sell fills whose realised profit is positive.
    #[serde(with = "crate::wire::safe_u64")]
    pub winning_fills: u64,
    /// The largest fall of equity from an earlier peak, over the points of the equity curve.
    pub max_drawdown: Amount,
}

/// The equity of the account at one time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EquityPoint {
    /// The `now_ms` of the call that added the point.
    #[serde(with = "crate::wire::safe_u64")]
    pub time_ms: u64,
    /// Cash plus the marked value of every position.
    pub equity: Amount,
}
