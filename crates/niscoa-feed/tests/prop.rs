//! Property: no text makes `on_text` panic, in any state of the session.

mod common;

use common::*;
use niscoa_feed::Channel;
use niscoa_types::Timeframe;
use proptest::prelude::*;

/// A session holding every kind of stream, connected, with live channels 1 to 5.
fn busy() -> Venue {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Trades));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Ticker));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H4)));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::M1)));
    reconnect(&mut v);
    v
}

/// A new socket with channels 1 to 5, as after a reconnect.
fn reconnect(v: &mut Venue) {
    v.close();
    v.connect();
    v.subscribed_book(1, "tBTCUSD");
    v.subscribed("trades", 2, "tBTCUSD");
    v.subscribed("ticker", 3, "tBTCUSD");
    v.subscribed_candles(4, "trade:1h:tBTCUSD");
    v.subscribed_candles(5, "trade:1m:tBTCUSD");
}

fn token() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<i64>().prop_map(|n| n.to_string()),
        any::<u64>().prop_map(|n| n.to_string()),
        "-?[0-9]{1,30}(\\.[0-9]{0,30})?([eE][-+]?[0-9]{1,4})?",
        Just("null".to_owned()),
        Just("\"hb\"".to_owned()),
        Just("\"cs\"".to_owned()),
        Just("\"te\"".to_owned()),
        Just("\"tu\"".to_owned()),
        Just("[]".to_owned()),
        Just("{}".to_owned()),
        "\"[a-z]{0,5}\"",
    ]
}

fn json_ish() -> impl Strategy<Value = String> {
    let leaf = token();
    leaf.prop_recursive(4, 64, 8, |inner| {
        prop::collection::vec(inner, 0..8).prop_map(|items| format!("[{}]", items.join(",")))
    })
}

/// Book entries the session can take: small ids, a few prices, amounts of either sign.
fn entries() -> impl Strategy<Value = String> {
    // Mostly valid, so that batches follow the snapshot. Bad tokens resync or close the market.
    let price = prop_oneof![
        20 => prop::sample::select(vec!["0", "99", "100", "100.5", "101"]),
        1 => prop::sample::select(vec!["-1", "1e-9"]),
    ];
    let amount = prop_oneof![
        20 => prop::sample::select(vec!["1", "-1", "0.5", "-0.25", "7e-8"]),
        1 => prop::sample::select(vec!["0", "1e-9"]),
    ];
    let entry = (0u64..40, price, amount).prop_map(|(id, price, amount)| format!("[{id},{price},{amount}]"));
    prop_oneof![
        prop::collection::vec(entry.clone(), 0..6).prop_map(|items| format!("[{}]", items.join(","))),
        entry,
    ]
}

/// A data frame from the venue. The test appends a continuous SEQ and TS.
#[derive(Clone, Debug)]
enum Sequenced {
    Data(u64, String),
    Tagged(u64, &'static str, String),
}

fn sequenced() -> impl Strategy<Value = Sequenced> {
    prop_oneof![
        2 => entries().prop_map(|body| Sequenced::Data(1, body)),
        2 => (1u64..6, json_ish()).prop_map(|(chan, body)| Sequenced::Data(chan, body)),
        1 => (
            1u64..6,
            prop::sample::select(vec!["hb", "cs", "te", "tu", "zz"]),
            prop_oneof![json_ish(), any::<i32>().prop_map(|n| n.to_string())]
        )
            .prop_map(|(chan, tag, payload)| Sequenced::Tagged(chan, tag, payload)),
    ]
}

#[derive(Clone, Debug)]
enum Step {
    Text(String),
    Venue(Sequenced),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        1 => frame().prop_map(Step::Text),
        3 => sequenced().prop_map(Step::Venue),
    ]
}

fn frame() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<String>(),
        json_ish(),
        (0u64..7, json_ish(), prop::collection::vec(token(), 0..4)).prop_map(|(chan, body, tail)| {
            let mut parts = vec![chan.to_string(), body];
            parts.extend(tail);
            format!("[{}]", parts.join(","))
        }),
        (
            0u64..7,
            prop::sample::select(vec!["hb", "cs", "te", "tu", "zz"]),
            json_ish(),
            any::<u64>()
        )
            .prop_map(|(chan, tag, payload, seq)| format!("[{chan},\"{tag}\",{payload},{seq}]")),
        (
            prop::sample::select(vec![
                "info",
                "conf",
                "subscribed",
                "unsubscribed",
                "error",
                "pong",
                "x"
            ]),
            prop::collection::vec(
                (
                    prop::sample::select(vec![
                        "code", "version", "platform", "status", "chanId", "channel", "symbol", "key", "msg",
                        "flags"
                    ]),
                    json_ish()
                ),
                0..5
            )
        )
            .prop_map(|(event, fields)| {
                let mut s = format!("{{\"event\":\"{event}\"");
                for (k, val) in fields {
                    s.push_str(&format!(",\"{k}\":{val}"));
                }
                s.push('}');
                s
            }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn random_text_never_panics(steps in prop::collection::vec(step(), 1..40)) {
        let mut v = busy();
        for s in &steps {
            match s {
                Step::Text(f) => {
                    v.text(f);
                }
                Step::Venue(Sequenced::Data(chan, body)) => {
                    v.data(*chan, body);
                }
                Step::Venue(Sequenced::Tagged(chan, tag, payload)) => {
                    v.tagged(*chan, tag, payload);
                }
            }
            v.tick(700);
            if v.session.reconnect_delay_ms().is_some() {
                reconnect(&mut v);
            }
        }
        // A session that is still in the handshake.
        let mut idle = Venue::with_default();
        idle.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
        idle.open();
        for s in &steps {
            if let Step::Text(f) = s {
                idle.text(f);
            }
        }
    }
}
