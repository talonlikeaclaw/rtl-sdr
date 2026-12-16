//! Shared snapshots, keyed resources, demand signals, and coalesced UI wakeups.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use rust_glass::Waker;
use tokio::sync::watch;

use crate::model::{
    Activity, Aircraft, AircraftProfile, AircraftType, CountryRow, Coverage, Emergency,
    FeedResponse, Polar, Records, Stats, TarAircraftResponse, Today, TypeProfile,
};

/// Maximum number of keyed snapshots kept per resource.
pub const KEYED_CACHE_LIMIT: usize = 8;

/// Classification of a resource snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotStatus {
    /// No fetch has completed yet.
    Loading,
    /// Latest fetch succeeded.
    Connected,
    /// Last good data exists, but the latest fetch failed.
    Stale,
    /// No good data exists and a fetch has failed.
    Offline,
}

impl SnapshotStatus {
    /// Short lowercase label for UI and tests.
    pub fn label(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Connected => "connected",
            Self::Stale => "stale",
            Self::Offline => "offline",
        }
    }
}

/// Aggregate connection state for the header status pill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverallStatus {
    /// Aggregate classification across fixed endpoints.
    pub status: SnapshotStatus,
    /// Whole seconds since the most recent successful fixed-endpoint fetch.
    pub age_secs: Option<u64>,
    /// First current error, if any.
    pub last_error: Option<String>,
}

impl OverallStatus {
    /// Visible status-pill text.
    pub fn pill_text(&self) -> String {
        match self.status {
            SnapshotStatus::Loading => "loading".to_string(),
            SnapshotStatus::Offline => "offline · no data".to_string(),
            SnapshotStatus::Connected => {
                format!("connected · {}s ago", self.age_secs.unwrap_or(0))
            }
            SnapshotStatus::Stale => format!("stale · {}s ago", self.age_secs.unwrap_or(0)),
        }
    }
}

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
    /// Last accepted generation/attempt number.
    pub generation: u64,
}

impl<T> Default for Snapshot<T> {
    fn default() -> Self {
        Self {
            data: None,
            fetched_at: None,
            last_error: None,
            attempts: 0,
            generation: 0,
        }
    }
}

impl<T> Snapshot<T> {
    /// Stores a successful fetch and clears the last error.
    pub fn publish_ok(&mut self, value: T, generation: u64) {
        self.data = Some(value);
        self.fetched_at = Some(Instant::now());
        self.last_error = None;
        self.attempts = self.attempts.saturating_add(1);
        self.generation = generation;
    }

    /// Records a failed fetch without discarding the last good value.
    pub fn publish_err(&mut self, error: String, generation: u64) {
        self.last_error = Some(error);
        self.attempts = self.attempts.saturating_add(1);
        self.generation = generation;
    }

    /// Connected, stale, offline, or loading classification.
    pub fn status(&self) -> SnapshotStatus {
        match (&self.data, &self.last_error) {
            (Some(_), None) => SnapshotStatus::Connected,
            (Some(_), Some(_)) => SnapshotStatus::Stale,
            (None, Some(_)) => SnapshotStatus::Offline,
            (None, None) => SnapshotStatus::Loading,
        }
    }

    /// Whole seconds since the last successful fetch, if any.
    pub fn age_secs(&self, now: Instant) -> Option<u64> {
        self.fetched_at
            .map(|at| now.saturating_duration_since(at).as_secs())
    }
}

/// Keyed snapshots with generations, latest-wins publishing, and a bounded
/// cache. The active key is the only resource the poller should update.
#[derive(Debug)]
pub struct KeyedSnapshots<T> {
    active_key: Option<String>,
    generation: u64,
    snapshots: HashMap<String, Snapshot<T>>,
    order: VecDeque<String>,
}

impl<T> Default for KeyedSnapshots<T> {
    fn default() -> Self {
        Self {
            active_key: None,
            generation: 0,
            snapshots: HashMap::new(),
            order: VecDeque::new(),
        }
    }
}

impl<T> KeyedSnapshots<T> {
    /// Activates a key and returns a new generation when the active key
    /// changes. Re-activating the current key returns `None`, so repeated UI
    /// frames do not restart a fetch.
    pub fn activate(&mut self, key: String) -> Option<u64> {
        if self.active_key.as_deref() == Some(key.as_str()) {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        self.active_key = Some(key.clone());
        if !self.snapshots.contains_key(&key) {
            self.snapshots.insert(key.clone(), Snapshot::default());
        }
        if let Some(pos) = self.order.iter().position(|existing| existing == &key) {
            self.order.remove(pos);
        }
        self.order.push_back(key);
        while self.order.len() > KEYED_CACHE_LIMIT {
            let evict_index = self
                .order
                .iter()
                .position(|existing| self.active_key.as_deref() != Some(existing.as_str()));
            let Some(index) = evict_index else {
                break;
            };
            if let Some(old_key) = self.order.remove(index) {
                self.snapshots.remove(&old_key);
            }
        }
        Some(self.generation)
    }

    /// Clears the active key and invalidates in-flight generations.
    pub fn deactivate(&mut self) -> bool {
        if self.active_key.take().is_some() {
            self.generation = self.generation.wrapping_add(1);
            true
        } else {
            false
        }
    }

    /// Current active key and generation for spawning a demand poller.
    pub fn active_key_generation(&self) -> Option<(String, u64)> {
        self.active_key
            .as_ref()
            .map(|key| (key.clone(), self.generation))
    }

    /// Whether a publish for this key/generation is still current.
    pub fn is_current(&self, key: &str, generation: u64) -> bool {
        self.active_key.as_deref() == Some(key) && self.generation == generation
    }

    /// Publishes a success only if the key/generation is still active.
    pub fn publish_ok(&mut self, key: &str, generation: u64, value: T) -> bool {
        if !self.is_current(key, generation) {
            return false;
        }
        let snapshot = self.snapshots.entry(key.to_string()).or_default();
        snapshot.publish_ok(value, generation);
        true
    }

    /// Publishes an error only if the key/generation is still active.
    pub fn publish_err(&mut self, key: &str, generation: u64, error: String) -> bool {
        if !self.is_current(key, generation) {
            return false;
        }
        let snapshot = self.snapshots.entry(key.to_string()).or_default();
        snapshot.publish_err(error, generation);
        true
    }

    /// Clones the active key and snapshot, if any.
    pub fn active(&self) -> Option<(String, Snapshot<T>)>
    where
        T: Clone,
    {
        let key = self.active_key.as_ref()?;
        let snapshot = self.snapshots.get(key)?;
        Some((key.clone(), snapshot.clone()))
    }

    /// Clones a cached snapshot by key.
    pub fn get(&self, key: &str) -> Option<Snapshot<T>>
    where
        T: Clone,
    {
        self.snapshots.get(key).cloned()
    }

    /// Number of cached keyed snapshots.
    pub fn len(&self) -> usize {
        self.snapshots.len()
    }

    /// Whether the keyed cache is empty.
    pub fn is_empty(&self) -> bool {
        self.snapshots.is_empty()
    }
}

/// Canonical `/api/aircraft` query parameters matching the plane-stats web UI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FleetQuery {
    pub q: Option<String>,
    pub cat: Option<String>,
    pub mil: bool,
    pub today: bool,
    pub new7: bool,
    pub interesting: bool,
    pub privacy: bool,
    pub emergency: bool,
    pub regular: bool,
    pub dormant: bool,
    pub alt_min: Option<u32>,
    pub alt_max: Option<u32>,
    pub country: Option<String>,
    pub sort: Option<String>,
    pub dir: Option<String>,
}

impl FleetQuery {
    /// Encodes the query string in the same order and encoding as the server's
    /// web UI (`plane-stats/src/web.rs::fleet_query`).
    pub fn query_string(&self) -> String {
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        if let Some(q) = self.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            serializer.append_pair("q", q);
        }
        if let Some(cat) = self.cat.as_deref() {
            if matches!(cat, "fixed" | "heli") {
                serializer.append_pair("cat", cat);
            }
        }
        for (name, on) in [
            ("mil", self.mil),
            ("interesting", self.interesting),
            ("privacy", self.privacy),
            ("emergency", self.emergency),
            ("today", self.today),
            ("new7", self.new7),
            ("dormant", self.dormant),
            ("regular", self.regular),
        ] {
            if on {
                serializer.append_pair(name, "1");
            }
        }
        if let Some(value) = self.alt_min {
            serializer.append_pair("alt_min", &value.to_string());
        }
        if let Some(value) = self.alt_max {
            serializer.append_pair("alt_max", &value.to_string());
        }
        if let Some(country) = self.country.as_deref() {
            let upper = country.trim().to_ascii_uppercase();
            if upper.len() == 2 && upper.bytes().all(|byte| byte.is_ascii_alphabetic()) {
                serializer.append_pair("country", &upper);
            }
        }
        if let Some(sort) = self
            .sort
            .as_deref()
            .map(str::trim)
            .filter(|sort| !sort.is_empty())
        {
            serializer.append_pair("sort", sort);
        }
        if let Some(dir) = self
            .dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
        {
            serializer.append_pair("dir", dir);
        }
        serializer.finish()
    }

    /// Stable cache key for this query.
    pub fn key(&self) -> String {
        self.query_string()
    }
}

/// Current UI demand for keyed resources.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Demand {
    /// Fleet screen query, or `None` while Fleet is closed.
    pub fleet: Option<FleetQuery>,
    /// Selected aircraft profile hex, or `None` while closed.
    pub aircraft_profile: Option<String>,
    /// Selected type profile designator, or `None` while closed.
    pub type_profile: Option<String>,
}

impl Demand {
    fn normalized(mut self) -> Self {
        self.aircraft_profile = normalize_key(self.aircraft_profile, false);
        self.type_profile = normalize_key(self.type_profile, true);
        self
    }
}

fn normalize_key(value: Option<String>, uppercase: bool) -> Option<String> {
    let trimmed = value?.trim().to_string();
    if trimmed.is_empty() {
        return None;
    }
    Some(if uppercase {
        trimmed.to_ascii_uppercase()
    } else {
        trimmed.to_ascii_lowercase()
    })
}

/// Snapshot collection shared by pollers and the UI.
#[derive(Debug, Default)]
pub struct Data {
    pub stats: Snapshot<Stats>,
    pub tar_aircraft: Snapshot<TarAircraftResponse>,
    pub live: Snapshot<Vec<Aircraft>>,
    pub feed: Snapshot<FeedResponse>,
    pub today: Snapshot<Today>,
    pub emergencies: Snapshot<Vec<Emergency>>,
    pub activity: Snapshot<Activity>,
    pub records: Snapshot<Records>,
    pub coverage: Snapshot<Coverage>,
    pub polar: Snapshot<Polar>,
    pub types: Snapshot<Vec<AircraftType>>,
    pub countries: Snapshot<Vec<CountryRow>>,
    pub fleet: KeyedSnapshots<Vec<Aircraft>>,
    pub profile: KeyedSnapshots<AircraftProfile>,
    pub type_profile: KeyedSnapshots<TypeProfile>,
}

#[derive(Debug, Default)]
struct WakeState {
    pending: bool,
    requests: u64,
    waker: Option<Waker>,
}

struct Inner {
    data: RwLock<Data>,
    wake: Mutex<WakeState>,
    demand_tx: watch::Sender<Demand>,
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

macro_rules! fixed_resource_methods {
    ($field:ident, $ty:ty, $ok:ident, $err:ident) => {
        #[doc = concat!("Returns a copy of the ", stringify!($field), " snapshot.")]
        pub fn $field(&self) -> Snapshot<$ty> {
            self.inner
                .data
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .$field
                .clone()
        }

        #[doc = concat!("Publishes a successful ", stringify!($field), " fetch.")]
        pub fn $ok(&self, value: $ty) {
            {
                let mut data = self.inner.data.write().unwrap_or_else(|e| e.into_inner());
                let generation = data.$field.generation.wrapping_add(1);
                data.$field.publish_ok(value, generation);
            }
            self.wake();
        }

        #[doc = concat!("Publishes a failed ", stringify!($field), " fetch.")]
        pub fn $err(&self, error: impl Into<String>) {
            {
                let mut data = self.inner.data.write().unwrap_or_else(|e| e.into_inner());
                let generation = data.$field.generation.wrapping_add(1);
                data.$field.publish_err(error.into(), generation);
            }
            self.wake();
        }
    };
}

macro_rules! keyed_resource_methods {
    (
        $field:ident,
        $ty:ty,
        $get:ident,
        $get_for:ident,
        $active:ident,
        $ok:ident,
        $err:ident
    ) => {
        #[doc = concat!("Active ", stringify!($field), " key and generation.")]
        pub fn $active(&self) -> Option<(String, u64)> {
            self.inner
                .data
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .$field
                .active_key_generation()
        }

        #[doc = concat!("Clones the active ", stringify!($field), " snapshot.")]
        pub fn $get(&self) -> Option<(String, Snapshot<$ty>)> {
            self.inner
                .data
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .$field
                .active()
        }

        #[doc = concat!("Clones a cached ", stringify!($field), " snapshot by key.")]
        pub fn $get_for(&self, key: &str) -> Option<Snapshot<$ty>> {
            self.inner
                .data
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .$field
                .get(key)
        }

        #[doc = concat!("Publishes a successful ", stringify!($field), " fetch if still current.")]
        pub fn $ok(&self, key: &str, generation: u64, value: $ty) -> bool {
            let accepted = self
                .inner
                .data
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .$field
                .publish_ok(key, generation, value);
            if accepted {
                self.wake();
            }
            accepted
        }

        #[doc = concat!("Publishes a failed ", stringify!($field), " fetch if still current.")]
        pub fn $err(&self, key: &str, generation: u64, error: impl Into<String>) -> bool {
            let accepted = self
                .inner
                .data
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .$field
                .publish_err(key, generation, error.into());
            if accepted {
                self.wake();
            }
            accepted
        }
    };
}

impl SharedState {
    /// Creates an empty shared state.
    pub fn new() -> Self {
        let (demand_tx, _) = watch::channel(Demand::default());
        Self {
            inner: Arc::new(Inner {
                data: RwLock::new(Data::default()),
                wake: Mutex::new(WakeState::default()),
                demand_tx,
            }),
        }
    }

    /// Aggregate status across all fixed endpoints.
    ///
    /// * Loading when no endpoint has data or errors yet.
    /// * Offline when no endpoint has data and at least one failed.
    /// * Stale when some data exists and any endpoint is stale or offline.
    /// * Connected otherwise.
    pub fn overall_status(&self, now: Instant) -> OverallStatus {
        let data = self.inner.data.read().unwrap_or_else(|e| e.into_inner());
        let statuses = [
            data.stats.status(),
            data.tar_aircraft.status(),
            data.live.status(),
            data.feed.status(),
            data.today.status(),
            data.emergencies.status(),
            data.activity.status(),
            data.records.status(),
            data.coverage.status(),
            data.polar.status(),
            data.types.status(),
            data.countries.status(),
        ];
        let any_data = statuses
            .iter()
            .any(|status| matches!(status, SnapshotStatus::Connected | SnapshotStatus::Stale));
        let any_failure = statuses
            .iter()
            .any(|status| matches!(status, SnapshotStatus::Stale | SnapshotStatus::Offline));
        let status = if !any_data {
            if any_failure {
                SnapshotStatus::Offline
            } else {
                SnapshotStatus::Loading
            }
        } else if any_failure {
            SnapshotStatus::Stale
        } else {
            SnapshotStatus::Connected
        };
        let fetched_at = [
            data.stats.fetched_at,
            data.tar_aircraft.fetched_at,
            data.live.fetched_at,
            data.feed.fetched_at,
            data.today.fetched_at,
            data.emergencies.fetched_at,
            data.activity.fetched_at,
            data.records.fetched_at,
            data.coverage.fetched_at,
            data.polar.fetched_at,
            data.types.fetched_at,
            data.countries.fetched_at,
        ]
        .into_iter()
        .flatten()
        .max();
        let age_secs = fetched_at.map(|at| now.saturating_duration_since(at).as_secs());
        let last_error = [
            &data.stats.last_error,
            &data.tar_aircraft.last_error,
            &data.live.last_error,
            &data.feed.last_error,
            &data.today.last_error,
            &data.emergencies.last_error,
            &data.activity.last_error,
            &data.records.last_error,
            &data.coverage.last_error,
            &data.polar.last_error,
            &data.types.last_error,
            &data.countries.last_error,
        ]
        .into_iter()
        .find_map(Clone::clone);
        OverallStatus {
            status,
            age_secs,
            last_error,
        }
    }

    /// Current UI demand.
    pub fn demand(&self) -> Demand {
        self.inner.demand_tx.borrow().clone()
    }

    /// Receiver for poller demand changes.
    pub fn demand_receiver(&self) -> watch::Receiver<Demand> {
        self.inner.demand_tx.subscribe()
    }

    /// Replaces the UI demand atomically with keyed resource activation.
    /// Returns `false` when the normalized demand did not change.
    pub fn set_demand(&self, demand: Demand) -> bool {
        let new = demand.normalized();
        let old = self.demand();
        if old == new {
            return false;
        }
        {
            let mut data = self.inner.data.write().unwrap_or_else(|e| e.into_inner());
            if old.fleet != new.fleet {
                match &new.fleet {
                    Some(query) => {
                        data.fleet.activate(query.key());
                    }
                    None => {
                        data.fleet.deactivate();
                    }
                }
            }
            if old.aircraft_profile != new.aircraft_profile {
                match &new.aircraft_profile {
                    Some(hex) => {
                        data.profile.activate(hex.clone());
                    }
                    None => {
                        data.profile.deactivate();
                    }
                }
            }
            if old.type_profile != new.type_profile {
                match &new.type_profile {
                    Some(code) => {
                        data.type_profile.activate(code.clone());
                    }
                    None => {
                        data.type_profile.deactivate();
                    }
                }
            }
        }
        self.inner.demand_tx.send_replace(new);
        true
    }

    /// Sets the Fleet screen demand.
    pub fn set_fleet(&self, fleet: Option<FleetQuery>) -> bool {
        let mut demand = self.demand();
        demand.fleet = fleet;
        self.set_demand(demand)
    }

    /// Selects the aircraft profile hex, or clears it with `None`.
    pub fn set_aircraft_profile(&self, hex: Option<String>) -> bool {
        let mut demand = self.demand();
        demand.aircraft_profile = hex;
        self.set_demand(demand)
    }

    /// Selects the type profile designator, or clears it with `None`.
    pub fn set_type_profile(&self, code: Option<String>) -> bool {
        let mut demand = self.demand();
        demand.type_profile = code;
        self.set_demand(demand)
    }

    fixed_resource_methods!(stats, Stats, publish_stats_ok, publish_stats_err);
    fixed_resource_methods!(
        tar_aircraft,
        TarAircraftResponse,
        publish_tar_aircraft_ok,
        publish_tar_aircraft_err
    );
    fixed_resource_methods!(live, Vec<Aircraft>, publish_live_ok, publish_live_err);
    fixed_resource_methods!(feed, FeedResponse, publish_feed_ok, publish_feed_err);
    fixed_resource_methods!(today, Today, publish_today_ok, publish_today_err);
    fixed_resource_methods!(
        emergencies,
        Vec<Emergency>,
        publish_emergencies_ok,
        publish_emergencies_err
    );
    fixed_resource_methods!(
        activity,
        Activity,
        publish_activity_ok,
        publish_activity_err
    );
    fixed_resource_methods!(records, Records, publish_records_ok, publish_records_err);
    fixed_resource_methods!(
        coverage,
        Coverage,
        publish_coverage_ok,
        publish_coverage_err
    );
    fixed_resource_methods!(polar, Polar, publish_polar_ok, publish_polar_err);
    fixed_resource_methods!(
        types,
        Vec<AircraftType>,
        publish_types_ok,
        publish_types_err
    );
    fixed_resource_methods!(
        countries,
        Vec<CountryRow>,
        publish_countries_ok,
        publish_countries_err
    );

    keyed_resource_methods!(
        fleet,
        Vec<Aircraft>,
        fleet,
        fleet_for,
        fleet_active,
        publish_fleet_ok,
        publish_fleet_err
    );
    keyed_resource_methods!(
        profile,
        AircraftProfile,
        aircraft_profile,
        aircraft_profile_for,
        aircraft_profile_active,
        publish_profile_ok,
        publish_profile_err
    );
    keyed_resource_methods!(
        type_profile,
        TypeProfile,
        type_profile,
        type_profile_for,
        type_profile_active,
        publish_type_profile_ok,
        publish_type_profile_err
    );

    /// Stores the window waker. Headless mode passes `None`.
    pub fn set_waker(&self, waker: Option<Waker>) {
        self.inner
            .wake
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .waker = waker;
    }

    /// Requests a redraw if one is not already pending.
    ///
    /// Multiple publishes between UI frames coalesce into one wake request.
    pub fn wake(&self) {
        let waker = {
            let mut state = self.inner.wake.lock().unwrap_or_else(|e| e.into_inner());
            if state.pending {
                return;
            }
            state.pending = true;
            state.requests = state.requests.saturating_add(1);
            state.waker.clone()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Clears the pending wake flag at the start of a UI frame.
    pub fn acknowledge_frame(&self) {
        self.inner
            .wake
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pending = false;
    }

    /// Number of coalesced wake requests issued. Useful for diagnostics/tests.
    pub fn wake_requests(&self) -> u64 {
        self.inner
            .wake
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .requests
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
    fn initial_snapshot_is_empty_and_loading() {
        let shared = SharedState::new();
        let snapshot = shared.stats();
        assert!(snapshot.data.is_none());
        assert!(snapshot.fetched_at.is_none());
        assert!(snapshot.last_error.is_none());
        assert_eq!(snapshot.attempts, 0);
        assert_eq!(snapshot.generation, 0);
        assert_eq!(snapshot.status(), SnapshotStatus::Loading);
        assert_eq!(snapshot.status().label(), "loading");
    }

    #[test]
    fn success_sets_data_time_and_clears_error() {
        let shared = SharedState::new();
        shared.publish_stats_err("network error");
        assert_eq!(shared.stats().status(), SnapshotStatus::Offline);
        shared.publish_stats_ok(stats(10));
        let snapshot = shared.stats();
        assert_eq!(snapshot.data.as_ref().map(|s| s.total_aircraft), Some(10));
        assert!(snapshot.fetched_at.is_some());
        assert!(snapshot.last_error.is_none());
        assert_eq!(snapshot.attempts, 2);
        assert_eq!(snapshot.generation, 2);
        assert_eq!(snapshot.status(), SnapshotStatus::Connected);
    }

    #[test]
    fn failure_keeps_last_good_data_and_marks_stale() {
        let shared = SharedState::new();
        shared.publish_stats_ok(stats(12));
        let first_time = shared.stats().fetched_at;
        shared.publish_stats_err("HTTP 503");
        let snapshot = shared.stats();
        assert_eq!(snapshot.data.as_ref().map(|s| s.total_aircraft), Some(12));
        assert_eq!(snapshot.fetched_at, first_time);
        assert_eq!(snapshot.last_error.as_deref(), Some("HTTP 503"));
        assert_eq!(snapshot.attempts, 2);
        assert_eq!(snapshot.generation, 2);
        assert_eq!(snapshot.status(), SnapshotStatus::Stale);
        assert_eq!(snapshot.status().label(), "stale");
    }

    #[test]
    fn overall_status_covers_loading_connected_stale_and_offline() {
        let shared = SharedState::new();
        let now = Instant::now();
        let status = shared.overall_status(now);
        assert_eq!(status.status, SnapshotStatus::Loading);
        assert_eq!(status.age_secs, None);
        assert_eq!(status.pill_text(), "loading");

        shared.publish_stats_ok(stats(10));
        let status = shared.overall_status(now);
        assert_eq!(status.status, SnapshotStatus::Connected);
        assert_eq!(status.age_secs, Some(0));
        assert_eq!(status.pill_text(), "connected · 0s ago");

        shared.publish_stats_err("HTTP 503");
        let status = shared.overall_status(now);
        assert_eq!(status.status, SnapshotStatus::Stale);
        assert_eq!(status.last_error.as_deref(), Some("HTTP 503"));
        assert_eq!(status.pill_text(), "stale · 0s ago");

        let offline = SharedState::new();
        offline.publish_stats_err("request failed");
        let status = offline.overall_status(now);
        assert_eq!(status.status, SnapshotStatus::Offline);
        assert_eq!(status.age_secs, None);
        assert_eq!(status.pill_text(), "offline · no data");
    }

    #[test]
    fn wake_without_waker_is_safe_and_coalesces_until_acknowledged() {
        let shared = SharedState::new();
        shared.set_waker(None);
        shared.wake();
        shared.wake();
        shared.wake();
        assert_eq!(shared.wake_requests(), 1);
        shared.acknowledge_frame();
        shared.wake();
        assert_eq!(shared.wake_requests(), 2);
    }

    #[test]
    fn keyed_snapshots_enforce_generations_latest_wins_and_deactivation() {
        let mut cache: KeyedSnapshots<Vec<Aircraft>> = KeyedSnapshots::default();
        assert_eq!(cache.activate("q=old".into()), Some(1));
        assert_eq!(cache.activate("q=old".into()), None, "same key is a no-op");
        assert_eq!(cache.activate("q=new".into()), Some(2));
        assert_eq!(cache.active_key_generation(), Some(("q=new".into(), 2)));

        let old_result = vec![Aircraft {
            hex: "old".into(),
            ..Aircraft::default()
        }];
        assert!(!cache.publish_ok("q=old", 1, old_result));
        let new_result = vec![Aircraft {
            hex: "new".into(),
            ..Aircraft::default()
        }];
        assert!(cache.publish_ok("q=new", 2, new_result));
        assert_eq!(
            cache
                .get("q=new")
                .unwrap()
                .data
                .unwrap()
                .first()
                .unwrap()
                .hex,
            "new"
        );
        assert!(cache.get("q=old").unwrap().data.is_none());

        assert!(cache.deactivate());
        assert!(!cache.deactivate());
        assert!(!cache.publish_ok("q=new", 2, vec![]));
        assert!(cache.active().is_none());
        assert!(cache.get("q=new").is_some(), "cache survives deactivation");
    }

    #[test]
    fn keyed_cache_is_bounded_and_keeps_active_key() {
        let mut cache: KeyedSnapshots<u64> = KeyedSnapshots::default();
        for index in 0..(KEYED_CACHE_LIMIT + 3) {
            let key = format!("k{index}");
            assert!(cache.activate(key).is_some());
        }
        assert_eq!(cache.len(), KEYED_CACHE_LIMIT);
        assert!(cache.get(&format!("k{}", KEYED_CACHE_LIMIT + 2)).is_some());
        assert!(cache.get("k0").is_none());
    }

    #[test]
    fn fleet_query_matches_web_order_and_encoding() {
        let query = FleetQuery {
            q: Some(" air canada ".into()),
            cat: Some("fixed".into()),
            mil: true,
            today: true,
            new7: true,
            interesting: true,
            privacy: true,
            emergency: true,
            regular: true,
            dormant: true,
            alt_min: Some(1000),
            alt_max: Some(40_000),
            country: Some(" ca ".into()),
            sort: Some("max_alt".into()),
            dir: Some("desc".into()),
        };
        assert_eq!(
            query.query_string(),
            "q=air+canada&cat=fixed&mil=1&interesting=1&privacy=1&emergency=1&today=1&new7=1&dormant=1&regular=1&alt_min=1000&alt_max=40000&country=CA&sort=max_alt&dir=desc"
        );
        assert_eq!(query.key(), query.query_string());
    }

    #[test]
    fn demand_normalizes_keys_activates_resources_and_deduplicates() {
        let shared = SharedState::new();
        let demand = Demand {
            fleet: Some(FleetQuery {
                q: Some("  test  ".into()),
                ..FleetQuery::default()
            }),
            aircraft_profile: Some(" ABC123 ".into()),
            type_profile: Some(" crj9 ".into()),
        };
        assert!(shared.set_demand(demand.clone()));
        assert_eq!(shared.demand().aircraft_profile.as_deref(), Some("abc123"));
        assert_eq!(shared.demand().type_profile.as_deref(), Some("CRJ9"));
        assert_eq!(shared.fleet_active(), Some(("q=test".into(), 1)));
        assert_eq!(shared.aircraft_profile_active(), Some(("abc123".into(), 1)));
        assert_eq!(shared.type_profile_active(), Some(("CRJ9".into(), 1)));
        assert!(!shared.set_demand(demand), "unchanged demand is ignored");

        assert!(shared.set_aircraft_profile(None));
        assert_eq!(shared.aircraft_profile_active(), None);
        assert_eq!(shared.type_profile_active(), Some(("CRJ9".into(), 1)));
    }
}
