//! Trade and removal credits (fill rule 9), kept per side and price of one market.

use std::collections::BTreeMap;

use niscoa_types::{Amount, Price, Side};

use crate::money::{add_or_max, sub_or_zero};

/// A credit expires this long after it was last increased.
pub const CREDIT_TTL_MS: u64 = 500;

/// One credit and when it last grew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct Credit {
    qty: Amount,
    increased_ms: u64,
}

impl Credit {
    fn add(&mut self, qty: Amount, now_ms: u64) {
        if !qty.is_zero() {
            self.qty = add_or_max(self.qty, qty);
            self.increased_ms = now_ms;
        }
    }

    /// Takes up to `want` from the credit and returns what it took.
    fn take(&mut self, want: Amount) -> Amount {
        let taken = want.min(self.qty);
        self.qty = sub_or_zero(self.qty, taken);
        taken
    }

    fn expire(&mut self, now_ms: u64) {
        if now_ms.saturating_sub(self.increased_ms) >= CREDIT_TTL_MS {
            self.qty = Amount::ZERO;
        }
    }
}

/// The two credits of one side and price.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct PriceCredits {
    trade: Credit,
    removal: Credit,
}

impl PriceCredits {
    /// Rule 6 netting: a removal of `q` first uses up trade credit. Returns `r`, the part that leaves
    /// the queue, and adds it to the removal credit.
    pub(crate) fn net_removal(&mut self, q: Amount, now_ms: u64) -> Amount {
        let netted = self.trade.take(q);
        let rest = sub_or_zero(q, netted);
        self.removal.add(rest, now_ms);
        rest
    }

    /// Rule 7 netting: a trade of `t` first uses up removal credit. Returns `r`, the part that
    /// consumes the queue.
    pub(crate) fn net_trade(&mut self, t: Amount) -> Amount {
        let netted = self.removal.take(t);
        sub_or_zero(t, netted)
    }

    /// Rule 7: queue quantity a trade consumed.
    pub(crate) fn add_trade(&mut self, consumed: Amount, now_ms: u64) {
        self.trade.add(consumed, now_ms);
    }

    fn is_empty(&self) -> bool {
        self.trade.qty.is_zero() && self.removal.qty.is_zero()
    }
}

/// Every credit of one market.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Credits(BTreeMap<(Side, Price), PriceCredits>);

impl Credits {
    /// The credits of one side and price, created empty when absent.
    pub(crate) fn at(&mut self, side: Side, price: Price) -> &mut PriceCredits {
        self.0.entry((side, price)).or_default()
    }

    /// Drops every credit that was last increased `CREDIT_TTL_MS` or more before `now_ms`.
    pub(crate) fn expire(&mut self, now_ms: u64) {
        for credits in self.0.values_mut() {
            credits.trade.expire(now_ms);
            credits.removal.expire(now_ms);
        }
        self.0.retain(|_, credits| !credits.is_empty());
    }

    /// The trade credit of one side and price: venue quantity a trade consumed whose book change has
    /// not arrived yet.
    pub(crate) fn trade_at(&self, side: Side, price: Price) -> Amount {
        self.0
            .get(&(side, price))
            .map_or(Amount::ZERO, |credits| credits.trade.qty)
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}
