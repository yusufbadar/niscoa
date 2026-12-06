//! A tokio runner for the session over tokio-tungstenite and rustls.

use std::hash::{BuildHasher as _, Hasher as _, RandomState};
use std::net::IpAddr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use niscoa_types::md::MarketEvent;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::http::Uri;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};

use crate::MAX_FRAME_BYTES;
use crate::config::{FeedError, Output, SessionConfig, Subscription};
use crate::session::BitfinexSession;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const TICK: Duration = Duration::from_millis(250);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// The longest wait for one socket write or close.
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// The most events and frames the buffers keep room for between messages.
const RETAINED: usize = 1024;

/// The socket refuses any message or frame longer than the session reads, before it is buffered
/// whole. tungstenite's own defaults are 64 MiB and 16 MiB.
fn socket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES))
}

/// Why [`run`] stopped with an error.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NativeError {
    /// The first connection could not be opened.
    #[error("connect: {0}")]
    Connect(String),
    /// The session refused a subscription.
    #[error("subscribe: {0}")]
    Subscribe(FeedError),
}

/// Runs against [`BITFINEX_WS_URL`](crate::BITFINEX_WS_URL) until the sink closes.
///
/// # Errors
///
/// See [`run_with_url`].
pub async fn run(
    config: SessionConfig,
    subscriptions: Vec<Subscription>,
    sink: mpsc::Sender<MarketEvent>,
) -> Result<(), NativeError> {
    run_with_url(crate::BITFINEX_WS_URL, config, subscriptions, sink).await
}

/// Runs against `url` until the sink closes, reconnecting as the session asks.
///
/// Installs the aws-lc-rs rustls provider as the process default if none is installed yet. A
/// `ws://` URL is accepted only for a loopback IP address, such as a local test server. Every other
/// host needs `wss://`.
///
/// # Errors
///
/// [`NativeError::Subscribe`] when a subscription is refused, [`NativeError::Connect`] when the URL
/// is refused or the first connection fails. Later connection failures are retried with the
/// session's backoff.
pub async fn run_with_url(
    url: &str,
    config: SessionConfig,
    subscriptions: Vec<Subscription>,
    sink: mpsc::Sender<MarketEvent>,
) -> Result<(), NativeError> {
    check_url(url)?;
    // Fails only when a provider is already installed, which is fine.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let mut clock = Clock::new();
    let mut session = BitfinexSession::new(config);
    let mut out = Output::default();
    for sub in subscriptions {
        session
            .subscribe(sub, clock.now_ms(), &mut out)
            .map_err(NativeError::Subscribe)?;
    }
    if !deliver(&sink, &mut out).await {
        return Ok(());
    }

    let mut connected_before = false;
    loop {
        clock.reanchor();
        let connect = connect_async_with_config(url, Some(socket_config()), false);
        let attempt = tokio::select! {
            r = tokio::time::timeout(CONNECT_TIMEOUT, connect) => r,
            () = sink.closed() => return Ok(()),
        };
        let socket = match attempt {
            Ok(Ok((socket, _))) => socket,
            Ok(Err(e)) if !connected_before => return Err(NativeError::Connect(e.to_string())),
            Err(_) if !connected_before => return Err(NativeError::Connect("timed out".to_owned())),
            Ok(Err(e)) => {
                tracing::debug!(error = %e, "bitfinex connect failed");
                session.on_close(clock.now_ms(), &mut out);
                if !deliver(&sink, &mut out).await || !wait_reconnect(&session, &sink).await {
                    return Ok(());
                }
                continue;
            }
            Err(_) => {
                tracing::debug!("bitfinex connect timed out");
                session.on_close(clock.now_ms(), &mut out);
                if !deliver(&sink, &mut out).await || !wait_reconnect(&session, &sink).await {
                    return Ok(());
                }
                continue;
            }
        };
        connected_before = true;
        if !drive(socket, &mut session, &clock, &sink).await {
            return Ok(());
        }
        if !wait_reconnect(&session, &sink).await {
            return Ok(());
        }
    }
}

/// Runs one connection. Returns `false` when the sink closed, `true` when a reconnect is due.
async fn drive(
    mut socket: Socket,
    session: &mut BitfinexSession,
    clock: &Clock,
    sink: &mpsc::Sender<MarketEvent>,
) -> bool {
    let mut out = Output::default();
    session.on_open(clock.now_ms(), &mut out);
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let mut open = true;
        tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => session.on_text(text.as_str(), clock.now_ms(), &mut out),
                // A message over the size limit is an error here: the connection ends.
                Some(Ok(Message::Close(_)) | Err(_)) | None => open = false,
                // Pings are answered by tungstenite.
                Some(Ok(_)) => {}
            },
            _ = tick.tick() => session.on_tick(clock.now_ms(), &mut out),
            () = sink.closed() => {
                let _ = within(IO_TIMEOUT, socket.close(None)).await;
                return false;
            }
        }
        for frame in out.send.drain(..) {
            if open && !within(IO_TIMEOUT, socket.send(Message::text(frame))).await {
                open = false;
            }
        }
        if !open {
            session.on_close(clock.now_ms(), &mut out);
        } else if session.reconnect_delay_ms().is_some() {
            let _ = within(IO_TIMEOUT, socket.close(None)).await;
            session.on_close(clock.now_ms(), &mut out);
            open = false;
        }
        // Frames queued by on_close have no socket to go to.
        out.send.clear();
        if !deliver(sink, &mut out).await {
            return false;
        }
        if !open {
            return true;
        }
    }
}

/// Sleeps for the session's reconnect delay plus a random part. `false` when the sink closed
/// meanwhile.
async fn wait_reconnect(session: &BitfinexSession, sink: &mpsc::Sender<MarketEvent>) -> bool {
    let delay = Duration::from_millis(jittered(session.reconnect_delay_ms().unwrap_or(0)));
    tokio::select! {
        () = tokio::time::sleep(delay) => true,
        () = sink.closed() => false,
    }
}

/// Forwards the events. `false` when the receiver is gone. The buffers then keep room for at most
/// `RETAINED` items, so the room one large frame needed is not held for the rest of the connection.
async fn deliver(sink: &mpsc::Sender<MarketEvent>, out: &mut Output) -> bool {
    let mut open = true;
    for event in out.events.drain(..) {
        if sink.send(event).await.is_err() {
            open = false;
            break;
        }
    }
    out.events.shrink_to(RETAINED);
    out.send.shrink_to(RETAINED);
    open
}

/// Whether a socket write or close finished without an error within `limit`. A peer that stops
/// reading must not hold the runner, whose stall check cannot run while it waits.
async fn within<T, E>(limit: Duration, call: impl Future<Output = Result<T, E>>) -> bool {
    matches!(tokio::time::timeout(limit, call).await, Ok(Ok(_)))
}

/// `delay_ms` plus a random part of up to a quarter of it, so that many clients cut off together do
/// not reconnect in step. The session's delay has no random part (section 3.6, rule 14).
fn jittered(delay_ms: u64) -> u64 {
    let spread = delay_ms / 4;
    if spread == 0 {
        return delay_ms;
    }
    // Each RandomState has fresh keys, so the hash of nothing is a fresh random number.
    let random = RandomState::new().build_hasher().finish();
    delay_ms.saturating_add(random % spread.saturating_add(1))
}

/// Refuses `ws://` unless the host is a loopback IP address. Anything else is left to the connect.
fn check_url(url: &str) -> Result<(), NativeError> {
    let uri: Uri = url
        .parse()
        .map_err(|e: tokio_tungstenite::tungstenite::http::uri::InvalidUri| {
            NativeError::Connect(e.to_string())
        })?;
    let plain = uri.scheme_str().is_some_and(|s| s.eq_ignore_ascii_case("ws"));
    if plain && !uri.host().is_some_and(is_loopback_ip) {
        return Err(NativeError::Connect(
            "ws:// without TLS is refused for a host that is not a loopback IP address".to_owned(),
        ));
    }
    Ok(())
}

/// An IPv4 or IPv6 loopback address, written as an address. A name is never trusted to resolve
/// to one.
fn is_loopback_ip(host: &str) -> bool {
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The time the session is given: the wall clock when a connection starts, advanced by a monotonic
/// clock while it runs. A wall-clock step cannot fake a stall or hide one, and the times stay close
/// to the wall clock for `BookMeta.recv_time_ms`. It never goes back.
struct Clock {
    anchor_ms: u64,
    anchor: Instant,
}

impl Clock {
    fn new() -> Self {
        Self {
            anchor_ms: wall_ms(),
            anchor: Instant::now(),
        }
    }

    fn now_ms(&self) -> u64 {
        let elapsed = u64::try_from(self.anchor.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.anchor_ms.saturating_add(elapsed)
    }

    /// Moves forward to the wall clock if it is ahead, between connections.
    fn reanchor(&mut self) {
        let now = self.now_ms();
        self.anchor = Instant::now();
        self.anchor_ms = now.max(wall_ms());
    }
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn plain_ws_needs_a_loopback_host() {
        for url in [
            "ws://127.0.0.1:9",
            "ws://127.8.9.10/ws",
            "ws://[::1]:9",
            "wss://api-pub.bitfinex.com/ws/2",
            "wss://127.0.0.1:9",
        ] {
            assert!(check_url(url).is_ok(), "{url}");
        }
        for url in [
            "ws://example.com/ws",
            "WS://example.com",
            "ws://0.0.0.0:9",
            "ws://localhost:9",
            "ws://[::ffff:127.0.0.1]:9",
            "ws://127.0.0.1.example.com",
            "ws://user@example.com",
        ] {
            assert!(check_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn reconnect_delays_get_up_to_a_quarter_more_at_random() {
        let draws: BTreeSet<u64> = (0..64).map(|_| jittered(1_000)).collect();
        assert!(draws.iter().all(|d| (1_000..=1_250).contains(d)), "{draws:?}");
        assert!(draws.len() > 1, "{draws:?}");
        assert_eq!(jittered(0), 0);
        assert_eq!(jittered(3), 3);
        assert_eq!(jittered(u64::MAX), u64::MAX);
    }

    #[test]
    fn the_clock_never_goes_back_and_catches_up_with_the_wall_clock() {
        let wall = wall_ms();
        let mut ahead = Clock {
            anchor_ms: wall + 3_600_000,
            anchor: Instant::now(),
        };
        let before = ahead.now_ms();
        ahead.reanchor();
        assert!(ahead.now_ms() >= before);

        let mut behind = Clock {
            anchor_ms: wall - 3_600_000,
            anchor: Instant::now(),
        };
        assert!(behind.now_ms() < wall);
        behind.reanchor();
        let a = behind.now_ms();
        assert!(a >= wall);
        assert!(behind.now_ms() >= a);
    }

    #[tokio::test]
    async fn deliver_gives_back_the_room_of_a_large_frame() {
        use niscoa_types::MarketId;
        use niscoa_types::md::FeedState;

        let (tx, mut rx) = mpsc::channel(1);
        let mut out = Output::default();
        let market: MarketId = "BTC-USD".parse().unwrap();
        for _ in 0..100_000 {
            out.events.push(MarketEvent::Status {
                market: market.clone(),
                state: FeedState::Live,
                reason: None,
            });
        }
        out.send.reserve(100_000);
        let reader = tokio::spawn(async move {
            let mut n = 0_usize;
            while rx.recv().await.is_some() {
                n += 1;
            }
            n
        });
        assert!(deliver(&tx, &mut out).await);
        assert!(out.events.is_empty());
        assert!(out.events.capacity() <= RETAINED, "{}", out.events.capacity());
        assert!(out.send.capacity() <= RETAINED, "{}", out.send.capacity());
        drop(tx);
        assert_eq!(reader.await.unwrap(), 100_000);
    }

    #[tokio::test]
    async fn a_socket_call_that_never_ends_times_out() {
        let limit = Duration::from_millis(20);
        assert!(!within(limit, std::future::pending::<Result<(), ()>>()).await);
        assert!(within(limit, async { Ok::<(), ()>(()) }).await);
        assert!(!within(limit, async { Err::<(), ()>(()) }).await);
    }
}
