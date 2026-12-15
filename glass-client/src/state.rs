//! Shared snapshots between the network tasks and the UI thread.

use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use rust_glass::Waker;

use crate::model::Stats;

/// State of one fetched resource.
#[derive(Debug, Clone)]
pub struct Snapshot<T> {
    /// Last good value, if any.
    pub data: Option<T>,
    /// Time of the last success.
    pub fetched_at: Option<Instant>,
    /// Most recent fetch error. A good snapshot keeps its last data.
    pub last_error: Option<String>,
    /// Number of completed fetch attempts, successful or not.
    pub attempts: u64,
}

impl<T> Default for Snapshot<T> {
    fn default() -> Self {
        Self {
            data: None,
            fetched_at: None,
            last_error: None,
            attempts: 0,
        }
    }
}

impl<T> Snapshot<T> {
    /// Stores a successful fetch and clears the last error.
    pub fn publish_ok(&mut self, value: T) {
        self.data = Some(value);
        self.fetched_at = Some(Instant::now());
        self.last_error = None;
        self.attempts = self.attempts.saturating_add(1);
    }

    /// Records a failed fetch without discarding the last good value.
    pub fn publish_err(&mut self, error: String) {
        self.last_error = Some(error);
        self.attempts = self.attempts.saturating_add(1);
    }
}

/// Snapshot collection shared by pollers and the UI.
#[derive(Debug, Default)]
pub struct Data {
    pub stats: Snapshot<Stats>,
}

struct Inner {
    data: RwLock<Data>,
    waker: Mutex<Option<Waker>>,
}

/// Cloneable handle to shared application state.
#[derive(Clone)]
pub struct SharedState {
    inner: Arc<Inner>,
}

impl Default for SharedState {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedState {
    /// Creates an empty shared state.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                data: RwLock::new(Data::default()),
                waker: Mutex::new(None),
            }),
        }
    }

    /// Returns a copy of the current stats snapshot.
    pub fn stats(&self) -> Snapshot<Stats> {
        self.inner
            .data
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .stats
            .clone()
    }

    /// Publishes a successful stats fetch and wakes the UI.
    pub fn publish_stats_ok(&self, stats: Stats) {
        {
            let mut data = self.inner.data.write().unwrap_or_else(|e| e.into_inner());
            data.stats.publish_ok(stats);
        }
        self.wake();
    }

    /// Publishes a failed stats fetch and wakes the UI.
    pub fn publish_stats_err(&self, error: impl Into<String>) {
        {
            let mut data = self.inner.data.write().unwrap_or_else(|e| e.into_inner());
            data.stats.publish_err(error.into());
        }
        self.wake();
    }

    /// Stores the window waker. Headless mode passes `None`.
    pub fn set_waker(&self, waker: Option<Waker>) {
        *self.inner.waker.lock().unwrap_or_else(|e| e.into_inner()) = waker;
    }

    /// Requests a redraw if a window waker is present.
    pub fn wake(&self) {
        let waker = self
            .inner
            .waker
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(total: u64) -> Stats {
        Stats {
            total_aircraft: total,
            ..Stats::default()
        }
    }

    #[test]
    fn initial_snapshot_is_empty() {
        let shared = SharedState::new();
        let snapshot = shared.stats();
        assert!(snapshot.data.is_none());
        assert!(snapshot.fetched_at.is_none());
        assert!(snapshot.last_error.is_none());
        assert_eq!(snapshot.attempts, 0);
    }

    #[test]
    fn success_sets_data_time_and_clears_error() {
        let shared = SharedState::new();
        shared.publish_stats_err("network error");
        shared.publish_stats_ok(stats(10));
        let snapshot = shared.stats();
        assert_eq!(snapshot.data.as_ref().map(|s| s.total_aircraft), Some(10));
        assert!(snapshot.fetched_at.is_some());
        assert!(snapshot.last_error.is_none());
        assert_eq!(snapshot.attempts, 2);
    }

    #[test]
    fn failure_keeps_last_good_data_and_sets_error() {
        let shared = SharedState::new();
        shared.publish_stats_ok(stats(12));
        let first_time = shared.stats().fetched_at;
        shared.publish_stats_err("HTTP 503");
        let snapshot = shared.stats();
        assert_eq!(snapshot.data.as_ref().map(|s| s.total_aircraft), Some(12));
        assert_eq!(snapshot.fetched_at, first_time);
        assert_eq!(snapshot.last_error.as_deref(), Some("HTTP 503"));
        assert_eq!(snapshot.attempts, 2);
    }

    #[test]
    fn wake_without_waker_is_safe() {
        let shared = SharedState::new();
        shared.set_waker(None);
        shared.wake();
    }
}
