//! A tokio runner for the session over tokio-tungstenite and rustls.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use niscoa_types::md::MarketEvent;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::config::{FeedError, Output, SessionConfig, Subscription};
use crate::session::BitfinexSession;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const TICK: Duration = Duration::from_millis(250);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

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
/// Installs the aws-lc-rs rustls provider as the process default if none is installed yet.
///
/// # Errors
///
/// [`NativeError::Subscribe`] when a subscription is refused, [`NativeError::Connect`] when the
/// first connection fails. Later connection failures are retried with the session's backoff.
pub async fn run_with_url(
    url: &str,
    config: SessionConfig,
    subscriptions: Vec<Subscription>,
    sink: mpsc::Sender<MarketEvent>,
) -> Result<(), NativeError> {
    // Fails only when a provider is already installed, which is fine.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let mut session = BitfinexSession::new(config);
    let mut out = Output::default();
    for sub in subscriptions {
        session
            .subscribe(sub, now_ms(), &mut out)
            .map_err(NativeError::Subscribe)?;
    }
    if !deliver(&sink, &mut out).await {
        return Ok(());
    }

    let mut connected_before = false;
    loop {
        let attempt = tokio::select! {
            r = tokio::time::timeout(CONNECT_TIMEOUT, connect_async(url)) => r,
            () = sink.closed() => return Ok(()),
        };
        let socket = match attempt {
            Ok(Ok((socket, _))) => socket,
            Ok(Err(e)) if !connected_before => return Err(NativeError::Connect(e.to_string())),
            Err(_) if !connected_before => return Err(NativeError::Connect("timed out".to_owned())),
            Ok(Err(e)) => {
                tracing::debug!(error = %e, "bitfinex connect failed");
                session.on_close(now_ms(), &mut out);
                if !deliver(&sink, &mut out).await || !wait_reconnect(&session, &sink).await {
                    return Ok(());
                }
                continue;
            }
            Err(_) => {
                tracing::debug!("bitfinex connect timed out");
                session.on_close(now_ms(), &mut out);
                if !deliver(&sink, &mut out).await || !wait_reconnect(&session, &sink).await {
                    return Ok(());
                }
                continue;
            }
        };
        connected_before = true;
        if !drive(socket, &mut session, &sink).await {
            return Ok(());
        }
        if !wait_reconnect(&session, &sink).await {
            return Ok(());
        }
    }
}

/// Runs one connection. Returns `false` when the sink closed, `true` when a reconnect is due.
async fn drive(mut socket: Socket, session: &mut BitfinexSession, sink: &mpsc::Sender<MarketEvent>) -> bool {
    let mut out = Output::default();
    session.on_open(now_ms(), &mut out);
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let mut open = true;
        tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => session.on_text(text.as_str(), now_ms(), &mut out),
                Some(Ok(Message::Close(_)) | Err(_)) | None => open = false,
                // Pings are answered by tungstenite.
                Some(Ok(_)) => {}
            },
            _ = tick.tick() => session.on_tick(now_ms(), &mut out),
            () = sink.closed() => {
                let _ = socket.close(None).await;
                return false;
            }
        }
        for frame in out.send.drain(..) {
            if open && socket.send(Message::text(frame)).await.is_err() {
                open = false;
            }
        }
        if !open {
            session.on_close(now_ms(), &mut out);
        } else if session.reconnect_delay_ms().is_some() {
            let _ = socket.close(None).await;
            session.on_close(now_ms(), &mut out);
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

/// Sleeps for the session's reconnect delay. `false` when the sink closed meanwhile.
async fn wait_reconnect(session: &BitfinexSession, sink: &mpsc::Sender<MarketEvent>) -> bool {
    let delay = Duration::from_millis(session.reconnect_delay_ms().unwrap_or(0));
    tokio::select! {
        () = tokio::time::sleep(delay) => true,
        () = sink.closed() => false,
    }
}

/// Forwards the events. `false` when the receiver is gone.
async fn deliver(sink: &mpsc::Sender<MarketEvent>, out: &mut Output) -> bool {
    for event in out.events.drain(..) {
        if sink.send(event).await.is_err() {
            return false;
        }
    }
    true
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}
