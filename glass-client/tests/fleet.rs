mod common;

use std::time::Duration;

use common::mock::{MockResponse, MockServer};
use glass_client::app::GlassClient;
use glass_client::config::PollConfig;
use glass_client::model::Aircraft;
use glass_client::net;
use glass_client::poll::{self, EndpointUrls};
use glass_client::state::{FleetQuery, SharedState};
use glass_client::views::Tab;
use rust_glass::accessibility::{Node, Role};
use rust_glass::context::HostCommand;
use rust_glass::headless::Headless;
use rust_glass::input::Event;
use rust_glass::prelude::Vec2;
use rust_glass::App;
use serde::de::DeserializeOwned;
use serde_json::json;
use url::Url;

const FLEET_WIDTH: u32 = 1100;
const FLEET_HEIGHT: u32 = 900;

fn headless_fleet() -> Headless {
    Headless::new(FLEET_WIDTH, FLEET_HEIGHT, 1.0).expect("headless GPU/Vulkan device")
}

fn labels(h: &Headless) -> Vec<String> {
    h.ctx
        .access_nodes()
        .iter()
        .map(|node| node.label.clone())
        .collect()
}

fn find_role_label(h: &Headless, role: Role, label: &str) -> Node {
    h.ctx
        .access_nodes()
        .iter()
        .find(|node| node.role == role && node.label == label)
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "{role:?} node {label:?} missing from accessibility tree: {:?}",
                labels(h)
            )
        })
}

fn find_prefix(h: &Headless, role: Role, prefix: &str) -> Node {
    h.ctx
        .access_nodes()
        .iter()
        .find(|node| node.role == role && node.label.starts_with(prefix))
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "{role:?} node starting {prefix:?} missing from accessibility tree: {:?}",
                labels(h)
            )
        })
}

fn nodes_prefix(h: &Headless, role: Role, prefix: &str) -> Vec<Node> {
    h.ctx
        .access_nodes()
        .iter()
        .filter(|node| node.role == role && node.label.starts_with(prefix))
        .cloned()
        .collect()
}

fn click(h: &mut Headless, app: &mut GlassClient, center: Vec2) {
    h.step(app, 1.0 / 60.0, &[Event::PointerMoved(center)]);
    h.step(app, 1.0 / 60.0, &[Event::PointerDown]);
    h.step(app, 1.0 / 60.0, &[Event::PointerUp]);
    h.step(app, 1.0 / 60.0, &[]);
}

fn click_tab(h: &mut Headless, app: &mut GlassClient, tab: Tab) {
    let center = find_role_label(h, Role::Tab, tab.label()).rect.center();
    click(h, app, center);
}

fn click_node(h: &mut Headless, app: &mut GlassClient, node: &Node) {
    click(h, app, node.rect.center());
}

fn click_label(h: &mut Headless, app: &mut GlassClient, role: Role, label: &str) {
    let node = find_role_label(h, role, label);
    click_node(h, app, &node);
}

fn type_into_hint(h: &mut Headless, app: &mut GlassClient, role: Role, hint: &str, text: &str) {
    let node = find_role_label(h, role, hint);
    click(h, app, node.rect.center());
    h.step(app, 1.0 / 60.0, &[Event::Text(text.to_string())]);
}

fn parse_fixture<T: DeserializeOwned>(rel: &str) -> T {
    serde_json::from_value(common::load_fixture(rel))
        .unwrap_or_else(|error| panic!("parse fixture {rel}: {error}"))
}

fn long_poll_config() -> PollConfig {
    PollConfig {
        live: Duration::from_secs(10),
        fast: Duration::from_secs(10),
        slow: Duration::from_secs(10),
        idle: Duration::from_secs(10),
        live_timeout: Duration::from_secs(2),
        slow_timeout: Duration::from_secs(2),
        backoff_cap: Duration::from_secs(10),
    }
}

async fn wait_until<F>(mut condition: F, timeout: Duration, what: &str)
where
    F: FnMut() -> bool,
{
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if condition() {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

fn fleet_requests(server: &MockServer) -> Vec<String> {
    server
        .requests()
        .into_iter()
        .filter(|request| request.starts_with("/api/aircraft?"))
        .collect()
}

fn has_request(server: &MockServer, target: &str) -> bool {
    server.requests().iter().any(|request| request == target)
}

#[test]
fn fleet_table_renders_fixture_rows_controls_and_tar_link() {
    let shared = SharedState::new();
    let query = FleetQuery::default();
    assert!(shared.set_fleet(Some(query)));
    let (key, generation) = shared.fleet_active().expect("fleet demand active");
    let rows: Vec<Aircraft> = parse_fixture("plane_stats/aircraft.json");
    let expected = rows.len();
    shared.publish_fleet_ok(&key, generation, rows);
    shared.publish_stats_ok(parse_fixture("plane_stats/stats.json"));

    let mut app = GlassClient::new(shared.clone(), false, false).with_tar1090_url("http://pi:8080");
    let mut h = headless_fleet();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);
    click_tab(&mut h, &mut app, Tab::Fleet);
    h.settle(&mut app, 1.5);

    let all = labels(&h);
    assert!(all.iter().any(|label| label == "ALL-TIME FLEET"));
    assert!(all.iter().any(|label| label == "Sort by Hex"));
    assert!(all.iter().any(|label| label == "Sort by Callsign"));
    assert!(all.iter().any(|label| label == "Sort by Max range"));
    assert!(!all.iter().any(|label| label == "Clear all"));
    assert!(all.iter().any(|label| label == "Military"));
    assert!(all.iter().any(|label| label == "Heard today"));
    assert!(all.iter().any(|label| label == "Fixed wing"));

    let rows = nodes_prefix(&h, Role::ListItem, "fleet row ");
    assert_eq!(rows.len(), expected, "all fixture rows must render");
    let target = rows
        .iter()
        .find(|node| node.label.starts_with("fleet row a390ed "))
        .expect("a390ed fixture row");
    assert!(target.label.contains("callsign DAL2665"));
    assert!(target.label.contains("registration N329NB"));
    assert!(target.label.contains("type A319"));
    assert!(target.label.contains("max alt 6,975 ft"));
    assert!(target.label.contains("max speed 262 kt"));
    assert!(target.label.contains("max range 19.1 nm"));
    assert!(target.label.contains("polls 53"));

    let map = find_role_label(&h, Role::Link, "Open fleet map for a390ed");
    click_node(&mut h, &mut app, &map);
    assert!(
        h.ctx.host_commands.iter().any(|command| matches!(
            command,
            HostCommand::OpenUrl(url) if url == "http://pi:8080/?icao=a390ed"
        )),
        "fleet map link must open the tar1090 URL: {:?}",
        h.ctx.host_commands
    );

    let pixels = h.pixels();
    let path = common::save_png("checkpoint-7-fleet", FLEET_WIDTH, FLEET_HEIGHT, &pixels);
    eprintln!("saved headless artifact {}", path.display());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fleet_controls_debounce_filters_sort_and_encoding_match_server() {
    let server = MockServer::start(common::fixture_routes()).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let poller = poll::spawn_poller(
        shared.clone(),
        client,
        EndpointUrls::new(base.clone(), base),
        long_poll_config(),
    );
    let mut app = GlassClient::new(shared.clone(), false, false).with_tar1090_url("http://pi:8080");
    let mut h = headless_fleet();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);
    click_tab(&mut h, &mut app, Tab::Fleet);

    wait_until(
        || has_request(&server, "/api/aircraft"),
        Duration::from_secs(2),
        "initial fleet request",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);

    let search = h
        .ctx
        .access_nodes()
        .iter()
        .find(|node| node.role == Role::SearchInput)
        .cloned()
        .expect("fleet search field");
    click_node(&mut h, &mut app, &search);
    h.step(
        &mut app,
        1.0 / 60.0,
        &[Event::Text("air canada".to_string())],
    );

    // Debounce: no query request until ~400 ms have passed.
    h.step(&mut app, 0.1, &[]);
    assert!(
        !fleet_requests(&server)
            .iter()
            .any(|request| request.contains("q=air+canada")),
        "search must wait for the debounce window: {:?}",
        server.requests()
    );
    h.step(&mut app, 0.4, &[]);
    wait_until(
        || has_request(&server, "/api/aircraft?q=air+canada"),
        Duration::from_secs(2),
        "debounced search request",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);

    click_label(&mut h, &mut app, Role::CheckBox, "Military");
    click_label(&mut h, &mut app, Role::CheckBox, "Heard today");
    click_label(&mut h, &mut app, Role::RadioButton, "Fixed wing");
    type_into_hint(
        &mut h,
        &mut app,
        Role::TextInput,
        "Country (2-letter)",
        "ca",
    );
    type_into_hint(&mut h, &mut app, Role::TextInput, "Alt min ft", "1000");
    type_into_hint(&mut h, &mut app, Role::TextInput, "Alt max ft", "40000");

    let expected_filters =
        "/api/aircraft?q=air+canada&cat=fixed&mil=1&today=1&alt_min=1000&alt_max=40000&country=CA";
    wait_until(
        || has_request(&server, expected_filters),
        Duration::from_secs(2),
        "combined canonical filter query",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);

    let all = labels(&h);
    assert!(
        all.iter().any(|label| label == "Clear all"),
        "active filters must show Clear all"
    );
    assert!(
        all.iter()
            .any(|label| label.starts_with("Showing “air canada” · Military")),
        "filter summary missing: {all:?}"
    );

    click_label(&mut h, &mut app, Role::Button, "Sort by Max range");
    let sorted_desc = format!("{expected_filters}&sort=max_range_nm&dir=desc");
    wait_until(
        || has_request(&server, &sorted_desc),
        Duration::from_secs(2),
        "descending max-range sort request",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);
    let active_sort = find_role_label(&h, Role::Button, "Sort by Max range");
    assert_eq!(active_sort.value.as_deref(), Some("desc"));

    click_node(&mut h, &mut app, &active_sort);
    let sorted_asc = format!("{expected_filters}&sort=max_range_nm&dir=asc");
    wait_until(
        || has_request(&server, &sorted_asc),
        Duration::from_secs(2),
        "ascending max-range sort request",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);
    let active_sort = find_role_label(&h, Role::Button, "Sort by Max range");
    assert_eq!(active_sort.value.as_deref(), Some("asc"));

    click_label(&mut h, &mut app, Role::Button, "Clear all");
    h.step(&mut app, 1.0 / 60.0, &[]);
    assert_eq!(
        shared.demand().fleet,
        Some(FleetQuery::default()),
        "Clear all must reset search, filters, and sort"
    );
    let search = h
        .ctx
        .access_nodes()
        .iter()
        .find(|node| node.role == Role::SearchInput)
        .cloned()
        .expect("search field after clear");
    assert!(
        search.value.as_deref().unwrap_or("").is_empty(),
        "Clear all must clear the search field: {:?}",
        search.value
    );
    poller.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fleet_keeps_rows_while_updating_and_discards_delayed_old_response() {
    let server = MockServer::start(common::fixture_routes()).await;
    server.set_route(
        "/api/aircraft?q=old",
        MockResponse::json(&json!([
            {"hex": "01d001", "last_flight": "OLD001", "last_seen": 1.0}
        ]))
        .delay(Duration::from_millis(500)),
    );
    server.set_route(
        "/api/aircraft?q=old&mil=1",
        MockResponse::json(&json!([
            {"hex": "abc123", "last_flight": "NEWEST", "last_seen": 2.0}
        ])),
    );
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let poller = poll::spawn_poller(
        shared.clone(),
        client,
        EndpointUrls::new(base.clone(), base),
        long_poll_config(),
    );
    let mut app = GlassClient::new(shared.clone(), false, false).with_tar1090_url("http://pi:8080");
    let mut h = headless_fleet();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);
    click_tab(&mut h, &mut app, Tab::Fleet);
    wait_until(
        || has_request(&server, "/api/aircraft"),
        Duration::from_secs(2),
        "initial fleet request",
    )
    .await;
    wait_until(
        || {
            shared
                .fleet()
                .is_some_and(|(_, snapshot)| snapshot.data.is_some())
        },
        Duration::from_secs(2),
        "initial fleet snapshot",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);

    let search = h
        .ctx
        .access_nodes()
        .iter()
        .find(|node| node.role == Role::SearchInput)
        .cloned()
        .expect("fleet search field");
    click_node(&mut h, &mut app, &search);
    h.step(&mut app, 1.0 / 60.0, &[Event::Text("old".to_string())]);
    h.step(&mut app, 0.45, &[]);
    wait_until(
        || has_request(&server, "/api/aircraft?q=old"),
        Duration::from_secs(2),
        "delayed old query request",
    )
    .await;

    // While the delayed request is in flight, the previous rows remain drawn.
    click_label(&mut h, &mut app, Role::CheckBox, "Military");
    assert_eq!(
        shared.demand().fleet.as_ref().map(FleetQuery::key),
        Some("q=old&mil=1".to_string())
    );
    assert!(
        !nodes_prefix(&h, Role::ListItem, "fleet row ").is_empty(),
        "previous rows must stay visible while the new query loads"
    );

    wait_until(
        || has_request(&server, "/api/aircraft?q=old&mil=1"),
        Duration::from_secs(2),
        "new query request",
    )
    .await;
    wait_until(
        || {
            shared
                .fleet_for("q=old&mil=1")
                .and_then(|snapshot| snapshot.data)
                .is_some_and(|rows| rows.len() == 1 && rows[0].hex == "abc123")
        },
        Duration::from_secs(2),
        "newest query snapshot",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);
    assert!(
        labels(&h)
            .iter()
            .any(|label| label.starts_with("fleet row abc123 ")),
        "newest query row missing: {:?}",
        labels(&h)
    );

    // Let the delayed old response arrive; latest-wins must discard it.
    tokio::time::sleep(Duration::from_millis(600)).await;
    h.step(&mut app, 1.0 / 60.0, &[]);
    let rows = nodes_prefix(&h, Role::ListItem, "fleet row ");
    assert!(
        rows.iter()
            .any(|node| node.label.starts_with("fleet row abc123 ")),
        "newest row must remain: {rows:?}"
    );
    assert!(
        !rows
            .iter()
            .any(|node| node.label.starts_with("fleet row 01d001 ")),
        "delayed old response must not replace newer rows: {rows:?}"
    );
    assert!(
        shared
            .fleet()
            .and_then(|(_, snapshot)| snapshot.data)
            .is_some_and(|rows| rows.len() == 1 && rows[0].hex == "abc123"),
        "active snapshot must stay on the newest response"
    );
    poller.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fleet_selection_opens_profile_back_restores_filters_and_type_link_opens_types() {
    let server = MockServer::start(common::fixture_routes()).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let poller = poll::spawn_poller(
        shared.clone(),
        client,
        EndpointUrls::new(base.clone(), base),
        long_poll_config(),
    );
    let mut app = GlassClient::new(shared.clone(), false, false).with_tar1090_url("http://pi:8080");
    let mut h = headless_fleet();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);
    click_tab(&mut h, &mut app, Tab::Fleet);
    wait_until(
        || has_request(&server, "/api/aircraft"),
        Duration::from_secs(2),
        "initial fleet fetch",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);

    click_label(&mut h, &mut app, Role::CheckBox, "Heard today");
    let search = h
        .ctx
        .access_nodes()
        .iter()
        .find(|node| node.role == Role::SearchInput)
        .cloned()
        .expect("fleet search field");
    click_node(&mut h, &mut app, &search);
    h.step(&mut app, 1.0 / 60.0, &[Event::Text("dal".to_string())]);
    h.step(&mut app, 0.45, &[]);
    wait_until(
        || has_request(&server, "/api/aircraft?q=dal&today=1"),
        Duration::from_secs(2),
        "filtered search request",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);

    let row = find_prefix(&h, Role::ListItem, "fleet row a390ed ");
    click_node(&mut h, &mut app, &row);
    wait_until(
        || has_request(&server, "/api/aircraft/a390ed"),
        Duration::from_secs(2),
        "profile request",
    )
    .await;
    assert_eq!(
        shared.demand().aircraft_profile.as_deref(),
        Some("a390ed"),
        "profile demand must replace fleet demand"
    );
    assert_eq!(shared.demand().fleet, None);
    wait_until(
        || {
            shared
                .aircraft_profile_for("a390ed")
                .is_some_and(|snapshot| snapshot.data.is_some())
        },
        Duration::from_secs(2),
        "profile snapshot",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);

    let all = labels(&h);
    assert!(
        all.iter().any(|label| label == "a390ed · N329NB"),
        "profile heading missing: {all:?}"
    );
    assert!(all.iter().any(|label| label == "Back to fleet"));
    assert!(all.iter().any(|label| label == "altitude: 6,850 ft"));
    assert!(all.iter().any(|label| label == "speed: - kt"));
    assert!(all.iter().any(|label| label == "range: 19.1 nm"));
    assert!(all.iter().any(|label| label == "polls seen: 53 polls"));
    assert!(all.iter().any(|label| label == "Registration: N329NB"));
    assert!(all.iter().any(|label| label == "Model: A319-114 (A319)"));
    assert!(all
        .iter()
        .any(|label| label == "Manufacturer: Airbus Industrie"));
    assert!(all
        .iter()
        .any(|label| label == "Owner: Delta Air Lines Inc"));
    assert!(all.iter().any(|label| {
        label == "Route: MOB → ATL · Mobile Regional Airport → Hartsfield Jackson Atlanta International Airport · Delta Air Lines"
    }));
    assert!(all.iter().any(|label| label == "Hex: a390ed"));
    assert!(
        all.iter()
            .any(|label| label == "Tar1090: http://pi:8080/?icao=a390ed"),
        "tar1090 link value missing: {all:?}"
    );

    let callsign_rows = nodes_prefix(&h, Role::ListItem, "profile callsign ");
    assert_eq!(callsign_rows.len(), 2);
    assert!(callsign_rows
        .iter()
        .any(|node| { node.label.starts_with("profile callsign DAL2665 ") }));
    let visit_rows = nodes_prefix(&h, Role::ListItem, "profile visit ");
    assert_eq!(visit_rows.len(), 2);
    assert!(all.iter().any(|label| label == "Days heard: 2"));
    let bars = find_role_label(&h, Role::Label, "schedule hours");
    assert_eq!(bars.value.as_deref(), Some("16:00 1, 23:00 1"));

    let map = find_role_label(&h, Role::Link, "Show on map");
    click_node(&mut h, &mut app, &map);
    assert!(
        h.ctx.host_commands.iter().any(|command| matches!(
            command,
            HostCommand::OpenUrl(url) if url == "http://pi:8080/?icao=a390ed"
        )),
        "profile map link missing: {:?}",
        h.ctx.host_commands
    );

    let pixels = h.pixels();
    let path = common::save_png("checkpoint-7-profile", FLEET_WIDTH, FLEET_HEIGHT, &pixels);
    eprintln!("saved headless artifact {}", path.display());

    click_label(&mut h, &mut app, Role::Button, "Back to fleet");
    h.step(&mut app, 1.0 / 60.0, &[]);
    let expected_query = FleetQuery {
        q: Some("dal".into()),
        today: true,
        ..FleetQuery::default()
    };
    assert_eq!(shared.demand().aircraft_profile, None);
    assert_eq!(shared.demand().fleet, Some(expected_query));
    let heard_today = find_role_label(&h, Role::CheckBox, "Heard today");
    assert_eq!(heard_today.toggled, Some(true));
    let search = h
        .ctx
        .access_nodes()
        .iter()
        .find(|node| node.role == Role::SearchInput)
        .cloned()
        .expect("search field after back");
    assert_eq!(search.value.as_deref(), Some("dal"));
    find_prefix(&h, Role::ListItem, "fleet row a390ed ");

    // Re-open the cached profile and follow its type link to the Types screen.
    let row = find_prefix(&h, Role::ListItem, "fleet row a390ed ");
    click_node(&mut h, &mut app, &row);
    h.step(&mut app, 1.0 / 60.0, &[]);
    h.step(&mut app, 1.0 / 60.0, &[]);
    let type_link = find_role_label(&h, Role::Link, "Type A319");
    click_node(&mut h, &mut app, &type_link);
    h.step(&mut app, 1.0 / 60.0, &[]);
    assert_eq!(app.active_tab(), Tab::Types);
    assert_eq!(shared.demand().type_profile.as_deref(), Some("A319"));
    poller.abort();
}
