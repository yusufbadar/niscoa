//! Account settings and the per-market settings the venue dictates.

use niscoa_types::{Amount, AssetId, MarketId, Qty, SCALE};
use serde::{Deserialize, Serialize};

/// The settings of a paper account.
///
/// The fees are in basis points of the quote amount of a fill. They are settings, not a venue's fee
/// schedule. JSON: `{"quote":"USD","startingCash":"100000","makerFeeBps":10,"takerFeeBps":20}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperConfig {
    /// The one quote asset the account trades in.
    pub quote: AssetId,
    /// Cash at creation, in the quote asset.
    pub starting_cash: Amount,
    /// Fee of a fill that rested, in basis points.
    pub maker_fee_bps: u32,
    /// Fee of a fill that took liquidity, in basis points.
    pub taker_fee_bps: u32,
}

/// Starting cash of the default configuration: 100 000 whole units.
const DEFAULT_STARTING_CASH: u128 = 100_000 * SCALE as u128;

impl Default for PaperConfig {
    /// Quote `USD`, starting cash 100 000, maker 10 bps, taker 20 bps.
    fn default() -> Self {
        Self {
            quote: usd(),
            starting_cash: Amount::from_raw(DEFAULT_STARTING_CASH),
            maker_fee_bps: 10,
            taker_fee_bps: 20,
        }
    }
}

// The argument is a constant that the asset id rules accept, so this never fails.
#[allow(clippy::expect_used)]
fn usd() -> AssetId {
    AssetId::try_from("USD").expect("USD is a valid asset id")
}

/// What the account needs to know about one market: its venue precision and the book window.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperMarket {
    /// The market.
    pub market: MarketId,
    /// The smallest order quantity the venue accepts.
    pub min_qty: Qty,
    /// Significant digits of a limit price. 0 leaves prices as they are.
    pub price_sig_digits: u32,
    /// Orders per side the feed delivers: the window of fill rule 5.
    pub book_len: u32,
}
