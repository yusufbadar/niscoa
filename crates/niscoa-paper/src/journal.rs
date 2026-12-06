//! The journal and a bounded log that keeps the newest entries.

use core::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::events::PaperEvent;
use crate::hash::Fnv;

/// The journal keeps at most this many entries.
pub const JOURNAL_CAPACITY: usize = 10_000;

/// One event of the account with its time.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    /// Starts at 1 and rises by one with each entry. A decimal string in JSON.
    #[serde(with = "crate::wire::u64_text")]
    pub seq: u64,
    /// The `now_ms` of the call that produced the event.
    #[serde(with = "crate::wire::safe_u64")]
    pub time_ms: u64,
    /// The event.
    pub event: PaperEvent,
}

/// Keeps the newest `capacity` items and counts the ones it dropped.
///
/// Storage grows to twice the capacity before the oldest half is dropped at once, so a push costs
/// amortised O(1) and the visible items stay one slice. A running hash of every item pushed lets
/// `state_hash` skip walking the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BoundedLog<T> {
    items: Vec<T>,
    dropped: u64,
    capacity: usize,
    digest: u64,
}

impl<T: Hash> BoundedLog<T> {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            items: Vec::new(),
            dropped: 0,
            capacity,
            digest: Fnv::new().finish(),
        }
    }

    /// A log holding `items`, oldest first, after `dropped` older ones. Keeps only the newest
    /// `capacity`.
    pub(crate) fn from_parts(items: Vec<T>, dropped: u64, capacity: usize) -> Self {
        let mut log = Self::new(capacity);
        log.dropped = dropped;
        for item in items {
            log.push(item);
        }
        log.trim(capacity);
        log
    }

    pub(crate) fn push(&mut self, item: T) {
        let mut hasher = Fnv::resume(self.digest);
        item.hash(&mut hasher);
        self.digest = hasher.finish();
        self.items.push(item);
        if self.items.len() >= self.capacity.saturating_mul(2).max(1) {
            self.trim(self.capacity);
        }
    }

    fn trim(&mut self, keep: usize) {
        let excess = self.items.len().saturating_sub(keep);
        if excess > 0 {
            self.items.drain(..excess);
            self.dropped = self
                .dropped
                .saturating_add(u64::try_from(excess).unwrap_or(u64::MAX));
        }
    }

    /// The newest `capacity` items, oldest first.
    pub(crate) fn visible(&self) -> &[T] {
        let start = self.items.len().saturating_sub(self.capacity);
        self.items.get(start..).unwrap_or(&[])
    }

    /// How many items before [`visible`](Self::visible) were dropped.
    pub(crate) fn dropped(&self) -> u64 {
        let hidden = self.items.len().saturating_sub(self.capacity);
        self.dropped
            .saturating_add(u64::try_from(hidden).unwrap_or(u64::MAX))
    }

    /// The running hash of every item pushed, in order.
    pub(crate) fn digest(&self) -> u64 {
        self.digest
    }
}
