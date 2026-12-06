//! Trades channel: snapshot, `te` frames and deduplication by trade id.

use std::collections::{BTreeSet, VecDeque};

use niscoa_types::Side;
use niscoa_types::md::Trade;
use serde_json::value::RawValue;

use crate::wire::{self, TokenError};

/// Trade ids remembered for deduplication. The venue's snapshot holds about 30.
const SEEN_CAP: usize = 4096;
/// `te` frames held while the snapshot has not arrived.
const EARLY_CAP: usize = 1024;

/// One trades channel. The memory of delivered ids outlives reconnects, so that a trade is sent as a
/// `Trade` at most once.
pub(crate) struct TradeStream {
    awaiting_snapshot: bool,
    early: Vec<Trade>,
    seen: BTreeSet<u64>,
    seen_order: VecDeque<u64>,
}

impl Default for TradeStream {
    fn default() -> Self {
        Self {
            awaiting_snapshot: true,
            early: Vec::new(),
            seen: BTreeSet::new(),
            seen_order: VecDeque::new(),
        }
    }
}

impl TradeStream {
    /// The next data frame is a snapshot again.
    pub(crate) fn reset(&mut self) {
        self.awaiting_snapshot = true;
        self.early.clear();
    }

    pub(crate) fn awaiting_snapshot(&self) -> bool {
        self.awaiting_snapshot
    }

    /// Reads the snapshot. Returns the snapshot, oldest first, and the held `te` trades it did not
    /// contain.
    pub(crate) fn on_snapshot(&mut self, body: &RawValue) -> Result<(Vec<Trade>, Vec<Trade>), TokenError> {
        let items = wire::array(body).ok_or(TokenError::Malformed)?;
        let entries = if items.first().is_some_and(|f| !wire::is_array(f)) {
            vec![body]
        } else {
            items
        };
        let mut snapshot = Vec::with_capacity(entries.len());
        let mut ids = BTreeSet::new();
        // The venue sends newest first.
        for raw in entries.into_iter().rev() {
            match parse_trade(raw) {
                Ok(trade) => {
                    if ids.insert(trade.id) {
                        snapshot.push(trade);
                    }
                }
                Err(TokenError::Unsupported) => return Err(TokenError::Unsupported),
                Err(TokenError::Malformed) => {}
            }
        }
        for t in &snapshot {
            self.remember(t.id);
        }
        self.awaiting_snapshot = false;
        let mut later = Vec::new();
        for t in core::mem::take(&mut self.early) {
            if self.remember(t.id) {
                later.push(t);
            }
        }
        Ok((snapshot, later))
    }

    /// Reads a `te` payload. `Ok(None)` for a duplicate, a malformed trade or one held for the
    /// snapshot.
    pub(crate) fn on_executed(&mut self, payload: &RawValue) -> Result<Option<Trade>, TokenError> {
        let trade = match parse_trade(payload) {
            Ok(t) => t,
            Err(TokenError::Unsupported) => return Err(TokenError::Unsupported),
            Err(TokenError::Malformed) => return Ok(None),
        };
        if self.awaiting_snapshot {
            if self.early.len() < EARLY_CAP && !self.early.iter().any(|t| t.id == trade.id) {
                self.early.push(trade);
            }
            return Ok(None);
        }
        Ok(self.remember(trade.id).then_some(trade))
    }

    /// Records an id. `false` when it was already known.
    fn remember(&mut self, id: u64) -> bool {
        if !self.seen.insert(id) {
            return false;
        }
        self.seen_order.push_back(id);
        while self.seen_order.len() > SEEN_CAP {
            if let Some(old) = self.seen_order.pop_front() {
                self.seen.remove(&old);
            }
        }
        true
    }
}

/// `[ID, MTS, AMOUNT, PRICE]`. A positive amount means the taker bought.
fn parse_trade(raw: &RawValue) -> Result<Trade, TokenError> {
    let fields = wire::array(raw).ok_or(TokenError::Malformed)?;
    let mut fields = fields.into_iter();
    let (Some(id), Some(mts), Some(amount), Some(price)) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err(TokenError::Malformed);
    };
    let id = wire::uint(id).ok_or(TokenError::Malformed)?;
    let time_ms = wire::time(mts).ok_or(TokenError::Malformed)?;
    let (negative, qty) = wire::exact_signed_qty(amount)?;
    let price = wire::exact_price(price)?;
    if qty.is_zero() || !price.is_positive() {
        return Err(TokenError::Malformed);
    }
    let taker_side = if negative { Side::Ask } else { Side::Bid };
    Ok(Trade {
        id,
        time_ms,
        price,
        qty,
        taker_side,
    })
}
