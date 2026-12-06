//! Test harness: drives a session with synthetic frames in the Bitfinex wire format.
#![allow(dead_code)]

use niscoa_feed::{BitfinexSession, Channel, Output, SessionConfig, Subscription};
use niscoa_types::MarketId;
use niscoa_types::md::{BookMeta, FeedState, MarketEvent};

pub const INFO: &str = r#"{"event":"info","version":2,"serverId":"00000000-0000-0000-0000-000000000000","platform":{"status":1}}"#;
pub const CONF_OK: &str = r#"{"event":"conf","status":"OK","flags":537100288}"#;
pub const CONF_FRAME: &str = r#"{"event":"conf","flags":537100288}"#;
pub const T0: u64 = 1_796_509_870_000;

pub fn market(text: &str) -> MarketId {
    text.parse().expect("test market id")
}

pub fn sub(market_text: &str, symbol: &str, channel: Channel) -> Subscription {
    Subscription {
        market: market(market_text),
        symbol: symbol.to_owned(),
        channel,
    }
}

/// A session plus a clock and the venue's per-connection sequence counter.
pub struct Venue {
    pub session: BitfinexSession,
    pub now: u64,
    pub seq: u64,
}

impl Venue {
    pub fn new(config: SessionConfig) -> Self {
        Self {
            session: BitfinexSession::new(config),
            now: T0,
            seq: 0,
        }
    }

    pub fn with_default() -> Self {
        Self::new(SessionConfig::default())
    }

    pub fn subscribe(&mut self, s: Subscription) -> Output {
        let mut out = Output::default();
        self.session.subscribe(s, self.now, &mut out).expect("subscribe");
        out
    }

    pub fn open(&mut self) -> Output {
        self.seq = 0;
        let mut out = Output::default();
        self.session.on_open(self.now, &mut out);
        out
    }

    /// `on_open`, `info` and the `conf` reply.
    pub fn connect(&mut self) -> Output {
        let mut out = self.open();
        merge(&mut out, self.text(INFO));
        merge(&mut out, self.text(CONF_OK));
        out
    }

    pub fn text(&mut self, frame: &str) -> Output {
        let mut out = Output::default();
        self.session.on_text(frame, self.now, &mut out);
        out
    }

    pub fn tick(&mut self, advance_ms: u64) -> Output {
        self.now += advance_ms;
        let mut out = Output::default();
        self.session.on_tick(self.now, &mut out);
        out
    }

    pub fn close(&mut self) -> Output {
        let mut out = Output::default();
        self.session.on_close(self.now, &mut out);
        out
    }

    /// The next sequence number and venue timestamp, as the venue would append them.
    pub fn next_seq(&mut self) -> (u64, u64) {
        self.seq += 1;
        (self.seq, self.now)
    }

    /// `[chan,<body>,SEQ,TS]`.
    pub fn data(&mut self, chan: u64, body: &str) -> Output {
        let (seq, ts) = self.next_seq();
        self.text(&format!("[{chan},{body},{seq},{ts}]"))
    }

    pub fn hb(&mut self, chan: u64) -> Output {
        let (seq, ts) = self.next_seq();
        self.text(&format!("[{chan},\"hb\",{seq},{ts}]"))
    }

    pub fn cs(&mut self, chan: u64, checksum: i32) -> Output {
        let (seq, ts) = self.next_seq();
        self.text(&format!("[{chan},\"cs\",{checksum},{seq},{ts}]"))
    }

    pub fn tagged(&mut self, chan: u64, tag: &str, payload: &str) -> Output {
        let (seq, ts) = self.next_seq();
        self.text(&format!("[{chan},\"{tag}\",{payload},{seq},{ts}]"))
    }

    pub fn subscribed_book(&mut self, chan: u64, symbol: &str) -> Output {
        self.text(&format!(
            r#"{{"event":"subscribed","channel":"book","chanId":{chan},"symbol":"{symbol}","prec":"R0","freq":"F0","len":"250","pair":"X"}}"#
        ))
    }

    pub fn subscribed(&mut self, channel: &str, chan: u64, symbol: &str) -> Output {
        self.text(&format!(
            r#"{{"event":"subscribed","channel":"{channel}","chanId":{chan},"symbol":"{symbol}","pair":"X"}}"#
        ))
    }

    pub fn subscribed_candles(&mut self, chan: u64, key: &str) -> Output {
        self.text(&format!(
            r#"{{"event":"subscribed","channel":"candles","chanId":{chan},"key":"{key}"}}"#
        ))
    }

    pub fn unsubscribed(&mut self, chan: u64) -> Output {
        self.text(&format!(
            r#"{{"event":"unsubscribed","status":"OK","chanId":{chan}}}"#
        ))
    }
}

pub fn merge(into: &mut Output, from: Output) {
    into.send.extend(from.send);
    into.events.extend(from.events);
}

pub fn statuses(out: &Output) -> Vec<(String, FeedState, Option<String>)> {
    out.events
        .iter()
        .filter_map(|e| match e {
            MarketEvent::Status {
                market,
                state,
                reason,
            } => Some((market.to_string(), *state, reason.clone())),
            _ => None,
        })
        .collect()
}

pub fn states(out: &Output) -> Vec<FeedState> {
    statuses(out).into_iter().map(|(_, s, _)| s).collect()
}

/// Short names of the events, for order checks.
pub fn kinds(out: &Output) -> Vec<&'static str> {
    out.events
        .iter()
        .map(|e| match e {
            MarketEvent::BookSnapshot { .. } => "book_snapshot",
            MarketEvent::BookBatch { .. } => "book_batch",
            MarketEvent::Trade { .. } => "trade",
            MarketEvent::TradeSnapshot { .. } => "trade_snapshot",
            MarketEvent::Ticker { .. } => "ticker",
            MarketEvent::Candle { .. } => "candle",
            MarketEvent::CandleSnapshot { .. } => "candle_snapshot",
            MarketEvent::Status { state, .. } => match state {
                FeedState::Connecting => "status:connecting",
                FeedState::Subscribing => "status:subscribing",
                FeedState::Live => "status:live",
                FeedState::Resyncing => "status:resyncing",
                FeedState::Stale => "status:stale",
                FeedState::Closed => "status:closed",
            },
        })
        .collect()
}

pub fn batch_metas(out: &Output) -> Vec<BookMeta> {
    out.events
        .iter()
        .filter_map(|e| match e {
            MarketEvent::BookBatch { meta, .. } => Some(*meta),
            _ => None,
        })
        .collect()
}

pub fn book_frame(chan_symbol: &str) -> String {
    format!(r#"{{"event":"subscribe","channel":"book","symbol":"{chan_symbol}","prec":"R0","len":"250"}}"#)
}

/// A book market `BTC-USD` on `tBTCUSD`, connected, subscribed on `chan` and past its snapshot.
pub fn live_book(chan: u64, snapshot: &str) -> Venue {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.connect();
    v.subscribed_book(chan, "tBTCUSD");
    v.data(chan, snapshot);
    v
}
