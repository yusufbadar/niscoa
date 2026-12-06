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
/// The most trades a snapshot may carry.
const SNAPSHOT_CAP: usize = 1024;

/// One trades channel. The memory of delivered ids outlives reconnects, so that a trade is sent as a
/// `Trade` at most once.
pub(crate) struct TradeStream {
    awaiting_snapshot: bool,
    early: Vec<Trade>,
    /// The ids in `early`, so that a held trade is found without a scan.
    early_ids: BTreeSet<u64>,
    seen: BTreeSet<u64>,
    seen_order: VecDeque<u64>,
}

impl Default for TradeStream {
    fn default() -> Self {
        Self {
            awaiting_snapshot: true,
            early: Vec::new(),
            early_ids: BTreeSet::new(),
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
        self.early_ids.clear();
    }

    pub(crate) fn awaiting_snapshot(&self) -> bool {
        self.awaiting_snapshot
    }

    /// Reads the snapshot. Returns the snapshot, oldest first, and the held `te` trades it did not
    /// contain. A snapshot of more than `SNAPSHOT_CAP` entries is malformed, and the stream goes on
    /// waiting for its snapshot.
    pub(crate) fn on_snapshot(&mut self, body: &RawValue) -> Result<(Vec<Trade>, Vec<Trade>), TokenError> {
        let items = wire::array(body).ok_or(TokenError::Malformed)?;
        let entries = if items.first().is_some_and(|f| !wire::is_array(f)) {
            vec![parse_trade_fields(&items)]
        } else {
            if items.len() > SNAPSHOT_CAP {
                return Err(TokenError::Malformed);
            }
            // Only arrays are read, so a junk element costs no parser error.
            items
                .into_iter()
                .map(|raw| {
                    if wire::is_array(raw) {
                        parse_trade(raw)
                    } else {
                        Err(TokenError::Malformed)
                    }
                })
                .collect()
        };
        let mut snapshot = Vec::with_capacity(entries.len());
        let mut ids = BTreeSet::new();
        // The venue sends newest first.
        for entry in entries.into_iter().rev() {
            match entry {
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
        self.early_ids.clear();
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
            if self.early.len() < EARLY_CAP && self.early_ids.insert(trade.id) {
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
    parse_trade_fields(&wire::array(raw).ok_or(TokenError::Malformed)?)
}

fn parse_trade_fields(fields: &[&RawValue]) -> Result<Trade, TokenError> {
    let [id, mts, amount, price, ..] = *fields else {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(text: String) -> Box<RawValue> {
        RawValue::from_string(text).unwrap()
    }

    #[test]
    fn early_trades_are_deduplicated_through_a_set() {
        let mut s = TradeStream::default();
        let cap = u64::try_from(EARLY_CAP).unwrap();
        for id in 0..cap {
            assert!(matches!(s.on_executed(&raw(format!("[{id},1,1,1]"))), Ok(None)));
        }
        assert_eq!((s.early.len(), s.early_ids.len()), (EARLY_CAP, EARLY_CAP));
        // A repeat and one more than the cap are both dropped.
        assert!(matches!(s.on_executed(&raw("[5,1,1,1]".to_owned())), Ok(None)));
        assert!(matches!(s.on_executed(&raw(format!("[{cap},1,1,1]"))), Ok(None)));
        assert_eq!((s.early.len(), s.early_ids.len()), (EARLY_CAP, EARLY_CAP));

        let (snapshot, later) = s.on_snapshot(&raw("[]".to_owned())).unwrap();
        assert!(snapshot.is_empty());
        assert_eq!(later.len(), EARLY_CAP);
        assert!(s.early.is_empty() && s.early_ids.is_empty());
        s.reset();
        assert!(matches!(s.on_executed(&raw("[1,1,1,1]".to_owned())), Ok(None)));
        assert_eq!((s.early.len(), s.early_ids.len()), (1, 1));
        s.reset();
        assert!(s.early.is_empty() && s.early_ids.is_empty());
    }
}
