//! Orders, fills, refusals and the events an account emits. Their JSON is fixed by `docs/API.md`.

use niscoa_book::QueuePosition;
use niscoa_types::{Amount, MarketId, OrderId, OrderKind, Price, Qty, Side, Tif};
use serde::{Deserialize, Serialize};

/// A paper order as the user places it. A market order is treated as `Ioc` whatever `tif` says.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperOrderRequest {
    /// The market to trade.
    pub market: MarketId,
    /// Buy or sell.
    pub side: Side,
    /// A limit price, or the market.
    pub kind: OrderKind,
    /// The quantity of the base asset.
    pub qty: Qty,
    /// Time in force. `Fok` is refused.
    pub tif: Tif,
    /// Refuse the order instead of letting it take liquidity.
    pub post_only: bool,
}

/// The state of a paper order. `Cancelled` covers every end with an unfilled remainder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaperOrderStatus {
    /// Resting, or being placed.
    Open,
    /// Filled in full.
    Filled,
    /// Ended with a remainder.
    Cancelled,
}

/// One paper order.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperOrder {
    /// Counts from 1 within the account and is never reused.
    pub id: OrderId,
    /// The request as it was placed.
    pub request: PaperOrderRequest,
    /// The limit price after rounding to the venue's precision. `None` for a market order.
    pub price: Option<Price>,
    /// Quantity filled so far.
    pub filled: Qty,
    /// Quantity not yet filled. `filled + remaining` is the request's quantity.
    pub remaining: Qty,
    /// Open, filled or cancelled.
    pub status: PaperOrderStatus,
    /// The order rests outside the window the feed delivers. Its queue is then not tracked.
    pub estimated: bool,
    /// The modelled queue ahead while the order is open and not estimated.
    pub queue: Option<QueuePosition>,
    /// The `now_ms` of the call that placed it.
    #[serde(with = "crate::wire::safe_u64")]
    pub created_at_ms: u64,
}

/// Whether a fill rested (maker) or took liquidity (taker).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Liquidity {
    /// The paper order was resting.
    Maker,
    /// The paper order took visible liquidity.
    Taker,
}

/// One simulated fill.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperFill {
    /// The paper order that filled.
    pub order_id: OrderId,
    /// Its market.
    pub market: MarketId,
    /// Its side.
    pub side: Side,
    /// The fill price.
    pub price: Price,
    /// The fill quantity.
    pub qty: Qty,
    /// The fee in the quote asset.
    pub fee: Amount,
    /// Maker or taker.
    pub liquidity: Liquidity,
    /// A trade beyond the order's price filled it (fill rule 8).
    pub trade_through: bool,
    /// The order's `estimated` flag at the time of the fill.
    pub estimated: bool,
    /// The `now_ms` of the call that produced the fill.
    #[serde(with = "crate::wire::safe_u64")]
    pub time_ms: u64,
}

/// Why a paper order was cancelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperCancelReason {
    /// The user cancelled it.
    Requested,
    /// The unfilled remainder of an `Ioc` limit order.
    IocRemainder,
    /// The part of a market order the visible book could not fill.
    InsufficientVisibleDepth,
    /// The market's feed state became `Closed`.
    MarketClosed,
    /// The order was open in a snapshot that was restored.
    Restored,
}

/// Why `place` or `cancel` refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum PaperReject {
    /// The market was never set with `set_market`.
    #[error("unknown market")]
    UnknownMarket,
    /// The market's quote asset is not the account's.
    #[error("the market's quote asset is not the account's")]
    QuoteNotSupported,
    /// `Fok` is not supported.
    #[error("time in force not supported")]
    UnsupportedTif,
    /// Post-only needs `Gtc`.
    #[error("post-only needs gtc")]
    PostOnlyNeedsGtc,
    /// A post-only order would take liquidity.
    #[error("post-only order would take liquidity")]
    PostOnlyWouldCross,
    /// The quantity is zero or below the market's minimum.
    #[error("quantity below the market's minimum")]
    BelowMinQty,
    /// The limit price is not positive.
    #[error("invalid price")]
    InvalidPrice,
    /// Free cash does not cover the reservation.
    #[error("insufficient cash")]
    InsufficientCash,
    /// The position minus open sells does not cover the sell.
    #[error("insufficient position")]
    InsufficientPosition,
    /// A market order while the feed is not `Live`.
    #[error("market not live")]
    MarketNotLive,
    /// No order with this id was ever placed.
    #[error("unknown order")]
    UnknownOrder,
    /// The order is no longer open.
    #[error("order not open")]
    OrderNotOpen,
}

/// Something that happened to a paper order.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum PaperEvent {
    /// A new order, as it was accepted.
    Accepted {
        /// The order.
        order: PaperOrder,
    },
    /// A fill and the order after it.
    Filled {
        /// The fill.
        fill: PaperFill,
        /// The order after the fill.
        order: PaperOrder,
    },
    /// A cancel and the order after it.
    Cancelled {
        /// The order after the cancel.
        order: PaperOrder,
        /// Why it was cancelled.
        reason: PaperCancelReason,
    },
    /// The order entered (`false`) or left (`true`) the visible window.
    EstimatedChanged {
        /// The order.
        order_id: OrderId,
        /// Its new flag.
        estimated: bool,
    },
}
