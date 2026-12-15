//! Poll schedule, backoff, endpoint URLs, and the async poller runtime.

use std::time::{Duration, Instant};

use reqwest::Client;
use tokio::task::{AbortHandle, JoinHandle, JoinSet};
use url::Url;

use crate::config::PollConfig;
use crate::model::{
    Activity, Aircraft, AircraftProfile, AircraftType, CountryRow, Coverage, Emergency,
    FeedResponse, Polar, Records, Stats, TarAircraftResponse, Today, TypeProfile,
};
use crate::net::{fetch_json, FetchError};
use crate::state::{Demand, FleetQuery, SharedState};

/// Fixed endpoints polled without UI demand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FixedResource {
    Stats,
    Live,
    Feed,
    Today,
    Emergencies,
    Activity,
    Records,
    Coverage,
    Polar,
    Types,
    Countries,
    TarAircraft,
}

impl FixedResource {
    /// Every fixed endpoint, including tar1090 live feed.
    pub const ALL: [Self; 12] = [
        Self::Stats,
        Self::Live,
        Self::Feed,
        Self::Today,
        Self::Emergencies,
        Self::Activity,
        Self::Records,
        Self::Coverage,
        Self::Polar,
        Self::Types,
        Self::Countries,
        Self::TarAircraft,
    ];

    /// Short stable name for logs.
    pub fn name(self) -> &'static str {
        match self {
            Self::Stats => "stats",
            Self::Live => "live",
            Self::Feed => "feed",
            Self::Today => "today",
            Self::Emergencies => "emergencies",
            Self::Activity => "activity",
            Self::Records => "records",
            Self::Coverage => "coverage",
            Self::Polar => "polar",
            Self::Types => "types",
            Self::Countries => "countries",
            Self::TarAircraft => "tar_aircraft",
        }
    }

    /// Relative path under the source base URL.
    pub fn path(self) -> &'static str {
        match self {
            Self::Stats => "api/stats",
            Self::Live => "api/live",
            Self::Feed => "api/feed",
            Self::Today => "api/today",
            Self::Emergencies => "api/emergencies",
            Self::Activity => "api/activity",
            Self::Records => "api/records",
            Self::Coverage => "api/coverage",
            Self::Polar => "api/polar",
            Self::Types => "api/types",
            Self::Countries => "api/countries",
            Self::TarAircraft => "data/aircraft.json",
        }
    }

    /// Whether the resource belongs to the tar1090 base URL.
    pub fn is_tar1090(self) -> bool {
        matches!(self, Self::TarAircraft)
    }

    /// Poll interval from configuration.
    pub fn interval(self, config: &PollConfig) -> Duration {
        match self {
            Self::Stats | Self::Feed | Self::Today | Self::Emergencies => config.slow,
            Self::Live => config.fast,
            Self::Activity
            | Self::Records
            | Self::Coverage
            | Self::Polar
            | Self::Types
            | Self::Countries => config.idle,
            Self::TarAircraft => config.live,
        }
    }

    /// Request timeout from configuration.
    pub fn timeout(self, config: &PollConfig) -> Duration {
        match self {
            Self::Live | Self::TarAircraft => config.live_timeout,
            _ => config.slow_timeout,
        }
    }
}

/// Base URLs for the two Pi APIs.
#[derive(Debug, Clone)]
pub struct EndpointUrls {
    pub plane_stats: Url,
    pub tar1090: Url,
}

impl EndpointUrls {
    /// Creates endpoint URLs from validated bases.
    pub fn new(plane_stats: Url, tar1090: Url) -> Self {
        Self {
            plane_stats,
            tar1090,
        }
    }

    /// Fixed endpoint URL.
    pub fn fixed(&self, resource: FixedResource) -> Result<Url, String> {
        let base = if resource.is_tar1090() {
            &self.tar1090
        } else {
            &self.plane_stats
        };
        let mut url = base
            .join(resource.path())
            .map_err(|error| format!("build {} URL: {error}", resource.name()))?;
        if resource == FixedResource::Emergencies {
            url.set_query(Some("limit=20"));
        }
        Ok(url)
    }

    /// Fleet list URL with canonical server-side query parameters.
    pub fn fleet(&self, query: &FleetQuery) -> Result<Url, String> {
        let mut url = with_segments(&self.plane_stats, &["api", "aircraft"])?;
        let query_string = query.query_string();
        if !query_string.is_empty() {
            url.set_query(Some(&query_string));
        }
        Ok(url)
    }

    /// Aircraft profile URL.
    pub fn aircraft_profile(&self, hex: &str) -> Result<Url, String> {
        with_segments(&self.plane_stats, &["api", "aircraft", hex])
    }

    /// Type profile URL.
    pub fn type_profile(&self, code: &str) -> Result<Url, String> {
        with_segments(&self.plane_stats, &["api", "type", code])
    }
}

fn with_segments(base: &Url, segments: &[&str]) -> Result<Url, String> {
    let mut url = base.clone();
    {
        let mut path = url
            .path_segments_mut()
            .map_err(|_| format!("base URL cannot accept path segments: {base}"))?;
        path.pop_if_empty();
        for segment in segments {
            path.push(segment);
        }
    }
    Ok(url)
}

/// Per-resource timing and exponential backoff state.
///
/// `now` is passed in, so unit tests drive it with a manual clock.
#[derive(Debug, Clone)]
pub struct ResourceSchedule {
    base_interval: Duration,
    timeout: Duration,
    backoff_cap: Duration,
    failures: u32,
    next_due: Instant,
}

impl ResourceSchedule {
    /// Starts immediately at `now`.
    pub fn new(
        base_interval: Duration,
        timeout: Duration,
        backoff_cap: Duration,
        now: Instant,
    ) -> Self {
        let base_interval = base_interval.max(Duration::from_millis(1));
        let backoff_cap = backoff_cap.max(base_interval);
        Self {
            base_interval,
            timeout,
            backoff_cap,
            failures: 0,
            next_due: now,
        }
    }

    /// When the next attempt is due.
    pub fn next_due(&self) -> Instant {
        self.next_due
    }

    /// Request timeout for this resource.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Consecutive failure count.
    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// Whether an attempt is due at `now`.
    pub fn is_due(&self, now: Instant) -> bool {
        now >= self.next_due
    }

    /// Time remaining until the next attempt.
    pub fn delay_until(&self, now: Instant) -> Duration {
        self.next_due.saturating_duration_since(now)
    }

    /// Updates next due time after a success or failure.
    ///
    /// Success restores the base interval and resets failures. Each failure
    /// doubles the delay (`2× base`, `4× base`, ...), capped at `backoff_cap`.
    pub fn on_result(&mut self, success: bool, now: Instant) {
        if success {
            self.failures = 0;
            self.next_due = now + self.base_interval;
            return;
        }
        self.failures = self.failures.saturating_add(1);
        let shift = self.failures.min(31);
        let factor = 1u32.checked_shl(shift).unwrap_or(u32::MAX);
        let delay = self
            .base_interval
            .saturating_mul(factor)
            .min(self.backoff_cap);
        self.next_due = now + delay;
    }

    /// Resets failures and schedules immediately.
    pub fn reset_immediate(&mut self, now: Instant) {
        self.failures = 0;
        self.next_due = now;
    }
}

macro_rules! fetch_and_publish {
    ($shared:expr, $client:expr, $url:expr, $timeout:expr, $ty:ty, $ok:ident, $err:ident) => {{
        match fetch_json::<$ty>($client, $url, $timeout).await {
            Ok(value) => {
                $shared.$ok(value);
                Ok(())
            }
            Err(error) => {
                $shared.$err(error.short.clone());
                Err(error)
            }
        }
    }};
}

async fn poll_fixed_once(
    shared: &SharedState,
    client: &Client,
    url: &Url,
    resource: FixedResource,
    timeout: Duration,
) -> Result<(), FetchError> {
    match resource {
        FixedResource::Stats => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Stats,
                publish_stats_ok,
                publish_stats_err
            )
        }
        FixedResource::Live => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Vec<Aircraft>,
                publish_live_ok,
                publish_live_err
            )
        }
        FixedResource::Feed => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                FeedResponse,
                publish_feed_ok,
                publish_feed_err
            )
        }
        FixedResource::Today => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Today,
                publish_today_ok,
                publish_today_err
            )
        }
        FixedResource::Emergencies => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Vec<Emergency>,
                publish_emergencies_ok,
                publish_emergencies_err
            )
        }
        FixedResource::Activity => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Activity,
                publish_activity_ok,
                publish_activity_err
            )
        }
        FixedResource::Records => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Records,
                publish_records_ok,
                publish_records_err
            )
        }
        FixedResource::Coverage => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Coverage,
                publish_coverage_ok,
                publish_coverage_err
            )
        }
        FixedResource::Polar => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Polar,
                publish_polar_ok,
                publish_polar_err
            )
        }
        FixedResource::Types => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Vec<AircraftType>,
                publish_types_ok,
                publish_types_err
            )
        }
        FixedResource::Countries => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                Vec<CountryRow>,
                publish_countries_ok,
                publish_countries_err
            )
        }
        FixedResource::TarAircraft => {
            fetch_and_publish!(
                shared,
                client,
                url,
                timeout,
                TarAircraftResponse,
                publish_tar_aircraft_ok,
                publish_tar_aircraft_err
            )
        }
    }
}

async fn run_fixed_loop(
    shared: SharedState,
    client: Client,
    urls: EndpointUrls,
    resource: FixedResource,
    config: PollConfig,
) {
    let url = match urls.fixed(resource) {
        Ok(url) => url,
        Err(detail) => {
            tracing::error!(resource = resource.name(), error = %detail, "invalid fixed endpoint URL");
            match resource {
                FixedResource::Stats => shared.publish_stats_err("invalid URL"),
                FixedResource::Live => shared.publish_live_err("invalid URL"),
                FixedResource::Feed => shared.publish_feed_err("invalid URL"),
                FixedResource::Today => shared.publish_today_err("invalid URL"),
                FixedResource::Emergencies => shared.publish_emergencies_err("invalid URL"),
                FixedResource::Activity => shared.publish_activity_err("invalid URL"),
                FixedResource::Records => shared.publish_records_err("invalid URL"),
                FixedResource::Coverage => shared.publish_coverage_err("invalid URL"),
                FixedResource::Polar => shared.publish_polar_err("invalid URL"),
                FixedResource::Types => shared.publish_types_err("invalid URL"),
                FixedResource::Countries => shared.publish_countries_err("invalid URL"),
                FixedResource::TarAircraft => shared.publish_tar_aircraft_err("invalid URL"),
            }
            return;
        }
    };
    let mut schedule = ResourceSchedule::new(
        resource.interval(&config),
        resource.timeout(&config),
        config.backoff_cap,
        Instant::now(),
    );
    loop {
        let delay = schedule.delay_until(Instant::now());
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let started = Instant::now();
        let result = poll_fixed_once(&shared, &client, &url, resource, schedule.timeout()).await;
        match result {
            Ok(()) => {
                tracing::debug!(
                    resource = resource.name(),
                    url = %url,
                    ms = started.elapsed().as_millis(),
                    "fetch ok"
                );
                schedule.on_result(true, Instant::now());
            }
            Err(error) => {
                tracing::warn!(
                    resource = resource.name(),
                    url = %url,
                    error = %error.detail,
                    "fetch failed"
                );
                schedule.on_result(false, Instant::now());
            }
        }
    }
}

async fn run_fleet_loop(
    shared: SharedState,
    client: Client,
    urls: EndpointUrls,
    query: FleetQuery,
    key: String,
    generation: u64,
    config: PollConfig,
) {
    let url = match urls.fleet(&query) {
        Ok(url) => url,
        Err(detail) => {
            shared.publish_fleet_err(&key, generation, "invalid URL");
            tracing::error!(key = %key, error = %detail, "invalid fleet URL");
            return;
        }
    };
    let mut schedule = ResourceSchedule::new(
        config.fast,
        config.slow_timeout,
        config.backoff_cap,
        Instant::now(),
    );
    loop {
        let delay = schedule.delay_until(Instant::now());
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let started = Instant::now();
        match fetch_json::<Vec<Aircraft>>(&client, &url, schedule.timeout()).await {
            Ok(value) => {
                let accepted = shared.publish_fleet_ok(&key, generation, value);
                if !accepted {
                    tracing::debug!(key = %key, "ignored stale fleet result");
                    return;
                }
                tracing::debug!(
                    resource = "fleet",
                    url = %url,
                    ms = started.elapsed().as_millis(),
                    "fetch ok"
                );
                schedule.on_result(true, Instant::now());
            }
            Err(error) => {
                let accepted = shared.publish_fleet_err(&key, generation, error.short.clone());
                if !accepted {
                    tracing::debug!(key = %key, "ignored stale fleet error");
                    return;
                }
                tracing::warn!(resource = "fleet", url = %url, error = %error.detail, "fetch failed");
                schedule.on_result(false, Instant::now());
            }
        }
    }
}

async fn run_profile_loop(
    shared: SharedState,
    client: Client,
    urls: EndpointUrls,
    key: String,
    generation: u64,
    config: PollConfig,
) {
    let url = match urls.aircraft_profile(&key) {
        Ok(url) => url,
        Err(detail) => {
            shared.publish_profile_err(&key, generation, "invalid URL");
            tracing::error!(key = %key, error = %detail, "invalid aircraft profile URL");
            return;
        }
    };
    let mut schedule = ResourceSchedule::new(
        config.idle,
        config.slow_timeout,
        config.backoff_cap,
        Instant::now(),
    );
    loop {
        let delay = schedule.delay_until(Instant::now());
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let started = Instant::now();
        match fetch_json::<AircraftProfile>(&client, &url, schedule.timeout()).await {
            Ok(value) => {
                if !shared.publish_profile_ok(&key, generation, value) {
                    tracing::debug!(key = %key, "ignored stale aircraft profile result");
                    return;
                }
                tracing::debug!(
                    resource = "aircraft_profile",
                    url = %url,
                    ms = started.elapsed().as_millis(),
                    "fetch ok"
                );
                schedule.on_result(true, Instant::now());
            }
            Err(error) => {
                if !shared.publish_profile_err(&key, generation, error.short.clone()) {
                    tracing::debug!(key = %key, "ignored stale aircraft profile error");
                    return;
                }
                tracing::warn!(resource = "aircraft_profile", url = %url, error = %error.detail, "fetch failed");
                schedule.on_result(false, Instant::now());
            }
        }
    }
}

async fn run_type_loop(
    shared: SharedState,
    client: Client,
    urls: EndpointUrls,
    key: String,
    generation: u64,
    config: PollConfig,
) {
    let url = match urls.type_profile(&key) {
        Ok(url) => url,
        Err(detail) => {
            shared.publish_type_profile_err(&key, generation, "invalid URL");
            tracing::error!(key = %key, error = %detail, "invalid type profile URL");
            return;
        }
    };
    let mut schedule = ResourceSchedule::new(
        config.idle,
        config.slow_timeout,
        config.backoff_cap,
        Instant::now(),
    );
    loop {
        let delay = schedule.delay_until(Instant::now());
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let started = Instant::now();
        match fetch_json::<TypeProfile>(&client, &url, schedule.timeout()).await {
            Ok(value) => {
                if !shared.publish_type_profile_ok(&key, generation, value) {
                    tracing::debug!(key = %key, "ignored stale type profile result");
                    return;
                }
                tracing::debug!(
                    resource = "type_profile",
                    url = %url,
                    ms = started.elapsed().as_millis(),
                    "fetch ok"
                );
                schedule.on_result(true, Instant::now());
            }
            Err(error) => {
                if !shared.publish_type_profile_err(&key, generation, error.short.clone()) {
                    tracing::debug!(key = %key, "ignored stale type profile error");
                    return;
                }
                tracing::warn!(resource = "type_profile", url = %url, error = %error.detail, "fetch failed");
                schedule.on_result(false, Instant::now());
            }
        }
    }
}

#[derive(Default)]
struct DemandTasks {
    fleet: Option<(String, u64, AbortHandle)>,
    profile: Option<(String, u64, AbortHandle)>,
    type_profile: Option<(String, u64, AbortHandle)>,
}

impl DemandTasks {
    fn apply(
        &mut self,
        shared: &SharedState,
        client: &Client,
        urls: &EndpointUrls,
        config: &PollConfig,
        demand: &Demand,
        tasks: &mut JoinSet<()>,
    ) {
        if let Some(query) = &demand.fleet {
            if let Some((active_key, generation)) = shared.fleet_active() {
                let changed = self
                    .fleet
                    .as_ref()
                    .map(|(key, current_generation, _)| {
                        key != &active_key || *current_generation != generation
                    })
                    .unwrap_or(true);
                if changed {
                    if let Some((_, _, handle)) = self.fleet.take() {
                        handle.abort();
                    }
                    let handle = tasks.spawn(run_fleet_loop(
                        shared.clone(),
                        client.clone(),
                        urls.clone(),
                        query.clone(),
                        active_key.clone(),
                        generation,
                        config.clone(),
                    ));
                    self.fleet = Some((active_key, generation, handle));
                }
            }
        } else if let Some((_, _, handle)) = self.fleet.take() {
            handle.abort();
        }

        if demand.aircraft_profile.is_some() {
            if let Some((active_key, generation)) = shared.aircraft_profile_active() {
                let changed = self
                    .profile
                    .as_ref()
                    .map(|(key, current_generation, _)| {
                        key != &active_key || *current_generation != generation
                    })
                    .unwrap_or(true);
                if changed {
                    if let Some((_, _, handle)) = self.profile.take() {
                        handle.abort();
                    }
                    let handle = tasks.spawn(run_profile_loop(
                        shared.clone(),
                        client.clone(),
                        urls.clone(),
                        active_key.clone(),
                        generation,
                        config.clone(),
                    ));
                    self.profile = Some((active_key, generation, handle));
                }
            }
        } else if let Some((_, _, handle)) = self.profile.take() {
            handle.abort();
        }

        if demand.type_profile.is_some() {
            if let Some((active_key, generation)) = shared.type_profile_active() {
                let changed = self
                    .type_profile
                    .as_ref()
                    .map(|(key, current_generation, _)| {
                        key != &active_key || *current_generation != generation
                    })
                    .unwrap_or(true);
                if changed {
                    if let Some((_, _, handle)) = self.type_profile.take() {
                        handle.abort();
                    }
                    let handle = tasks.spawn(run_type_loop(
                        shared.clone(),
                        client.clone(),
                        urls.clone(),
                        active_key.clone(),
                        generation,
                        config.clone(),
                    ));
                    self.type_profile = Some((active_key, generation, handle));
                }
            }
        } else if let Some((_, _, handle)) = self.type_profile.take() {
            handle.abort();
        }
    }
}

async fn run_poller(shared: SharedState, client: Client, urls: EndpointUrls, config: PollConfig) {
    let mut tasks: JoinSet<()> = JoinSet::new();
    for resource in FixedResource::ALL {
        tasks.spawn(run_fixed_loop(
            shared.clone(),
            client.clone(),
            urls.clone(),
            resource,
            config.clone(),
        ));
    }

    let mut demand_rx = shared.demand_receiver();
    let initial = demand_rx.borrow().clone();
    let mut demand_tasks = DemandTasks::default();
    demand_tasks.apply(&shared, &client, &urls, &config, &initial, &mut tasks);

    loop {
        tokio::select! {
            changed = demand_rx.changed() => {
                if changed.is_err() {
                    break;
                }
                let demand = demand_rx.borrow_and_update().clone();
                demand_tasks.apply(&shared, &client, &urls, &config, &demand, &mut tasks);
            }
            joined = tasks.join_next(), if !tasks.is_empty() => {
                match joined {
                    Some(Ok(())) => {}
                    Some(Err(error)) if error.is_cancelled() => {}
                    Some(Err(error)) => {
                        tracing::warn!(error = %error, "poller task ended unexpectedly");
                    }
                    None => {}
                }
            }
        }
    }
}

/// Handle to the background poller. Dropping or aborting stops all poll tasks.
pub struct PollHandle {
    join: JoinHandle<()>,
}

impl PollHandle {
    /// Stops the poller and all resource tasks.
    pub fn abort(&self) {
        self.join.abort();
    }
}

impl Drop for PollHandle {
    fn drop(&mut self) {
        self.join.abort();
    }
}

/// Spawns the fixed and demand-driven pollers on the current tokio runtime.
pub fn spawn_poller(
    shared: SharedState,
    client: Client,
    urls: EndpointUrls,
    config: PollConfig,
) -> PollHandle {
    let join = tokio::spawn(run_poller(shared, client, urls, config));
    PollHandle { join }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> PollConfig {
        PollConfig {
            live: Duration::from_millis(11),
            fast: Duration::from_millis(22),
            slow: Duration::from_millis(33),
            idle: Duration::from_millis(44),
            live_timeout: Duration::from_millis(55),
            slow_timeout: Duration::from_millis(66),
            backoff_cap: Duration::from_millis(242),
        }
    }

    #[test]
    fn fixed_resources_use_documented_intervals_and_timeouts() {
        let config = cfg();
        assert_eq!(FixedResource::Stats.interval(&config), config.slow);
        assert_eq!(FixedResource::Live.interval(&config), config.fast);
        assert_eq!(FixedResource::Feed.interval(&config), config.slow);
        assert_eq!(FixedResource::Today.interval(&config), config.slow);
        assert_eq!(FixedResource::Emergencies.interval(&config), config.slow);
        for resource in [
            FixedResource::Activity,
            FixedResource::Records,
            FixedResource::Coverage,
            FixedResource::Polar,
            FixedResource::Types,
            FixedResource::Countries,
        ] {
            assert_eq!(
                resource.interval(&config),
                config.idle,
                "{}",
                resource.name()
            );
        }
        assert_eq!(FixedResource::TarAircraft.interval(&config), config.live);
        assert_eq!(FixedResource::Live.timeout(&config), config.live_timeout);
        assert_eq!(
            FixedResource::TarAircraft.timeout(&config),
            config.live_timeout
        );
        assert_eq!(FixedResource::Stats.timeout(&config), config.slow_timeout);
        assert_eq!(FixedResource::ALL.len(), 12);
    }

    #[test]
    fn endpoint_urls_build_fixed_fleet_and_profile_paths() {
        let urls = EndpointUrls::new(
            Url::parse("http://pi:8081").expect("plane base"),
            Url::parse("http://pi:8080").expect("tar base"),
        );
        assert_eq!(
            urls.fixed(FixedResource::Stats).unwrap().as_str(),
            "http://pi:8081/api/stats"
        );
        assert_eq!(
            urls.fixed(FixedResource::Emergencies).unwrap().as_str(),
            "http://pi:8081/api/emergencies?limit=20"
        );
        assert_eq!(
            urls.fixed(FixedResource::TarAircraft).unwrap().as_str(),
            "http://pi:8080/data/aircraft.json"
        );
        let fleet = urls
            .fleet(&FleetQuery {
                q: Some("air canada".into()),
                sort: Some("max_alt".into()),
                dir: Some("desc".into()),
                ..FleetQuery::default()
            })
            .unwrap();
        assert_eq!(
            fleet.as_str(),
            "http://pi:8081/api/aircraft?q=air+canada&sort=max_alt&dir=desc"
        );
        assert_eq!(
            urls.aircraft_profile("abc123").unwrap().as_str(),
            "http://pi:8081/api/aircraft/abc123"
        );
        assert_eq!(
            urls.type_profile("CRJ9").unwrap().as_str(),
            "http://pi:8081/api/type/CRJ9"
        );
    }

    #[test]
    fn endpoint_urls_preserve_base_path_prefix() {
        let urls = EndpointUrls::new(
            Url::parse("http://pi:8081/prefix/").expect("plane base"),
            Url::parse("http://pi:8080/").expect("tar base"),
        );
        assert_eq!(
            urls.fixed(FixedResource::Stats).unwrap().as_str(),
            "http://pi:8081/prefix/api/stats"
        );
        assert_eq!(
            urls.fleet(&FleetQuery::default()).unwrap().as_str(),
            "http://pi:8081/prefix/api/aircraft"
        );
        assert_eq!(
            urls.aircraft_profile("abc123").unwrap().as_str(),
            "http://pi:8081/prefix/api/aircraft/abc123"
        );
    }

    #[test]
    fn schedule_starts_immediately_and_uses_base_interval_after_success() {
        let start = Instant::now();
        let mut schedule = ResourceSchedule::new(
            Duration::from_millis(10),
            Duration::from_millis(50),
            Duration::from_millis(100),
            start,
        );
        assert!(schedule.is_due(start));
        assert_eq!(schedule.delay_until(start), Duration::ZERO);
        schedule.on_result(true, start);
        assert_eq!(schedule.next_due(), start + Duration::from_millis(10));
        assert!(!schedule.is_due(start + Duration::from_millis(9)));
        assert_eq!(
            schedule.delay_until(start + Duration::from_millis(9)),
            Duration::from_millis(1)
        );
        assert!(schedule.is_due(start + Duration::from_millis(10)));
        assert_eq!(schedule.failures(), 0);
    }

    #[test]
    fn schedule_backoff_doubles_caps_and_resets_on_success() {
        let start = Instant::now();
        let mut schedule = ResourceSchedule::new(
            Duration::from_millis(10),
            Duration::from_millis(50),
            Duration::from_millis(45),
            start,
        );
        let mut now = start;

        schedule.on_result(false, now);
        assert_eq!(schedule.failures(), 1);
        assert_eq!(schedule.next_due(), now + Duration::from_millis(20));

        now += Duration::from_millis(20);
        schedule.on_result(false, now);
        assert_eq!(schedule.failures(), 2);
        assert_eq!(schedule.next_due(), now + Duration::from_millis(40));

        now += Duration::from_millis(40);
        schedule.on_result(false, now);
        assert_eq!(schedule.failures(), 3);
        assert_eq!(schedule.next_due(), now + Duration::from_millis(45));

        now += Duration::from_millis(45);
        schedule.on_result(false, now);
        assert_eq!(schedule.failures(), 4);
        assert_eq!(schedule.next_due(), now + Duration::from_millis(45));

        now += Duration::from_millis(45);
        schedule.on_result(true, now);
        assert_eq!(schedule.failures(), 0);
        assert_eq!(schedule.next_due(), now + Duration::from_millis(10));
    }

    #[test]
    fn schedule_cap_never_shrinks_below_base_interval() {
        let start = Instant::now();
        let mut schedule = ResourceSchedule::new(
            Duration::from_millis(100),
            Duration::from_millis(500),
            Duration::from_millis(30),
            start,
        );
        schedule.on_result(false, start);
        assert_eq!(schedule.failures(), 1);
        assert_eq!(
            schedule.next_due(),
            start + Duration::from_millis(100),
            "cap never shrinks below base interval"
        );
        schedule.on_result(false, start + Duration::from_millis(100));
        assert_eq!(schedule.next_due(), start + Duration::from_millis(200));
    }

    #[test]
    fn schedule_reset_immediate_clears_failures_and_due_time() {
        let start = Instant::now();
        let mut schedule = ResourceSchedule::new(
            Duration::from_millis(10),
            Duration::from_millis(50),
            Duration::from_millis(100),
            start,
        );
        schedule.on_result(false, start);
        schedule.reset_immediate(start + Duration::from_millis(5));
        assert_eq!(schedule.failures(), 0);
        assert!(schedule.is_due(start + Duration::from_millis(5)));
    }
}
