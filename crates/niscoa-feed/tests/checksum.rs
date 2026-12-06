//! `raw_book_checksum` against CRC-32 values computed independently (Python `zlib.crc32`).

use niscoa_feed::raw_book_checksum;
use niscoa_types::OrderId;

#[test]
fn interleaves_bid_and_ask_ids_and_amounts() {
    // "1:0.5:3:-1:2:0.25:4:-7e-8"
    let bids = [(OrderId(1), "0.5"), (OrderId(2), "0.25")];
    let asks = [(OrderId(3), "-1"), (OrderId(4), "-7e-8")];
    assert_eq!(raw_book_checksum(&bids, &asks), -302_178_709);
}

#[test]
fn skips_a_missing_side() {
    // "10:1.5"
    assert_eq!(raw_book_checksum(&[(OrderId(10), "1.5")], &[]), 944_674_624);
    // "1:0.5:3:-1:4:-2:5:-3"
    let asks = [(OrderId(3), "-1"), (OrderId(4), "-2"), (OrderId(5), "-3")];
    assert_eq!(raw_book_checksum(&[(OrderId(1), "0.5")], &asks), 75_498_046);
}

#[test]
fn uses_at_most_25_orders_per_side() {
    let bids: Vec<(OrderId, String)> = (1..=30).map(|i| (OrderId(i), format!("{i}"))).collect();
    let asks: Vec<(OrderId, String)> = (101..=130).map(|i| (OrderId(i), format!("-{i}"))).collect();
    let all_b: Vec<(OrderId, &str)> = bids.iter().map(|(i, s)| (*i, s.as_str())).collect();
    let all_a: Vec<(OrderId, &str)> = asks.iter().map(|(i, s)| (*i, s.as_str())).collect();
    assert_eq!(
        raw_book_checksum(&all_b, &all_a),
        raw_book_checksum(&all_b[..25], &all_a[..25])
    );
    assert_ne!(
        raw_book_checksum(&all_b, &all_a),
        raw_book_checksum(&all_b[..24], &all_a[..25])
    );
}

#[test]
fn empty_book_is_crc_of_empty_string() {
    assert_eq!(raw_book_checksum(&[], &[]), 0);
}
