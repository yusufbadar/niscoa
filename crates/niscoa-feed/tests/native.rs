//! The native runner against a local WebSocket server started inside the test.
#![cfg(feature = "native")]

mod common;

use std::time::{Duration, Instant};

use common::{CONF_FRAME, CONF_OK, INFO, sub};
use futures_util::{SinkExt, StreamExt};
use niscoa_feed::native::{NativeError, run_with_url};
use niscoa_feed::{Channel, FeedError, SessionConfig, raw_book_checksum};
use niscoa_types::OrderId;
use niscoa_types::md::{FeedState, MarketEvent};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, accept_async};

const BOOK_25: &str = r#"{"event":"subscribe","channel":"book","symbol":"tBTCUSD","prec":"R0","len":"25"}"#;

fn config() -> SessionConfig {
    SessionConfig {
        book_len: 25,
        backoff_min_ms: 10,
        backoff_max_ms: 40,
        ..SessionConfig::default()
    }
}

async fn next_text(ws: &mut WebSocketStream<TcpStream>) -> String {
    loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => return t.as_str().to_owned(),
            Some(Ok(_)) => {}
            other => panic!("client went away: {other:?}"),
        }
    }
}

/// Accepts one connection and plays the venue: handshake, a book snapshot, a batch, a matching
/// checksum and one more batch.
async fn serve_book(listener: &TcpListener, chan: u64) -> WebSocketStream<TcpStream> {
    let (tcp, _) = listener.accept().await.unwrap();
    let mut ws = accept_async(tcp).await.unwrap();
    ws.send(Message::text(INFO)).await.unwrap();
    assert_eq!(next_text(&mut ws).await, CONF_FRAME);
    ws.send(Message::text(CONF_OK)).await.unwrap();
    assert_eq!(next_text(&mut ws).await, BOOK_25);
    let sum = raw_book_checksum(&[(OrderId(1), "1"), (OrderId(3), "0.5")], &[(OrderId(2), "-1")]);
    for frame in [
        format!(
            r#"{{"event":"subscribed","channel":"book","chanId":{chan},"symbol":"tBTCUSD","prec":"R0","freq":"F0","len":"25"}}"#
        ),
        format!("[{chan},[[1,100,1],[2,101,-1]],1,1796509870000]"),
        format!("[{chan},[[3,99,0.5]],2,1796509870200]"),
        format!("[{chan},\"cs\",{sum},3,1796509870300]"),
        format!("[{chan},[[4,98,0.5]],4,1796509870400]"),
    ] {
        ws.send(Message::text(frame)).await.unwrap();
    }
    ws
}

async fn recv(rx: &mut mpsc::Receiver<MarketEvent>) -> MarketEvent {
    timeout(Duration::from_secs(10), rx.recv())
        .await
        .expect("event in time")
        .expect("runner alive")
}

#[tokio::test]
async fn runs_a_session_over_a_local_socket() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut ws = serve_book(&listener, 17).await;
        // Hold the socket until the client leaves.
        while let Some(Ok(_)) = ws.next().await {}
    });
    let (tx, mut rx) = mpsc::channel(64);
    let runner = tokio::spawn(async move {
        run_with_url(&url, config(), vec![sub("BTC-USD", "tBTCUSD", Channel::Book)], tx).await
    });

    let mut seen = Vec::new();
    loop {
        match recv(&mut rx).await {
            MarketEvent::Status { state, .. } => seen.push(format!("{state:?}")),
            MarketEvent::BookSnapshot { orders, .. } => {
                assert_eq!(orders.len(), 2);
                seen.push("snapshot".into());
            }
            MarketEvent::BookBatch { meta, .. } => {
                seen.push("batch".into());
                if meta.verified == Some(true) {
                    break;
                }
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        seen,
        ["Connecting", "Subscribing", "snapshot", "Live", "batch", "batch"]
    );

    // Dropping the receiver ends the run.
    drop(rx);
    let result = timeout(Duration::from_secs(5), runner)
        .await
        .expect("runner stops")
        .unwrap();
    assert!(result.is_ok(), "{result:?}");
    timeout(Duration::from_secs(5), server)
        .await
        .expect("server stops")
        .unwrap();
}

#[tokio::test]
async fn reconnects_after_the_server_drops_the_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut first = serve_book(&listener, 17).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        first.close(None).await.unwrap();
        let mut second = serve_book(&listener, 23).await;
        while let Some(Ok(_)) = second.next().await {}
    });
    let (tx, mut rx) = mpsc::channel(64);
    let runner = tokio::spawn(async move {
        run_with_url(&url, config(), vec![sub("BTC-USD", "tBTCUSD", Channel::Book)], tx).await
    });

    let mut snapshots = 0;
    let mut states = Vec::new();
    while snapshots < 2 || states.last() != Some(&FeedState::Live) {
        match recv(&mut rx).await {
            MarketEvent::BookSnapshot { .. } => snapshots += 1,
            MarketEvent::Status { state, .. } => states.push(state),
            _ => {}
        }
    }
    assert_eq!(
        states,
        [
            FeedState::Connecting,
            FeedState::Subscribing,
            FeedState::Live,
            FeedState::Connecting,
            FeedState::Subscribing,
            FeedState::Live
        ]
    );
    drop(rx);
    let result = timeout(Duration::from_secs(5), runner)
        .await
        .expect("runner stops")
        .unwrap();
    assert!(result.is_ok(), "{result:?}");
    timeout(Duration::from_secs(5), server)
        .await
        .expect("server stops")
        .unwrap();
}

#[tokio::test]
async fn failed_reconnects_wait_longer_each_time() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let config = SessionConfig {
        book_len: 25,
        backoff_min_ms: 40,
        backoff_max_ms: 2_000,
        ..SessionConfig::default()
    };
    let server = tokio::spawn(async move {
        let first = serve_book(&listener, 17).await;
        drop(first);
        // Every later attempt fails the WebSocket upgrade: the TCP connection is cut at once.
        let mut attempts = Vec::new();
        for _ in 0..4 {
            let (tcp, _) = listener.accept().await.unwrap();
            attempts.push(Instant::now());
            drop(tcp);
        }
        attempts
    });
    let (tx, mut rx) = mpsc::channel(64);
    let runner = tokio::spawn(async move {
        run_with_url(&url, config, vec![sub("BTC-USD", "tBTCUSD", Channel::Book)], tx).await
    });
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let attempts = timeout(Duration::from_secs(10), server)
        .await
        .expect("four attempts in time")
        .unwrap();
    let gaps: Vec<Duration> = attempts.windows(2).map(|w| w[1] - w[0]).collect();
    // The delays after the drop are 40, 80, 160 and 320 ms, so the gaps are near 80, 160 and 320.
    assert!(gaps[0] >= Duration::from_millis(70), "{gaps:?}");
    assert!(gaps[1] >= Duration::from_millis(150), "{gaps:?}");
    assert!(gaps[2] >= Duration::from_millis(310), "{gaps:?}");
    runner.abort();
    drain.abort();
}

#[tokio::test]
async fn a_first_connection_that_fails_is_an_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    drop(listener);
    let (tx, _rx) = mpsc::channel(8);
    let result = run_with_url(&url, config(), vec![sub("BTC-USD", "tBTCUSD", Channel::Book)], tx).await;
    assert!(matches!(result, Err(NativeError::Connect(_))), "{result:?}");
}

#[tokio::test]
async fn a_refused_subscription_is_an_error() {
    let (tx, _rx) = mpsc::channel(8);
    let result = run_with_url(
        "ws://127.0.0.1:9",
        config(),
        vec![sub("BTC-USD", "btcusd", Channel::Book)],
        tx,
    )
    .await;
    assert!(
        matches!(result, Err(NativeError::Subscribe(FeedError::InvalidSymbol))),
        "{result:?}"
    );
}

#[tokio::test]
async fn plain_ws_to_a_host_that_is_not_loopback_is_refused() {
    // 0.0.0.0 is not a loopback address. The refusal comes before any connection attempt.
    let (tx, _rx) = mpsc::channel(8);
    let result = run_with_url(
        "ws://0.0.0.0:9",
        config(),
        vec![sub("BTC-USD", "tBTCUSD", Channel::Book)],
        tx,
    )
    .await;
    let Err(NativeError::Connect(message)) = result else {
        panic!("{result:?}")
    };
    assert!(message.contains("loopback"), "{message}");
}

#[tokio::test]
async fn a_message_longer_than_the_cap_ends_the_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut first = serve_book(&listener, 17).await;
        // A batch padded with JSON whitespace to one byte over the cap.
        let mut frame = "[17,[[5,97,0.5]],5,1796509870500".to_owned();
        frame.push_str(&" ".repeat(niscoa_feed::MAX_FRAME_BYTES - frame.len()));
        frame.push(']');
        assert_eq!(frame.len(), niscoa_feed::MAX_FRAME_BYTES + 1);
        // The client may already be gone when the write ends.
        let _ = first.send(Message::text(frame)).await;
        let mut second = serve_book(&listener, 23).await;
        while let Some(Ok(_)) = second.next().await {}
    });
    let (tx, mut rx) = mpsc::channel(64);
    let runner = tokio::spawn(async move {
        run_with_url(&url, config(), vec![sub("BTC-USD", "tBTCUSD", Channel::Book)], tx).await
    });

    let mut states = Vec::new();
    let mut snapshots = 0;
    while snapshots < 2 || states.last() != Some(&FeedState::Live) {
        match recv(&mut rx).await {
            MarketEvent::BookSnapshot { .. } => snapshots += 1,
            MarketEvent::BookBatch { deltas, .. } => {
                assert!(deltas.len() == 1, "{deltas:?}");
            }
            MarketEvent::Status { state, .. } => states.push(state),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        states,
        [
            FeedState::Connecting,
            FeedState::Subscribing,
            FeedState::Live,
            FeedState::Connecting,
            FeedState::Subscribing,
            FeedState::Live
        ]
    );
    drop(rx);
    let result = timeout(Duration::from_secs(5), runner)
        .await
        .expect("runner stops")
        .unwrap();
    assert!(result.is_ok(), "{result:?}");
    timeout(Duration::from_secs(5), server)
        .await
        .expect("server stops")
        .unwrap();
}
