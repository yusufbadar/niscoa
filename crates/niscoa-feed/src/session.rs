//! The session state machine: connection, subscriptions, routing and market states.

use core::fmt;
use std::collections::BTreeMap;
use std::sync::Arc;

use niscoa_types::md::{BookMeta, FeedState, MarketEvent};
use niscoa_types::{MarketId, Timeframe};
use serde_json::value::RawValue;

use crate::book::{BookStream, BookUpdate};
use crate::candles::{CandleStream, CandleUpdate};
use crate::config::{Channel, FeedError, Output, SessionConfig, Subscription, is_valid_symbol};
use crate::ticker::parse_ticker;
use crate::trades::TradeStream;
use crate::wire::{self, Body, DataFrame, Event, Frame, TokenError};
use crate::{MAX_FRAME_BYTES, MAX_SUBSCRIPTIONS};

/// The backoff returns to its minimum after this long with every book `Live`.
const STABLE_MS: u64 = 60_000;

/// The smallest `ping_ms` and `stall_ms` the session uses.
const MIN_INTERVAL_MS: u64 = 1_000;

const INFO_RECONNECT: u64 = 20_051;
const INFO_MAINTENANCE_START: u64 = 20_060;
const INFO_MAINTENANCE_END: u64 = 20_061;
const ERROR_SUBSCRIBE_DUP: u64 = 10_301;

const REASON_UNSUPPORTED: &str = "unsupported_precision";
const REASON_CHECKSUM: &str = "checksum_mismatch";
const REASON_GAP: &str = "sequence_gap";
const REASON_MALFORMED: &str = "malformed_frame";
const REASON_VENUE_UNSUBSCRIBED: &str = "venue_unsubscribed";

/// What one wire channel carries. Candles name the timeframe requested from the venue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Book,
    Trades,
    Ticker,
    Candles(Timeframe),
}

impl Kind {
    fn of(channel: Channel) -> Option<Self> {
        Some(match channel {
            Channel::Book => Self::Book,
            Channel::Trades => Self::Trades,
            Channel::Ticker => Self::Ticker,
            Channel::Candles(tf) => {
                let (source, _) = tf.bitfinex_source();
                source.bitfinex_key()?;
                Self::Candles(source)
            }
        })
    }
}

/// One wire channel. `Candles(H1)` and `Candles(H4)` of one market share a key. The symbol is
/// shared so that routing a frame does not copy it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    symbol: Arc<str>,
    kind: Kind,
}

impl Key {
    fn of(sub: &Subscription) -> Option<Self> {
        Some(Self {
            symbol: Arc::from(sub.symbol.as_str()),
            kind: Kind::of(sub.channel)?,
        })
    }

    /// Whether `sub` needs this channel.
    fn serves(&self, sub: &Subscription) -> bool {
        *self.symbol == *sub.symbol && Kind::of(sub.channel) == Some(self.kind)
    }

    fn candle_key(&self) -> Option<String> {
        match self.kind {
            Kind::Candles(tf) => tf.bitfinex_key().map(|k| format!("trade:{k}:{}", self.symbol)),
            _ => None,
        }
    }
}

/// Where a wire channel stands with the venue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wire {
    /// Not requested on this connection.
    Idle,
    /// Subscribe sent, no reply yet.
    Requested,
    Active(u64),
    /// Unsubscribe sent for this channel id, no reply yet.
    Unsubscribing(u64),
}

enum Data {
    Book(BookStream),
    Trades(TradeStream),
    Ticker,
    Candles(CandleStream),
}

impl Data {
    fn new(kind: Kind) -> Self {
        match kind {
            Kind::Book => Self::Book(BookStream::default()),
            Kind::Trades => Self::Trades(TradeStream::default()),
            Kind::Ticker => Self::Ticker,
            Kind::Candles(tf) => Self::Candles(CandleStream::new(tf)),
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Book(b) => b.reset(),
            Self::Trades(t) => t.reset(),
            Self::Ticker => {}
            Self::Candles(c) => c.reset(),
        }
    }
}

struct Stream {
    market: MarketId,
    wire: Wire,
    data: Data,
    /// Book resubscribes in a row, of any cause, with no matching checksum between them.
    resyncs: u32,
    /// After a resync in a row: no subscribe frame before this time.
    hold_until_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// No socket.
    Closed,
    AwaitInfo,
    AwaitConf,
    Ready,
}

#[derive(Default)]
struct MarketEntry {
    /// The state last reported.
    state: Option<FeedState>,
    /// A non-book stream delivered data since the market was last (re)subscribed.
    got_data: bool,
}

/// One Bitfinex connection: handshake, subscriptions and one raw-book mirror per book channel.
///
/// See `docs/ARCHITECTURE.md` section 3.6 for the protocol rules it follows.
///
/// Every call takes the caller's time in milliseconds, which must not decrease: a monotonic clock
/// anchored to the wall clock, as the native runner uses, or `performance.timeOrigin +
/// performance.now()` in a browser. If it does step back, the ping and stall checks pause until it
/// catches up, and a resubscribe held after repeated resyncs waits at most `backoff_max_ms`.
pub struct BitfinexSession {
    config: SessionConfig,
    book_len: u16,
    backoff_min_ms: u64,
    backoff_max_ms: u64,
    subs: Vec<Subscription>,
    streams: BTreeMap<Key, Stream>,
    routes: BTreeMap<u64, Key>,
    markets: BTreeMap<MarketId, MarketEntry>,
    phase: Phase,
    /// A sequence gap or a stall: nothing more is read from this connection.
    suspect: bool,
    maintenance: bool,
    last_seq: Option<u64>,
    last_recv_ms: u64,
    last_send_ms: u64,
    next_cid: u64,
    reconnect: Option<u64>,
    backoff_ms: u64,
    stable_since_ms: Option<u64>,
}

impl fmt::Debug for BitfinexSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BitfinexSession")
            .field("config", &self.config)
            .field("phase", &self.phase)
            .field("subscriptions", &self.subs.len())
            .field("reconnect", &self.reconnect)
            .finish_non_exhaustive()
    }
}

impl BitfinexSession {
    /// A session with no subscriptions and no connection.
    #[must_use]
    pub fn new(config: SessionConfig) -> Self {
        let config = SessionConfig {
            ping_ms: config.ping_ms.max(MIN_INTERVAL_MS),
            stall_ms: config.stall_ms.max(MIN_INTERVAL_MS),
            backoff_min_ms: config.backoff_min_ms.max(1),
            ..config
        };
        let backoff_min_ms = config.backoff_min_ms;
        Self {
            config,
            book_len: config.normalized_book_len(),
            backoff_min_ms,
            backoff_max_ms: config.backoff_max_ms.max(backoff_min_ms),
            subs: Vec::new(),
            streams: BTreeMap::new(),
            routes: BTreeMap::new(),
            markets: BTreeMap::new(),
            phase: Phase::Closed,
            suspect: false,
            maintenance: false,
            last_seq: None,
            last_recv_ms: 0,
            last_send_ms: 0,
            next_cid: 1,
            reconnect: None,
            backoff_ms: backoff_min_ms,
            stable_since_ms: None,
        }
    }

    /// Adds a stream. The subscribe frame goes out at once when the handshake is done, otherwise when
    /// it completes.
    ///
    /// # Errors
    ///
    /// [`FeedError::InvalidSymbol`], [`FeedError::AlreadySubscribed`] or
    /// [`FeedError::SubscriptionLimit`]. Nothing is sent and nothing changes then.
    pub fn subscribe(&mut self, sub: Subscription, now_ms: u64, out: &mut Output) -> Result<(), FeedError> {
        if !is_valid_symbol(&sub.symbol) {
            return Err(FeedError::InvalidSymbol);
        }
        let key = Key::of(&sub).ok_or(FeedError::InvalidSymbol)?;
        if self
            .subs
            .iter()
            .any(|s| s.market == sub.market && s.channel == sub.channel)
        {
            return Err(FeedError::AlreadySubscribed);
        }
        if self.streams.get(&key).is_some_and(|s| s.market != sub.market) && self.wanted(&key) {
            return Err(FeedError::AlreadySubscribed);
        }
        if self.subs.len() >= MAX_SUBSCRIPTIONS {
            return Err(FeedError::SubscriptionLimit);
        }

        let market = sub.market.clone();
        let channel = sub.channel;
        let market_was_active = self.has_subs(&market);
        self.subs.push(sub);

        match self.streams.get_mut(&key) {
            None => {
                let data = Data::new(key.kind);
                self.streams.insert(
                    key.clone(),
                    Stream {
                        market: market.clone(),
                        wire: Wire::Idle,
                        data,
                        resyncs: 0,
                        hold_until_ms: None,
                    },
                );
                self.request_subscribe(&key, now_ms, out);
            }
            Some(stream) => {
                if stream.market != market {
                    // A dying channel of another market is taken over.
                    stream.market = market.clone();
                    stream.data.reset();
                }
                match (stream.wire, &stream.data, channel) {
                    (Wire::Idle, _, _) => self.request_subscribe(&key, now_ms, out),
                    (Wire::Active(_), Data::Candles(c), Channel::Candles(tf)) if !c.awaiting_snapshot() => {
                        let candles = c.snapshot_for(tf);
                        out.events.push(MarketEvent::CandleSnapshot {
                            market: market.clone(),
                            timeframe: tf,
                            candles,
                        });
                    }
                    // A pending reply brings a fresh snapshot.
                    _ => {}
                }
            }
        }

        let ready = self.phase == Phase::Ready;
        if !market_was_active {
            self.markets.entry(market.clone()).or_default().got_data = false;
            let state = if ready {
                FeedState::Subscribing
            } else {
                FeedState::Connecting
            };
            self.set_state(&market, state, None, out);
        } else if channel == Channel::Book && ready {
            self.set_state(&market, FeedState::Subscribing, None, out);
        }
        Ok(())
    }

    /// Removes a stream. A market left with no stream is reported `Closed`.
    ///
    /// # Errors
    ///
    /// [`FeedError::NotSubscribed`] when the market does not have the channel.
    pub fn unsubscribe(
        &mut self,
        market: &MarketId,
        channel: Channel,
        now_ms: u64,
        out: &mut Output,
    ) -> Result<(), FeedError> {
        let index = self
            .subs
            .iter()
            .position(|s| &s.market == market && s.channel == channel)
            .ok_or(FeedError::NotSubscribed)?;
        let sub = self.subs.remove(index);
        if let Some(key) = Key::of(&sub)
            && !self.wanted(&key)
        {
            self.release(&key, now_ms, out);
        }
        self.after_stream_removed(market, channel == Channel::Book, "unsubscribed", out);
        Ok(())
    }

    /// The number of subscriptions held.
    #[must_use]
    pub fn subscription_count(&self) -> usize {
        self.subs.len()
    }

    /// The socket is open. The session waits for the venue's `info` event.
    pub fn on_open(&mut self, now_ms: u64, out: &mut Output) {
        // Without an on_close first, the old socket's streams end here.
        for market in self.active_markets() {
            self.set_state(&market, FeedState::Connecting, Some("reconnecting"), out);
        }
        self.drop_connection();
        self.phase = Phase::AwaitInfo;
        self.reconnect = None;
        self.last_recv_ms = now_ms;
        self.last_send_ms = now_ms;
    }

    /// One text frame from the socket.
    pub fn on_text(&mut self, frame: &str, now_ms: u64, out: &mut Output) {
        if self.phase == Phase::Closed {
            return;
        }
        self.last_recv_ms = now_ms;
        // A frame over the cap is dropped unread, like any frame that does not parse. A data frame
        // among them leaves a hole in the sequence numbers, which the next frame reveals.
        let frame = if frame.len() > MAX_FRAME_BYTES {
            None
        } else {
            wire::parse_frame(frame)
        };
        match frame {
            Some(Frame::Event(event)) => self.on_event(event, now_ms, out),
            Some(Frame::Data(data)) => self.on_data(&data, now_ms, out),
            None => {}
        }
        self.update_stability(now_ms);
    }

    /// The socket closed or failed, or a connection attempt failed before `on_open`. Every market
    /// goes to `Connecting` and a reconnect is due.
    pub fn on_close(&mut self, now_ms: u64, out: &mut Output) {
        let _ = now_ms;
        // Closed with a delay already given: the attempt that followed it failed.
        let failed_attempt = self.phase == Phase::Closed && self.reconnect.is_some();
        self.drop_connection();
        self.phase = Phase::Closed;
        for market in self.active_markets() {
            self.set_state(&market, FeedState::Connecting, Some("disconnected"), out);
        }
        if failed_attempt {
            self.reconnect = None;
        }
        self.request_reconnect();
    }

    /// Time passes: pings and the stall check. Call at least once per second.
    pub fn on_tick(&mut self, now_ms: u64, out: &mut Output) {
        if self.phase != Phase::Closed && !self.suspect {
            if now_ms.saturating_sub(self.last_recv_ms) >= self.config.stall_ms {
                self.suspect = true;
                for market in self.active_markets() {
                    self.set_state(&market, FeedState::Stale, Some("stalled"), out);
                }
                self.request_reconnect();
            } else {
                self.subscribe_due(now_ms, out);
                if now_ms.saturating_sub(self.last_send_ms) >= self.config.ping_ms {
                    let cid = self.next_cid;
                    self.next_cid = self.next_cid.saturating_add(1);
                    self.send(wire::ping_frame(cid), now_ms, out);
                }
            }
        }
        self.update_stability(now_ms);
    }

    /// `Some(d)`: close the socket and open a new one after `d` milliseconds. `None` again after
    /// `on_open`.
    #[must_use]
    pub fn reconnect_delay_ms(&self) -> Option<u64> {
        self.reconnect
    }

    /// The state of a market, or `None` for a market the session never held.
    #[must_use]
    pub fn state(&self, market: &MarketId) -> Option<FeedState> {
        self.markets.get(market).and_then(|m| m.state)
    }

    // ---- connection ---------------------------------------------------------------------------

    /// Forgets everything tied to the current socket. Streams start again with their snapshots.
    fn drop_connection(&mut self) {
        let subs = &self.subs;
        self.streams.retain(|key, _| subs.iter().any(|s| key.serves(s)));
        for stream in self.streams.values_mut() {
            stream.wire = Wire::Idle;
            stream.data.reset();
        }
        self.routes.clear();
        self.suspect = false;
        self.maintenance = false;
        self.last_seq = None;
        self.stable_since_ms = None;
    }

    fn request_reconnect(&mut self) {
        if self.reconnect.is_none() {
            self.reconnect = Some(self.backoff_ms);
            self.backoff_ms = self
                .backoff_ms
                .saturating_mul(2)
                .clamp(self.backoff_min_ms, self.backoff_max_ms);
        }
    }

    fn update_stability(&mut self, now_ms: u64) {
        let stable = self.phase == Phase::Ready
            && !self.suspect
            && !self.maintenance
            && self.reconnect.is_none()
            && self
                .subs
                .iter()
                .filter(|s| s.channel == Channel::Book)
                .all(|s| self.state(&s.market) == Some(FeedState::Live));
        if !stable {
            self.stable_since_ms = None;
            return;
        }
        let since = *self.stable_since_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) >= STABLE_MS {
            self.backoff_ms = self.backoff_min_ms;
        }
    }

    fn send(&mut self, frame: String, now_ms: u64, out: &mut Output) {
        self.last_send_ms = now_ms;
        out.send.push(frame);
    }

    // ---- events -------------------------------------------------------------------------------

    fn on_event(&mut self, event: Event, now_ms: u64, out: &mut Output) {
        match event {
            // Before the handshake is done nothing from the venue is acted on but the handshake.
            Event::Info { code: Some(_), .. } if self.phase != Phase::Ready => {}
            Event::Info { code: Some(code), .. } => match code {
                INFO_RECONNECT => self.request_reconnect(),
                INFO_MAINTENANCE_START => {
                    self.maintenance = true;
                    for market in self.active_markets() {
                        self.set_state(&market, FeedState::Stale, Some("maintenance"), out);
                    }
                }
                INFO_MAINTENANCE_END => {
                    self.maintenance = false;
                    self.resubscribe_all(now_ms, out);
                }
                _ => {}
            },
            Event::Info {
                version,
                platform_status,
                code: None,
            } => {
                if self.phase == Phase::AwaitInfo {
                    if version == Some(2) && platform_status == Some(1) {
                        self.phase = Phase::AwaitConf;
                        self.send(wire::conf_frame(), now_ms, out);
                    } else {
                        self.request_reconnect();
                    }
                }
            }
            Event::Conf { ok } => {
                if self.phase == Phase::AwaitConf {
                    if ok {
                        self.phase = Phase::Ready;
                        self.subscribe_all(now_ms, out);
                    } else {
                        self.request_reconnect();
                    }
                }
            }
            Event::Subscribed {
                channel,
                chan_id,
                symbol,
                key,
            } => {
                self.on_subscribed(&channel, chan_id, symbol.as_deref(), key.as_deref(), now_ms, out);
            }
            Event::Unsubscribed { chan_id } => self.on_unsubscribed(chan_id, now_ms, out),
            Event::Error {
                channel,
                symbol,
                key,
                chan_id,
                code,
            } => match (channel, chan_id) {
                // A failed unsubscribe: the channel is gone either way.
                (None, Some(chan_id)) => self.on_unsubscribed(chan_id, now_ms, out),
                (Some(channel), _) if code != Some(ERROR_SUBSCRIBE_DUP) => {
                    let found = self.find_requested(&channel, symbol.as_deref(), key.as_deref());
                    if let Some(found) = found {
                        self.fail_stream(&found, code, out);
                    }
                }
                _ => {}
            },
            Event::Other => {}
        }
    }

    fn subscribe_all(&mut self, now_ms: u64, out: &mut Output) {
        let mut keys: Vec<Key> = Vec::new();
        for key in self.subs.iter().filter_map(Key::of) {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        for key in &keys {
            self.request_subscribe(key, now_ms, out);
        }
        for market in self.active_markets() {
            self.markets.entry(market.clone()).or_default().got_data = false;
            self.set_state(&market, FeedState::Subscribing, None, out);
        }
    }

    fn resubscribe_all(&mut self, now_ms: u64, out: &mut Output) {
        let keys: Vec<Key> = self.streams.keys().cloned().collect();
        for key in &keys {
            self.count_book_resync(key, now_ms);
            self.resubscribe(key, now_ms, out);
        }
        for market in self.active_markets() {
            self.markets.entry(market.clone()).or_default().got_data = false;
            self.set_state(&market, FeedState::Subscribing, None, out);
        }
    }

    /// Sends the subscribe frame for an idle channel once the handshake is done.
    fn request_subscribe(&mut self, key: &Key, now_ms: u64, out: &mut Output) {
        if self.phase != Phase::Ready {
            return;
        }
        let Some(stream) = self.streams.get_mut(key) else {
            return;
        };
        if stream.wire != Wire::Idle {
            return;
        }
        if stream
            .hold_until_ms
            .is_some_and(|until| !hold_over(until, now_ms, self.backoff_max_ms))
        {
            // on_tick sends it when the time comes.
            return;
        }
        stream.hold_until_ms = None;
        stream.wire = Wire::Requested;
        let frame = match key.kind {
            Kind::Book => wire::book_subscribe_frame(&key.symbol, self.book_len),
            Kind::Trades => wire::channel_subscribe_frame("trades", &key.symbol),
            Kind::Ticker => wire::channel_subscribe_frame("ticker", &key.symbol),
            Kind::Candles(_) => match key.candle_key() {
                Some(k) => wire::candles_subscribe_frame(&k),
                None => return,
            },
        };
        self.send(frame, now_ms, out);
    }

    /// Unsubscribes an active channel and subscribes it again when the venue confirms.
    fn resubscribe(&mut self, key: &Key, now_ms: u64, out: &mut Output) {
        let Some(stream) = self.streams.get_mut(key) else {
            return;
        };
        stream.data.reset();
        match stream.wire {
            Wire::Active(chan_id) => {
                stream.wire = Wire::Unsubscribing(chan_id);
                self.routes.remove(&chan_id);
                self.send(wire::unsubscribe_frame(chan_id), now_ms, out);
            }
            Wire::Idle => self.request_subscribe(key, now_ms, out),
            Wire::Requested | Wire::Unsubscribing(_) => {}
        }
    }

    /// Lets go of a channel no subscription needs.
    fn release(&mut self, key: &Key, now_ms: u64, out: &mut Output) {
        let Some(stream) = self.streams.get_mut(key) else {
            return;
        };
        match stream.wire {
            Wire::Idle => {
                self.streams.remove(key);
            }
            Wire::Active(chan_id) => {
                stream.wire = Wire::Unsubscribing(chan_id);
                self.routes.remove(&chan_id);
                self.send(wire::unsubscribe_frame(chan_id), now_ms, out);
            }
            // The reply decides.
            Wire::Requested | Wire::Unsubscribing(_) => {}
        }
    }

    fn on_subscribed(
        &mut self,
        channel: &str,
        chan_id: u64,
        symbol: Option<&str>,
        candle_key: Option<&str>,
        now_ms: u64,
        out: &mut Output,
    ) {
        let Some(key) = self.find_requested(channel, symbol, candle_key) else {
            return;
        };
        if self.chan_id_in_use(chan_id) {
            // The venue gives each channel of a connection its own id. A reply that reuses one
            // would take over another stream's frames, so it is refused and the connection, which
            // can no longer be trusted to route, is replaced.
            self.request_reconnect();
            return;
        }
        let wanted = self.wanted(&key);
        let Some(stream) = self.streams.get_mut(&key) else {
            return;
        };
        if wanted {
            stream.wire = Wire::Active(chan_id);
            stream.data.reset();
            self.routes.insert(chan_id, key);
        } else {
            stream.wire = Wire::Unsubscribing(chan_id);
            self.send(wire::unsubscribe_frame(chan_id), now_ms, out);
        }
    }

    fn on_unsubscribed(&mut self, chan_id: u64, now_ms: u64, out: &mut Output) {
        let Some((key, wire)) = self
            .streams
            .iter()
            .find(|(_, s)| matches!(s.wire, Wire::Active(id) | Wire::Unsubscribing(id) if id == chan_id))
            .map(|(k, s)| (k.clone(), s.wire))
        else {
            return;
        };
        if matches!(wire, Wire::Active(_)) {
            self.on_venue_unsubscribed(&key, chan_id, now_ms, out);
            return;
        }
        if self.wanted(&key) {
            if let Some(stream) = self.streams.get_mut(&key) {
                stream.wire = Wire::Idle;
            }
            self.request_subscribe(&key, now_ms, out);
        } else {
            self.streams.remove(&key);
        }
    }

    /// The venue ended a channel nobody asked to end: subscribe it again.
    fn on_venue_unsubscribed(&mut self, key: &Key, chan_id: u64, now_ms: u64, out: &mut Output) {
        self.routes.remove(&chan_id);
        let Some(stream) = self.streams.get_mut(key) else {
            return;
        };
        stream.wire = Wire::Idle;
        stream.data.reset();
        let market = stream.market.clone();
        if key.kind == Kind::Book {
            self.set_state(
                &market,
                FeedState::Resyncing,
                Some(REASON_VENUE_UNSUBSCRIBED),
                out,
            );
            self.count_book_resync(key, now_ms);
        } else if !self.has_book(&market) {
            self.markets.entry(market.clone()).or_default().got_data = false;
            self.set_state(
                &market,
                FeedState::Subscribing,
                Some(REASON_VENUE_UNSUBSCRIBED),
                out,
            );
        }
        self.request_subscribe(key, now_ms, out);
    }

    /// The requested channel a `subscribed` or `error` reply answers.
    fn find_requested(&self, channel: &str, symbol: Option<&str>, candle_key: Option<&str>) -> Option<Key> {
        self.streams
            .iter()
            .filter(|(_, s)| s.wire == Wire::Requested)
            .map(|(k, _)| k)
            .find(|k| match k.kind {
                Kind::Book => channel == "book" && symbol == Some(&*k.symbol),
                Kind::Trades => channel == "trades" && symbol == Some(&*k.symbol),
                Kind::Ticker => channel == "ticker" && symbol == Some(&*k.symbol),
                Kind::Candles(_) => {
                    channel == "candles" && candle_key.is_some() && candle_key == k.candle_key().as_deref()
                }
            })
            .cloned()
    }

    /// The venue refused a subscription: drop it and the subscriptions that relied on it.
    fn fail_stream(&mut self, key: &Key, code: Option<u64>, out: &mut Output) {
        let Some(stream) = self.streams.remove(key) else {
            return;
        };
        let had_book = key.kind == Kind::Book;
        self.subs.retain(|s| !key.serves(s));
        let reason = match code {
            Some(code) => format!("subscribe_failed {code}"),
            None => "subscribe_failed".to_owned(),
        };
        self.after_stream_removed(&stream.market, had_book, &reason, out);
    }

    /// Market state after one of its streams ended.
    fn after_stream_removed(&mut self, market: &MarketId, was_book: bool, reason: &str, out: &mut Output) {
        if !self.has_subs(market) {
            self.set_state(market, FeedState::Closed, Some(reason), out);
            return;
        }
        if was_book && !self.has_book(market) {
            // The state now describes the other streams, which are never Resyncing.
            let current = self.state(market);
            if matches!(current, Some(FeedState::Subscribing | FeedState::Resyncing)) {
                let got_data = self.markets.get(market).is_some_and(|m| m.got_data);
                let state = if got_data {
                    FeedState::Live
                } else {
                    FeedState::Subscribing
                };
                self.set_state(market, state, None, out);
            }
        }
    }

    /// Ends every stream of a market and reports it `Closed`.
    fn close_market(&mut self, market: &MarketId, reason: &str, now_ms: u64, out: &mut Output) {
        self.subs.retain(|s| &s.market != market);
        let keys: Vec<Key> = self
            .streams
            .iter()
            .filter(|(_, s)| &s.market == market)
            .map(|(k, _)| k.clone())
            .collect();
        for key in &keys {
            self.release(key, now_ms, out);
        }
        self.set_state(market, FeedState::Closed, Some(reason), out);
    }

    // ---- data ---------------------------------------------------------------------------------

    fn on_data(&mut self, frame: &DataFrame<'_>, now_ms: u64, out: &mut Output) {
        if self.suspect {
            return;
        }
        match frame.seq {
            Some(seq) => {
                if self.last_seq.is_some_and(|last| last.checked_add(1) != Some(seq)) {
                    self.on_sequence_gap(out);
                    return;
                }
                self.last_seq = Some(seq);
            }
            // With SEQ_ALL every frame after the handshake carries a number. A missing or unreadable
            // one could hide a lost frame.
            None if self.phase == Phase::Ready => {
                self.on_sequence_gap(out);
                return;
            }
            None => {}
        }
        if self.phase != Phase::Ready || self.maintenance {
            return;
        }
        let Some(key) = self.routes.get(&frame.chan_id).cloned() else {
            return;
        };
        match (key.kind, &frame.body) {
            (Kind::Book, Body::Data(body)) => self.on_book_data(&key, body, frame, now_ms, out),
            (Kind::Book, Body::Checksum(token)) => self.on_book_checksum(&key, token, now_ms, out),
            (Kind::Trades, Body::Data(body)) => self.on_trades_data(&key, body, now_ms, out),
            (Kind::Trades, Body::TradeExecuted(payload)) => {
                self.on_trade_executed(&key, payload, now_ms, out)
            }
            (Kind::Ticker, Body::Data(body)) => self.on_ticker(&key, body, out),
            (Kind::Candles(_), Body::Data(body)) => self.on_candles(&key, body, out),
            _ => {}
        }
    }

    fn on_sequence_gap(&mut self, out: &mut Output) {
        self.suspect = true;
        for market in self.active_markets() {
            if self.has_book(&market) {
                self.set_state(&market, FeedState::Resyncing, Some(REASON_GAP), out);
            } else {
                self.set_state(&market, FeedState::Stale, Some(REASON_GAP), out);
            }
        }
        self.request_reconnect();
    }

    fn on_book_data(
        &mut self,
        key: &Key,
        body: &RawValue,
        frame: &DataFrame<'_>,
        now_ms: u64,
        out: &mut Output,
    ) {
        let book_len = self.book_len;
        let Some(Stream {
            market,
            data: Data::Book(book),
            ..
        }) = self.streams.get_mut(key)
        else {
            return;
        };
        let market = market.clone();
        let mut meta = BookMeta {
            seq: frame.seq,
            venue_time_ms: frame.ts,
            recv_time_ms: Some(now_ms),
            verified: None,
        };
        match book.on_data(body) {
            Ok(BookUpdate::Snapshot(orders)) => {
                meta.verified = Some(false);
                let depth = Some(u32::from(book_len));
                out.events.push(MarketEvent::BookSnapshot {
                    market: market.clone(),
                    meta,
                    depth,
                    orders,
                });
                self.set_state(&market, FeedState::Live, None, out);
            }
            Ok(BookUpdate::Batch(deltas)) => {
                meta.verified = Some(book.verified());
                out.events.push(MarketEvent::BookBatch { market, meta, deltas });
            }
            Err(TokenError::Unsupported) => self.close_market(&market, REASON_UNSUPPORTED, now_ms, out),
            Err(TokenError::Malformed) => self.resync_book(key, &market, REASON_MALFORMED, now_ms, out),
        }
    }

    fn on_book_checksum(&mut self, key: &Key, token: &RawValue, now_ms: u64, out: &mut Output) {
        let Some(Stream {
            market,
            data: Data::Book(book),
            resyncs,
            ..
        }) = self.streams.get_mut(key)
        else {
            return;
        };
        match book.on_checksum(token) {
            Some(true) => *resyncs = 0,
            Some(false) => {
                let market = market.clone();
                self.resync_book(key, &market, REASON_CHECKSUM, now_ms, out);
            }
            None => {}
        }
    }

    /// Resubscribes a book after a checksum mismatch or a malformed update.
    fn resync_book(&mut self, key: &Key, market: &MarketId, reason: &str, now_ms: u64, out: &mut Output) {
        self.set_state(market, FeedState::Resyncing, Some(reason), out);
        self.count_book_resync(key, now_ms);
        self.resubscribe(key, now_ms, out);
    }

    /// Counts one more book resubscribe in a row, whatever caused it: a checksum mismatch, a
    /// malformed update, the venue ending the channel, or info 20061. The first in a row goes out at
    /// once. Each later one waits for a delay that starts at `backoff_min_ms` and doubles up to
    /// `backoff_max_ms`, so a book is never resubscribed at the venue's round-trip speed. A matching
    /// checksum ends the run. Other channels carry no checksum and are not held.
    fn count_book_resync(&mut self, key: &Key, now_ms: u64) {
        if key.kind != Kind::Book {
            return;
        }
        let (min, max) = (self.backoff_min_ms, self.backoff_max_ms);
        if let Some(stream) = self.streams.get_mut(key) {
            stream.resyncs = stream.resyncs.saturating_add(1);
            stream.hold_until_ms =
                resync_delay_ms(stream.resyncs, min, max).map(|d| now_ms.saturating_add(d));
        }
    }

    /// Sends the subscribe frames whose hold has ended.
    fn subscribe_due(&mut self, now_ms: u64, out: &mut Output) {
        let due: Vec<Key> = self
            .streams
            .iter()
            .filter(|(_, s)| {
                s.wire == Wire::Idle
                    && s.hold_until_ms
                        .is_some_and(|until| hold_over(until, now_ms, self.backoff_max_ms))
            })
            .map(|(k, _)| k.clone())
            .collect();
        for key in &due {
            if self.wanted(key) {
                self.request_subscribe(key, now_ms, out);
            }
        }
    }

    /// Whether a channel id belongs to a stream of this connection, routed or being unsubscribed.
    fn chan_id_in_use(&self, chan_id: u64) -> bool {
        self.routes.contains_key(&chan_id)
            || self
                .streams
                .values()
                .any(|s| matches!(s.wire, Wire::Active(id) | Wire::Unsubscribing(id) if id == chan_id))
    }

    fn on_trades_data(&mut self, key: &Key, body: &RawValue, now_ms: u64, out: &mut Output) {
        let Some(Stream {
            market,
            data: Data::Trades(trades),
            ..
        }) = self.streams.get_mut(key)
        else {
            return;
        };
        if !trades.awaiting_snapshot() {
            return;
        }
        let market = market.clone();
        match trades.on_snapshot(body) {
            Ok((snapshot, later)) => {
                out.events.push(MarketEvent::TradeSnapshot {
                    market: market.clone(),
                    trades: snapshot,
                });
                self.got_data(&market, out);
                for trade in later {
                    out.events.push(MarketEvent::Trade {
                        market: market.clone(),
                        trade,
                    });
                }
            }
            Err(TokenError::Unsupported) => self.close_market(&market, REASON_UNSUPPORTED, now_ms, out),
            Err(TokenError::Malformed) => {}
        }
    }

    fn on_trade_executed(&mut self, key: &Key, payload: &RawValue, now_ms: u64, out: &mut Output) {
        let Some(Stream {
            market,
            data: Data::Trades(trades),
            ..
        }) = self.streams.get_mut(key)
        else {
            return;
        };
        let market = market.clone();
        match trades.on_executed(payload) {
            Ok(Some(trade)) => {
                out.events.push(MarketEvent::Trade {
                    market: market.clone(),
                    trade,
                });
                self.got_data(&market, out);
            }
            Ok(None) => {}
            Err(_) => self.close_market(&market, REASON_UNSUPPORTED, now_ms, out),
        }
    }

    fn on_ticker(&mut self, key: &Key, body: &RawValue, out: &mut Output) {
        let Some(stream) = self.streams.get(key) else {
            return;
        };
        let market = stream.market.clone();
        if let Some(ticker) = parse_ticker(body) {
            out.events.push(MarketEvent::Ticker {
                market: market.clone(),
                ticker,
            });
            self.got_data(&market, out);
        }
    }

    fn on_candles(&mut self, key: &Key, body: &RawValue, out: &mut Output) {
        let timeframes = self.candle_consumers(key);
        let Some(Stream {
            market,
            data: Data::Candles(candles),
            ..
        }) = self.streams.get_mut(key)
        else {
            return;
        };
        let market = market.clone();
        let source = candles.source();
        match candles.on_data(body) {
            None => return,
            Some(CandleUpdate::Snapshot) => {
                for &timeframe in &timeframes {
                    let list = candles.snapshot_for(timeframe);
                    out.events.push(MarketEvent::CandleSnapshot {
                        market: market.clone(),
                        timeframe,
                        candles: list,
                    });
                }
            }
            Some(CandleUpdate::Changed(changed)) => {
                for candle in changed {
                    for &timeframe in &timeframes {
                        let event = if timeframe == source {
                            Some(candle)
                        } else if timeframe == Timeframe::H4 {
                            candles.h4_for(candle.open_time_ms)
                        } else {
                            None
                        };
                        if let Some(candle) = event {
                            out.events.push(MarketEvent::Candle {
                                market: market.clone(),
                                candle,
                            });
                        }
                    }
                }
            }
        }
        self.got_data(&market, out);
    }

    // ---- markets ------------------------------------------------------------------------------

    /// A non-book stream delivered data. A market without a book is `Live` from here.
    fn got_data(&mut self, market: &MarketId, out: &mut Output) {
        match self.markets.get_mut(market) {
            Some(entry) => entry.got_data = true,
            None => {
                let entry = MarketEntry {
                    state: None,
                    got_data: true,
                };
                self.markets.insert(market.clone(), entry);
            }
        }
        if !self.has_book(market) {
            self.set_state(market, FeedState::Live, None, out);
        }
    }

    fn set_state(&mut self, market: &MarketId, state: FeedState, reason: Option<&str>, out: &mut Output) {
        match self.markets.get_mut(market) {
            Some(entry) if entry.state == Some(state) => return,
            Some(entry) => entry.state = Some(state),
            None => {
                let entry = MarketEntry {
                    state: Some(state),
                    got_data: false,
                };
                self.markets.insert(market.clone(), entry);
            }
        }
        out.events.push(MarketEvent::Status {
            market: market.clone(),
            state,
            reason: reason.map(str::to_owned),
        });
    }

    /// Markets with at least one subscription, in order.
    fn active_markets(&self) -> Vec<MarketId> {
        let mut markets: Vec<MarketId> = self.subs.iter().map(|s| s.market.clone()).collect();
        markets.sort();
        markets.dedup();
        markets
    }

    fn has_subs(&self, market: &MarketId) -> bool {
        self.subs.iter().any(|s| &s.market == market)
    }

    fn has_book(&self, market: &MarketId) -> bool {
        self.subs
            .iter()
            .any(|s| &s.market == market && s.channel == Channel::Book)
    }

    /// Whether any subscription needs this channel.
    fn wanted(&self, key: &Key) -> bool {
        self.subs.iter().any(|s| key.serves(s))
    }

    /// The timeframes the subscriptions want from a candles channel, shortest first.
    fn candle_consumers(&self, key: &Key) -> Vec<Timeframe> {
        let mut tfs: Vec<Timeframe> = self
            .subs
            .iter()
            .filter(|s| key.serves(s))
            .filter_map(|s| match s.channel {
                Channel::Candles(tf) => Some(tf),
                _ => None,
            })
            .collect();
        tfs.sort();
        tfs
    }
}

/// Whether a hold that ends at `until_ms` is over at `now_ms`. A hold is never longer than
/// `max_ms`, so one that ends later than `now_ms + max_ms` is over too: the caller's clock stepped
/// back, and the hold would otherwise grow by the size of the step.
fn hold_over(until_ms: u64, now_ms: u64, max_ms: u64) -> bool {
    now_ms >= until_ms || until_ms > now_ms.saturating_add(max_ms)
}

/// The wait before the `resyncs`-th book resync in a row: none for the first, then `min_ms`
/// doubling up to `max_ms`.
fn resync_delay_ms(resyncs: u32, min_ms: u64, max_ms: u64) -> Option<u64> {
    let doublings = resyncs.checked_sub(2)?;
    let factor = 1_u64.checked_shl(doublings.min(63)).unwrap_or(u64::MAX);
    Some(min_ms.saturating_mul(factor).min(max_ms))
}
