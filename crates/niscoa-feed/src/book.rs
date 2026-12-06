//! Raw book channel: entries, snapshot, batches and the checksum check.

use niscoa_types::md::{L3Delta, L3Order};
use niscoa_types::{OrderId, Side};
use serde_json::value::RawValue;

use crate::mirror::Mirror;
use crate::wire::{self, TokenError};

/// More orders than any book length the venue offers. A frame or mirror beyond this is malformed.
const MAX_ORDERS: usize = 10_000;

/// The longest price or amount token a book entry may carry, in bytes. The venue writes a float in
/// its shortest form, at most about 24 bytes. A longer token is malformed, so the mirror never keeps
/// more than this per order and the checksum string stays small.
pub(crate) const MAX_TOKEN_BYTES: usize = 64;

/// What one book frame meant.
pub(crate) enum BookUpdate {
    Snapshot(Vec<L3Order>),
    Batch(Vec<L3Delta>),
}

/// One book channel. The mirror is `None` until the snapshot.
#[derive(Default)]
pub(crate) struct BookStream {
    mirror: Option<Mirror>,
    /// A checksum has matched since the snapshot.
    verified: bool,
}

/// One parsed `[ORDER_ID, PRICE, AMOUNT]`.
struct Entry<'a> {
    delta: L3Delta,
    price_raw: i64,
    token: &'a str,
}

impl BookStream {
    /// Forgets the book: the next data frame is a snapshot.
    pub(crate) fn reset(&mut self) {
        self.mirror = None;
        self.verified = false;
    }

    pub(crate) fn verified(&self) -> bool {
        self.verified
    }

    /// Reads a data frame. Nothing changes when it fails.
    pub(crate) fn on_data(&mut self, body: &RawValue) -> Result<BookUpdate, TokenError> {
        let (entries, flat) = parse_entries(body)?;
        match self.mirror.as_mut() {
            // A snapshot is always a list, even of one entry.
            None if flat => Err(TokenError::Malformed),
            None => {
                let mut mirror = Mirror::default();
                let mut orders = Vec::with_capacity(entries.len());
                for e in entries {
                    let L3Delta::Set(order) = e.delta else {
                        return Err(TokenError::Malformed);
                    };
                    if mirror.contains(order.id.0) {
                        return Err(TokenError::Malformed);
                    }
                    mirror.set(order.id.0, order.side, e.price_raw, e.token);
                    orders.push(order);
                }
                self.mirror = Some(mirror);
                self.verified = false;
                Ok(BookUpdate::Snapshot(orders))
            }
            Some(mirror) => {
                let added = entries
                    .iter()
                    .filter(|e| matches!(&e.delta, L3Delta::Set(o) if !mirror.contains(o.id.0)))
                    .count();
                if mirror.len().saturating_add(added) > MAX_ORDERS {
                    return Err(TokenError::Malformed);
                }
                let mut deltas = Vec::with_capacity(entries.len());
                for e in entries {
                    match e.delta {
                        L3Delta::Set(order) => mirror.set(order.id.0, order.side, e.price_raw, e.token),
                        L3Delta::Remove { id, .. } => mirror.remove(id.0),
                    }
                    deltas.push(e.delta);
                }
                Ok(BookUpdate::Batch(deltas))
            }
        }
    }

    /// Compares a `cs` value with the mirror. `None` when there is no book yet. A token that is not a
    /// 32-bit integer cannot match, so it is a mismatch.
    pub(crate) fn on_checksum(&mut self, token: &RawValue) -> Option<bool> {
        let mirror = self.mirror.as_ref()?;
        let expected = wire::int(token).and_then(|v| i32::try_from(v).ok());
        let matched = expected == Some(mirror.checksum());
        if matched {
            self.verified = true;
        }
        Some(matched)
    }
}

/// A body is a list of entries, or one entry on its own when BULK_UPDATES is off. The flag is
/// `true` for the single entry.
fn parse_entries(body: &RawValue) -> Result<(Vec<Entry<'_>>, bool), TokenError> {
    let items = wire::array(body).ok_or(TokenError::Malformed)?;
    let Some(first) = items.first() else {
        return Ok((Vec::new(), false));
    };
    if !wire::is_array(first) {
        return Ok((vec![parse_entry(body)?], true));
    }
    if items.len() > MAX_ORDERS {
        return Err(TokenError::Malformed);
    }
    let entries = items.into_iter().map(parse_entry).collect::<Result<_, _>>()?;
    Ok((entries, false))
}

fn parse_entry(raw: &RawValue) -> Result<Entry<'_>, TokenError> {
    let fields = wire::array(raw).ok_or(TokenError::Malformed)?;
    let mut fields = fields.into_iter();
    let (Some(id), Some(price), Some(amount)) = (fields.next(), fields.next(), fields.next()) else {
        return Err(TokenError::Malformed);
    };
    let id = OrderId(wire::uint(id).ok_or(TokenError::Malformed)?);
    if wire::number_text(price).len() > MAX_TOKEN_BYTES || wire::number_text(amount).len() > MAX_TOKEN_BYTES {
        return Err(TokenError::Malformed);
    }
    let price = wire::exact_price(price)?;
    let (negative, qty) = wire::exact_signed_qty(amount)?;
    if qty.is_zero() {
        // An amount of zero has no side.
        return Err(TokenError::Malformed);
    }
    let side = if negative { Side::Ask } else { Side::Bid };
    let delta = if price.is_zero() {
        L3Delta::Remove { id, side }
    } else if price.is_positive() {
        L3Delta::Set(L3Order { id, side, price, qty })
    } else {
        return Err(TokenError::Malformed);
    };
    Ok(Entry {
        delta,
        price_raw: price.raw(),
        token: wire::number_text(amount),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(text: String) -> Box<RawValue> {
        RawValue::from_string(text).unwrap()
    }

    #[test]
    fn a_batch_that_overflows_the_mirror_leaves_it_unchanged() {
        let mut book = BookStream::default();
        let entries: Vec<String> = (1..=MAX_ORDERS).map(|id| format!("[{id},100,1]")).collect();
        let snapshot = raw(format!("[{}]", entries.join(",")));
        assert!(matches!(book.on_data(&snapshot), Ok(BookUpdate::Snapshot(_))));
        let before = book.mirror.as_ref().unwrap().checksum();

        let overflow = raw("[[1,0,1],[99998,101,1],[99999,101,1]]".to_owned());
        assert!(matches!(book.on_data(&overflow), Err(TokenError::Malformed)));
        let mirror = book.mirror.as_ref().unwrap();
        assert_eq!(mirror.len(), MAX_ORDERS);
        assert_eq!(mirror.checksum(), before);
    }

    #[test]
    fn a_token_over_the_cap_leaves_the_mirror_and_its_checksum_unchanged() {
        let mut book = BookStream::default();
        let snapshot = raw("[[1,100,1],[2,101,-1]]".to_owned());
        assert!(matches!(book.on_data(&snapshot), Ok(BookUpdate::Snapshot(_))));
        let before = book.mirror.as_ref().unwrap().checksum();

        let long = format!("1.{}", "0".repeat(MAX_TOKEN_BYTES - 1));
        assert_eq!(long.len(), MAX_TOKEN_BYTES + 1);
        let batch = raw(format!("[[1,0,1],[3,100.5,{long}]]"));
        assert!(matches!(book.on_data(&batch), Err(TokenError::Malformed)));
        let mirror = book.mirror.as_ref().unwrap();
        assert_eq!(mirror.len(), 2);
        assert_eq!(mirror.checksum(), before);
    }
}
