//! Candles channel and four-hour aggregation from one-hour candles.

use std::collections::BTreeMap;

use niscoa_types::md::Candle;
use niscoa_types::{Amount, Timeframe};
use serde_json::value::RawValue;

use crate::wire;

const H4_MS: u64 = 14_400_000;
/// Source candles kept, and the most a snapshot may carry. The venue's snapshot holds about 240.
const STORE_CAP: usize = 1024;
/// The most candles an update frame may carry. The venue sends one or two (section 3.6, rule 17).
const UPDATE_CAP: usize = 16;

/// What one candle frame meant.
pub(crate) enum CandleUpdate {
    Snapshot,
    /// Source candles that changed or opened, in frame order.
    Changed(Vec<Candle>),
}

/// One candles channel in a timeframe Bitfinex publishes.
pub(crate) struct CandleStream {
    source: Timeframe,
    awaiting_snapshot: bool,
    /// Source candles by open time.
    store: BTreeMap<u64, Candle>,
    /// Start of the first four-hour bucket whose every hour is in view.
    h4_from: Option<u64>,
}

impl CandleStream {
    pub(crate) fn new(source: Timeframe) -> Self {
        Self {
            source,
            awaiting_snapshot: true,
            store: BTreeMap::new(),
            h4_from: None,
        }
    }

    pub(crate) fn source(&self) -> Timeframe {
        self.source
    }

    pub(crate) fn awaiting_snapshot(&self) -> bool {
        self.awaiting_snapshot
    }

    pub(crate) fn reset(&mut self) {
        self.awaiting_snapshot = true;
        self.store.clear();
        self.h4_from = None;
    }

    /// Reads a data frame. `None` when the body is not an array, or when it holds more candles than
    /// a frame may carry: more than `STORE_CAP` in a snapshot or `UPDATE_CAP` in an update. Nothing
    /// changes then, and a stream that waits for its snapshot goes on waiting.
    pub(crate) fn on_data(&mut self, body: &RawValue) -> Option<CandleUpdate> {
        let items = wire::array(body)?;
        let flat = items.first().is_some_and(|f| !wire::is_array(f));
        let cap = if self.awaiting_snapshot {
            STORE_CAP
        } else {
            UPDATE_CAP
        };
        let parsed: Vec<Candle> = if flat {
            parse_candle_fields(&items, self.source).into_iter().collect()
        } else {
            if items.len() > cap {
                return None;
            }
            // Only arrays are read, so a junk element costs no parser error.
            items
                .into_iter()
                .filter(|raw| wire::is_array(raw))
                .filter_map(|raw| parse_candle(raw, self.source))
                .collect()
        };
        if self.awaiting_snapshot {
            self.awaiting_snapshot = false;
            self.store = parsed.into_iter().map(|c| (c.open_time_ms, c)).collect();
            self.prune();
            self.h4_from = self
                .store
                .keys()
                .next()
                .and_then(|&oldest| first_complete_bucket(oldest));
            return Some(CandleUpdate::Snapshot);
        }
        for c in &parsed {
            self.store.insert(c.open_time_ms, *c);
        }
        self.prune();
        Some(CandleUpdate::Changed(parsed))
    }

    /// The history for one timeframe served by this stream, oldest first.
    pub(crate) fn snapshot_for(&self, timeframe: Timeframe) -> Vec<Candle> {
        if timeframe == self.source {
            return self.store.values().copied().collect();
        }
        let Some(from) = self.h4_from else {
            return Vec::new();
        };
        let mut buckets: Vec<u64> = self.store.range(from..).map(|(&t, _)| bucket_of(t)).collect();
        buckets.dedup();
        buckets.into_iter().filter_map(|b| self.aggregate(b)).collect()
    }

    /// The four-hour candle containing the source candle that opened at `open_time_ms`, or `None`
    /// when that bucket was not in view from its start.
    pub(crate) fn h4_for(&mut self, open_time_ms: u64) -> Option<Candle> {
        let bucket = bucket_of(open_time_ms);
        let from = *self.h4_from.get_or_insert(first_complete_bucket(open_time_ms)?);
        if bucket < from {
            return None;
        }
        self.aggregate(bucket)
    }

    fn aggregate(&self, bucket: u64) -> Option<Candle> {
        let end = bucket.checked_add(H4_MS)?;
        let mut hours = self.store.range(bucket..end).map(|(_, c)| c);
        let first = hours.next()?;
        let mut out = Candle {
            open_time_ms: bucket,
            timeframe: Timeframe::H4,
            ..*first
        };
        for c in hours {
            out.high = out.high.max(c.high);
            out.low = out.low.min(c.low);
            out.close = c.close;
            out.volume = out.volume.checked_add(c.volume).unwrap_or(Amount::MAX);
        }
        Some(out)
    }

    fn prune(&mut self) {
        let mut pruned = false;
        while self.store.len() > STORE_CAP {
            self.store.pop_first();
            pruned = true;
        }
        if pruned {
            let oldest_complete = self
                .store
                .keys()
                .next()
                .and_then(|&oldest| first_complete_bucket(oldest));
            self.h4_from = self.h4_from.max(oldest_complete);
        }
    }
}

fn bucket_of(open_time_ms: u64) -> u64 {
    open_time_ms - open_time_ms % H4_MS
}

/// The first bucket that starts at or after `open_time_ms`.
fn first_complete_bucket(open_time_ms: u64) -> Option<u64> {
    let bucket = bucket_of(open_time_ms);
    if bucket == open_time_ms {
        Some(bucket)
    } else {
        bucket.checked_add(H4_MS)
    }
}

/// `[MTS, OPEN, CLOSE, HIGH, LOW, VOLUME]`. `None` when the time or a price does not parse.
fn parse_candle(raw: &RawValue, timeframe: Timeframe) -> Option<Candle> {
    parse_candle_fields(&wire::array(raw)?, timeframe)
}

fn parse_candle_fields(fields: &[&RawValue], timeframe: Timeframe) -> Option<Candle> {
    let field = |i: usize| fields.get(i).copied();
    Some(Candle {
        open_time_ms: wire::time(field(0)?)?,
        timeframe,
        open: wire::exact_price(field(1)?).ok()?,
        close: wire::exact_price(field(2)?).ok()?,
        high: wire::exact_price(field(3)?).ok()?,
        low: wire::exact_price(field(4)?).ok()?,
        volume: wire::rounded_volume(field(5)).unwrap_or(Amount::ZERO),
    })
}
