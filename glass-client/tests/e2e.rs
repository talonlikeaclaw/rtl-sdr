mod common;

use glass_client::app::GlassClient;
use glass_client::config::PollConfig;
use glass_client::fmt;
use glass_client::model::Stats;
use glass_client::net;
use glass_client::poll::{self, EndpointUrls};
use glass_client::state::{Demand, SharedState};
use glass_client::views::Tab;
use rust_glass::accessibility::{Node, Role};
use rust_glass::context::HostCommand;
use rust_glass::headless::Headless;
use rust_glass::input::Event;
use rust_glass::prelude::Vec2;
use rust_glass::App;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use std::time::Duration;
use url::Url;

use common::mock::{MockResponse, MockServer};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

fn headless() -> Headless {
    Headless::new(WIDTH, HEIGHT, 1.0).expect("headless GPU/Vulkan device")
}

fn labels(h: &Headless) -> Vec<String> {
    h.ctx
        .access_nodes()
        .iter()
        .map(|n| n.label.clone())
        .collect()
}

fn find_node(h: &Headless, role: Role, label: &str) -> Node {
    h.ctx
        .access_nodes()
        .iter()
        .find(|n| n.role == role && n.label == label)
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "{role:?} node {label:?} not in accessibility tree: {:?}",
                labels(h)
            )
        })
}

fn nodes_with_prefix(h: &Headless, role: Role, prefix: &str) -> Vec<Node> {
    h.ctx
        .access_nodes()
        .iter()
        .filter(|n| n.role == role && n.label.starts_with(prefix))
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
    let center = find_node(h, Role::Tab, tab.label()).rect.center();
    click(h, app, center);
}

fn sample_stats(total: u64) -> Stats {
    Stats {
        total_aircraft: total,
        ..Stats::default()
    }
}

fn parse_fixture<T: DeserializeOwned>(rel: &str) -> T {
    serde_json::from_value(common::load_fixture(rel))
        .unwrap_or_else(|error| panic!("parse fixture {rel}: {error}"))
}

fn publish_fixture_state(shared: &SharedState) {
    shared.publish_stats_ok(parse_fixture("plane_stats/stats.json"));
    shared.publish_today_ok(parse_fixture("plane_stats/today.json"));
    shared.publish_feed_ok(parse_fixture("plane_stats/feed.json"));
    shared.publish_emergencies_ok(parse_fixture("edge/emergencies_nonempty.json"));
    shared.publish_tar_aircraft_ok(parse_fixture("tar1090/aircraft.json"));
    shared.publish_live_ok(parse_fixture("plane_stats/live.json"));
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

#[test]
fn headless_renders_backdrop_glass_shell_accessibility_and_custom_paint() {
    let mut app = GlassClient::default();
    let mut h = headless();
    assert!(
        h.ctx.waker().is_none(),
        "headless must not expose a window waker"
    );

    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.settle(&mut app, 1.5);

    let all = labels(&h);
    assert!(
        all.iter().any(|l| l == "plane-stats"),
        "app title missing: {all:?}"
    );
    assert!(
        all.iter().any(|l| l == "native flight deck"),
        "header subtitle missing: {all:?}"
    );
    assert!(
        all.iter().any(|l| l == "connection status: loading"),
        "loading status pill missing: {all:?}"
    );
    assert!(
        all.iter().any(|l| l == "state: loading"),
        "loading state note missing: {all:?}"
    );
    assert!(
        all.iter().any(|l| l == "Overview"),
        "content title missing: {all:?}"
    );

    assert_eq!(
        find_node(&h, Role::Heading, "plane-stats").label,
        "plane-stats"
    );
    assert_eq!(find_node(&h, Role::Heading, "Overview").label, "Overview");
    assert_eq!(find_node(&h, Role::Tab, "Overview").selected, Some(true));
    assert_eq!(find_node(&h, Role::Tab, "Live").selected, Some(false));
    for tab in Tab::ALL {
        find_node(&h, Role::Tab, tab.label());
    }

    let pixels = h.pixels();
    assert_eq!(pixels.len(), (WIDTH * HEIGHT * 4) as usize);
    assert!(
        pixels.chunks_exact(4).all(|p| p[3] == 255),
        "opaque backdrop expected"
    );
    let pixel = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * WIDTH + x) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    };
    assert_ne!(
        pixel(8, 8),
        pixel(8, HEIGHT - 8),
        "backdrop gradient should vary vertically"
    );
    let has_sky_blue = pixels
        .chunks_exact(4)
        .any(|p| p[2] > 200 && p[1] > 150 && p[2] > p[0].saturating_add(20));
    assert!(
        has_sky_blue,
        "expected custom-painted sky-blue accent pixels"
    );

    let path = common::save_png("checkpoint-5-shell", WIDTH, HEIGHT, &pixels);
    eprintln!("saved headless artifact {}", path.display());
}

#[test]
fn scripted_navigation_switches_every_tab_with_fleet_only_demand() {
    let shared = SharedState::new();
    let mut app = GlassClient::new(shared.clone(), false, false);
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.settle(&mut app, 1.5);

    assert_eq!(app.active_tab(), Tab::Overview);
    assert_eq!(find_node(&h, Role::Tab, "Overview").selected, Some(true));
    assert_eq!(find_node(&h, Role::Heading, "Overview").label, "Overview");

    for tab in Tab::ALL.iter().copied().skip(1) {
        let center = find_node(&h, Role::Tab, tab.label()).rect.center();
        click(&mut h, &mut app, center);
        h.settle(&mut app, 0.5);

        assert_eq!(
            app.active_tab(),
            tab,
            "clicking {} must select",
            tab.label()
        );
        assert_eq!(
            find_node(&h, Role::Tab, tab.label()).selected,
            Some(true),
            "{} must be selected",
            tab.label()
        );
        for other in Tab::ALL {
            assert_eq!(
                find_node(&h, Role::Tab, other.label()).selected,
                Some(other == tab),
                "only {} may be selected",
                tab.label()
            );
        }
        assert_eq!(
            find_node(&h, Role::Heading, tab.label()).label,
            tab.label(),
            "content title must match active tab"
        );
        match tab {
            Tab::Overview => {
                assert!(labels(&h).iter().any(|l| l == "LIVE OVERHEAD"));
            }
            Tab::Live => {
                assert!(labels(&h).iter().any(|l| l == "LIVE TRAFFIC"));
            }
            Tab::Fleet => {
                assert!(
                    labels(&h).iter().any(|l| l == "ALL-TIME FLEET"),
                    "Fleet controls missing: {:?}",
                    labels(&h)
                );
            }
            _ => {
                assert!(
                    labels(&h)
                        .iter()
                        .any(|l| l == &format!("source: {}", tab.endpoint())),
                    "{} endpoint note missing: {:?}",
                    tab.label(),
                    labels(&h)
                );
            }
        }
        let demand = shared.demand();
        assert_eq!(
            demand.fleet.is_some(),
            tab == Tab::Fleet,
            "only Fleet may request the fleet list"
        );
        assert_eq!(
            demand.aircraft_profile, None,
            "no profile may open during navigation"
        );
        assert_eq!(demand.type_profile, None);
        assert_eq!(
            find_node(&h, Role::Label, "connection status: loading").label,
            "connection status: loading"
        );
    }

    assert_eq!(
        shared.demand(),
        Demand::default(),
        "leaving Fleet must clear keyed demand"
    );
}

#[test]
fn status_pill_and_state_notes_cover_loading_connected_stale_and_empty() {
    let shared = SharedState::new();
    let mut app = GlassClient::new(shared.clone(), false, false);
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);
    assert!(labels(&h).iter().any(|l| l == "connection status: loading"));
    assert!(labels(&h).iter().any(|l| l == "state: loading"));

    shared.publish_stats_ok(sample_stats(5));
    h.step(&mut app, 1.0 / 60.0, &[]);
    let connected = labels(&h);
    assert!(
        connected
            .iter()
            .any(|l| l.starts_with("connection status: connected")),
        "connected pill missing: {connected:?}"
    );
    assert!(
        !connected
            .iter()
            .any(|l| l.starts_with("state: stale") || l.starts_with("state: empty")),
        "connected screen must not show stale or empty notes: {connected:?}"
    );

    shared.publish_stats_err("HTTP 503");
    h.step(&mut app, 1.0 / 60.0, &[]);
    let stale = labels(&h);
    assert!(
        stale
            .iter()
            .any(|l| l.starts_with("connection status: stale")),
        "stale pill missing: {stale:?}"
    );
    find_node(&h, Role::Label, "state: stale");

    let offline_shared = SharedState::new();
    offline_shared.publish_stats_err("request failed");
    let mut offline_app = GlassClient::new(offline_shared, false, false);
    let mut offline_h = headless();
    offline_app.setup(&mut offline_h.ctx);
    offline_h.ctx.set_accessibility(true);
    offline_h.step(&mut offline_app, 1.0 / 60.0, &[]);
    let offline = labels(&offline_h);
    assert!(
        offline
            .iter()
            .any(|l| l == "connection status: offline · no data"),
        "offline pill missing: {offline:?}"
    );
    find_node(&offline_h, Role::Label, "state: empty");
}

#[test]
fn reduced_motion_and_transparency_flags_render() {
    let shared = SharedState::new();
    shared.publish_stats_ok(sample_stats(3));
    let mut app = GlassClient::new(shared, true, true);
    let mut h = headless();
    app.setup(&mut h.ctx);
    assert!(h.ctx.theme.reduce_motion);
    assert!(h.ctx.theme.reduce_transparency);
    h.ctx.set_accessibility(true);
    h.settle(&mut app, 0.5);
    let all = labels(&h);
    assert!(
        all.iter()
            .any(|l| l.starts_with("connection status: connected")),
        "reduced flags must still render shell: {all:?}"
    );
}

#[test]
fn idle_shell_requests_no_continuous_repaint() {
    let mut app = GlassClient::default();
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);
    h.settle(&mut app, 2.0);

    assert!(
        !h.ctx.wants_repaint(),
        "idle shell must not request an immediate repaint"
    );
    assert!(
        h.ctx.repaint_deadline().is_none(),
        "idle shell without age must have no repaint deadline"
    );
}

#[test]
fn connected_shell_only_requests_one_hz_age_repaint() {
    let shared = SharedState::new();
    shared.publish_stats_ok(sample_stats(2));
    let mut app = GlassClient::new(shared, false, false);
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);
    h.settle(&mut app, 1.5);

    assert!(
        !h.ctx.wants_repaint(),
        "connected shell must not request continuous repaints"
    );
    let deadline = h
        .ctx
        .repaint_deadline()
        .expect("visible age must schedule a repaint");
    assert!(
        deadline > h.ctx.time && deadline <= h.ctx.time + 1.01,
        "expected a 1 Hz age repaint, got deadline {deadline} at time {}",
        h.ctx.time
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn headless_shows_loading_then_fetched_stats_value() {
    let fixture = common::load_fixture("plane_stats/stats.json");
    let expected = fixture["total_aircraft"].as_u64().expect("fixture total");
    let shared = SharedState::new();
    let mut app = GlassClient::new(shared.clone(), false, false);
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);

    let before = labels(&h);
    assert!(
        before.iter().any(|l| l == "state: loading"),
        "first frame must show loading before any fetch: {before:?}"
    );
    assert!(
        !before.iter().any(|l| l.starts_with("all-time aircraft:")),
        "first frame must not show fetched data: {before:?}"
    );

    let server = MockServer::start(common::fixture_routes()).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let urls = EndpointUrls::new(base.clone(), base);
    let client = net::build_client().expect("HTTP client");
    let poller = poll::spawn_poller(shared.clone(), client, urls, PollConfig::default());

    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    let mut got = None;
    while tokio::time::Instant::now() < deadline {
        if let Some(stats) = shared.stats().data {
            got = Some(stats);
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        got.as_ref().map(|s| s.total_aircraft),
        Some(expected),
        "poller must publish the fixture stats"
    );

    h.step(&mut app, 1.0 / 60.0, &[]);
    let after = labels(&h);
    let expected_label = format!("all-time aircraft: {} aircraft", fmt::thousands(expected));
    assert!(
        after.iter().any(|l| l == &expected_label),
        "fetched stats value missing from UI: {after:?}"
    );
    assert!(
        after
            .iter()
            .any(|l| l.starts_with("connection status: connected")),
        "connected status pill missing from UI: {after:?}"
    );
    let repaint_deadline = h
        .ctx
        .repaint_deadline()
        .expect("visible age must schedule a repaint");
    assert!(
        repaint_deadline > h.ctx.time && repaint_deadline <= h.ctx.time + 1.01,
        "expected a 1 Hz age repaint, got deadline {repaint_deadline} at time {}",
        h.ctx.time
    );
    assert!(
        server.requests().iter().any(|r| r == "/api/stats"),
        "mock server must receive the stats request"
    );
    poller.abort();
}

#[test]
fn overview_matches_fixtures_with_live_feed_and_emergencies() {
    let shared = SharedState::new();
    publish_fixture_state(&shared);
    let mut app = GlassClient::new(shared, false, false).with_tar1090_url("http://pi:8080");
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);
    h.settle(&mut app, 1.5);

    let expected_cards = [
        "currently airborne: 4 aircraft",
        "heard today: 227 aircraft",
        "new today: 36 aircraft",
        "countries: 44 countries",
        "busiest day: 364 aircraft",
        "busiest hour: 10 aircraft",
        "records: 1 improved",
        "all-time aircraft: 2,530 aircraft",
    ];
    let all = labels(&h);
    for expected in expected_cards {
        assert!(
            all.iter().any(|label| label == expected),
            "summary card {expected:?} missing: {all:?}"
        );
    }

    assert!(
        nodes_with_prefix(&h, Role::Label, "Feed client: ok · 1.0s ago · 4 aircraft").len() == 1
    );
    assert!(
        nodes_with_prefix(&h, Role::Label, "Network API: ok · 0.5s ago").len() == 1,
        "network API summary missing: {all:?}"
    );
    assert!(nodes_with_prefix(&h, Role::Label, "Feeder recognized: yes · HTTP 200").len() == 1);
    assert!(nodes_with_prefix(&h, Role::Label, "Network totals: 10,830 aircraft").len() == 1);
    assert!(
        nodes_with_prefix(&h, Role::Label, "Nearby feeders: 51 feeders within 100 nm").len() == 1
    );

    let emergencies = nodes_with_prefix(&h, Role::ListItem, "emergency event: squawk 7700");
    assert_eq!(emergencies.len(), 1, "non-empty emergency event missing");
    assert!(emergencies[0].label.contains("hex abc123"));

    let live_rows = nodes_with_prefix(&h, Role::ListItem, "live aircraft ");
    assert_eq!(
        live_rows.len(),
        4,
        "overview live rows missing: {live_rows:?}"
    );
    assert!(
        live_rows[0]
            .label
            .starts_with("live aircraft ACA53 hex c058c2"),
        "live rows must sort by range: {live_rows:?}"
    );
    assert!(live_rows[0].label.contains("range 6.4 nm"));
    assert!(live_rows[0].label.contains("bearing 324°"));

    let pixels = h.pixels();
    let path = common::save_png("checkpoint-6-overview", WIDTH, HEIGHT, &pixels);
    eprintln!("saved headless artifact {}", path.display());
}

#[test]
fn live_table_joins_and_handles_ground_missing_fields_and_tar_link() {
    let shared = SharedState::new();
    shared.publish_tar_aircraft_ok(parse_fixture("edge/tar1090_aircraft_ground.json"));
    shared.publish_live_ok(parse_fixture("plane_stats/live.json"));
    let mut app = GlassClient::new(shared, false, false).with_tar1090_url("http://pi:8080/");
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.settle(&mut app, 1.0);
    click_tab(&mut h, &mut app, Tab::Live);
    h.settle(&mut app, 1.5);

    let all = labels(&h);
    assert!(
        all.iter()
            .any(|l| l.starts_with("3 aircraft overhead · tar1090 updated ")),
        "live count missing: {all:?}"
    );
    let rows = nodes_with_prefix(&h, Role::ListItem, "live aircraft ");
    assert_eq!(rows.len(), 3, "ground fixture rows missing: {rows:?}");
    let test_row = rows
        .iter()
        .find(|node| node.label.starts_with("live aircraft TEST123"))
        .expect("ground aircraft row");
    assert!(
        test_row.label.contains("altitude ground"),
        "{:?}",
        test_row.label
    );
    let missing_row = rows
        .iter()
        .find(|node| node.label.starts_with("live aircraft 000001"))
        .expect("missing-field aircraft row");
    assert!(
        missing_row.label.contains("altitude -"),
        "{:?}",
        missing_row.label
    );
    assert!(missing_row.label.contains("type - registration -"));
    assert!(missing_row.label.contains("range - bearing -"));
    let moved_row = rows
        .iter()
        .find(|node| node.label.starts_with("live aircraft def456"))
        .expect("def456 aircraft row");
    assert!(moved_row.label.contains("altitude 35,000 ft"));
    assert!(moved_row.label.contains("range 42.0 nm"));
    assert!(moved_row.label.contains("bearing 123°"));

    let link = find_node(&h, Role::Link, "Open live map for abc123");
    click(&mut h, &mut app, link.rect.center());
    assert!(
        h.ctx.host_commands.iter().any(|command| {
            matches!(
                command,
                HostCommand::OpenUrl(url) if url == "http://pi:8080/?icao=abc123"
            )
        }),
        "tar1090 link must open the encoded hex URL: {:?}",
        h.ctx.host_commands
    );

    let pixels = h.pixels();
    let path = common::save_png("checkpoint-6-live", WIDTH, HEIGHT, &pixels);
    eprintln!("saved headless artifact {}", path.display());
}

#[test]
fn live_empty_state_differs_from_zero_aircraft() {
    let shared = SharedState::new();
    shared.publish_tar_aircraft_err("HTTP 503");
    let mut app = GlassClient::new(shared.clone(), false, false);
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.settle(&mut app, 1.0);
    click_tab(&mut h, &mut app, Tab::Live);
    h.settle(&mut app, 1.0);
    let all = labels(&h);
    assert!(
        all.iter().any(|l| l == "state: empty"),
        "no-data state missing: {all:?}"
    );
    assert!(
        !all.iter().any(|l| l == "state: zero aircraft"),
        "no-data state must not read as zero aircraft: {all:?}"
    );

    shared.publish_tar_aircraft_ok(parse_fixture("tar1090/aircraft.json"));
    h.step(&mut app, 1.0 / 60.0, &[]);
    let connected = labels(&h);
    assert!(
        !connected.iter().any(|l| l == "state: empty"),
        "connected live screen must clear empty note: {connected:?}"
    );
    assert!(connected.iter().any(|l| l == "LIVE TRAFFIC"));
}

#[test]
fn live_zero_aircraft_fixture_has_explicit_zero_state() {
    let mut empty = parse_fixture::<Value>("tar1090/aircraft.json");
    empty["aircraft"] = json!([]);
    let shared = SharedState::new();
    shared.publish_tar_aircraft_ok(serde_json::from_value(empty).expect("empty tar model"));
    let mut app = GlassClient::new(shared, false, false);
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.settle(&mut app, 1.0);
    click_tab(&mut h, &mut app, Tab::Live);
    h.settle(&mut app, 1.0);
    let all = labels(&h);
    assert!(
        all.iter().any(|l| l == "state: zero aircraft"),
        "zero aircraft state missing: {all:?}"
    );
    assert!(
        all.iter()
            .any(|l| l.starts_with("0 aircraft overhead · tar1090 updated ")),
        "zero count missing: {all:?}"
    );
    assert!(
        nodes_with_prefix(&h, Role::ListItem, "live aircraft ").is_empty(),
        "zero aircraft must not draw rows"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_mock_server_mutations_appear_move_ground_disappear_and_join() {
    let server = MockServer::start(common::fixture_routes()).await;
    let initial_tar = json!({
        "now": 1.0,
        "aircraft": [
            {
                "hex": "c058c2",
                "flight": "ACA53 ",
                "alt_baro": 925,
                "gs": 132.0,
                "r_dst": 6.4,
                "r_dir": 324.0,
                "seen": 30.7
            },
            {
                "hex": "abc123",
                "alt_baro": null,
                "r_dst": null
            },
            {
                "hex": "gone01",
                "flight": "LEAVER ",
                "alt_baro": 10000,
                "r_dst": 50.0,
                "r_dir": 10.0,
                "seen": 5.0
            }
        ]
    });
    let initial_live = json!([
        {
            "hex": "abc123",
            "last_flight": "JOINED",
            "typecode": "B738",
            "registration": "C-TEST",
            "last_alt_ft": 12000.0,
            "last_gs_kts": 410.0,
            "last_baro_rate": 1024.0,
            "last_range_nm": 30.0,
            "last_msg_age": 2.5
        }
    ]);
    server.set_route("/data/aircraft.json", MockResponse::json(&initial_tar));
    server.set_route("/api/live", MockResponse::json(&initial_live));

    let base = Url::parse(server.base_url()).expect("base URL");
    let urls = EndpointUrls::new(base.clone(), base);
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let poller = poll::spawn_poller(
        shared.clone(),
        client,
        urls,
        PollConfig {
            live: Duration::from_millis(20),
            fast: Duration::from_secs(10),
            slow: Duration::from_secs(10),
            idle: Duration::from_secs(10),
            live_timeout: Duration::from_secs(1),
            slow_timeout: Duration::from_secs(1),
            backoff_cap: Duration::from_secs(1),
        },
    );

    let mut app = GlassClient::new(shared.clone(), false, false);
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.step(&mut app, 1.0 / 60.0, &[]);
    click_tab(&mut h, &mut app, Tab::Live);

    wait_until(
        || {
            shared
                .tar_aircraft()
                .data
                .as_ref()
                .is_some_and(|tar| tar.aircraft.len() == 3)
                && shared.live().data.is_some()
        },
        Duration::from_secs(2),
        "initial live snapshots",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);
    let initial = nodes_with_prefix(&h, Role::ListItem, "live aircraft ");
    assert_eq!(initial.len(), 3, "initial live rows: {initial:?}");
    assert!(
        initial[0].label.starts_with("live aircraft ACA53"),
        "{initial:?}"
    );
    let joined = initial
        .iter()
        .find(|node| node.label.starts_with("live aircraft JOINED"))
        .unwrap_or_else(|| panic!("joined row missing: {initial:?}"));
    assert!(joined.label.contains("hex abc123"));
    assert!(joined.label.contains("type B738"));
    assert!(joined.label.contains("registration C-TEST"));
    assert!(joined.label.contains("altitude 12,000 ft"));
    assert!(joined.label.contains("speed 410 kt"));
    assert!(joined.label.contains("climb +1,024 ft/min"));
    assert!(joined.label.contains("range 30.0 nm"));
    assert!(initial
        .iter()
        .any(|node| node.label.starts_with("live aircraft LEAVER")));

    let moved_tar = json!({
        "now": 2.0,
        "aircraft": [
            {
                "hex": "c058c2",
                "flight": "ACA53 ",
                "alt_baro": 1200,
                "gs": 150.0,
                "r_dst": 3.2,
                "r_dir": 100.0,
                "seen": 1.2
            },
            {
                "hex": "c012ed",
                "flight": "ACA1074 ",
                "alt_baro": "ground",
                "gs": 12.0,
                "r_dst": 8.0,
                "r_dir": 200.0,
                "seen": 0.5
            },
            {
                "hex": "new999",
                "flight": "NEW01 ",
                "alt_baro": 18000,
                "gs": 430.0,
                "r_dst": 4.5,
                "r_dir": 45.0,
                "seen": 0.8
            },
            {
                "hex": "abc123",
                "alt_baro": null,
                "r_dst": null
            }
        ]
    });
    server.set_route("/data/aircraft.json", MockResponse::json(&moved_tar));
    wait_until(
        || {
            shared.tar_aircraft().data.as_ref().is_some_and(|tar| {
                tar.aircraft.len() == 4
                    && tar.aircraft.iter().any(|aircraft| aircraft.hex == "new999")
                    && !tar.aircraft.iter().any(|aircraft| aircraft.hex == "gone01")
            })
        },
        Duration::from_secs(2),
        "mutated live snapshot",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);
    let mutated = nodes_with_prefix(&h, Role::ListItem, "live aircraft ");
    assert_eq!(mutated.len(), 4, "mutated live rows: {mutated:?}");
    assert!(
        mutated[0].label.starts_with("live aircraft ACA53")
            && mutated[0].label.contains("altitude 1,200 ft")
            && mutated[0].label.contains("speed 150 kt")
            && mutated[0].label.contains("range 3.2 nm")
            && mutated[0].label.contains("bearing 100°"),
        "moved row wrong: {:?}",
        mutated[0].label
    );
    assert!(mutated
        .iter()
        .any(|node| node.label.starts_with("live aircraft NEW01")
            && node.label.contains("altitude 18,000 ft")
            && node.label.contains("range 4.5 nm")));
    assert!(mutated
        .iter()
        .any(|node| node.label.starts_with("live aircraft ACA1074")
            && node.label.contains("altitude ground")));
    assert!(
        !mutated
            .iter()
            .any(|node| node.label.starts_with("live aircraft LEAVER")),
        "disappeared aircraft must be removed: {mutated:?}"
    );
    let still_joined = mutated
        .iter()
        .find(|node| node.label.starts_with("live aircraft JOINED"))
        .expect("joined row must remain");
    assert!(still_joined.label.contains("type B738"));

    server.set_route(
        "/data/aircraft.json",
        MockResponse::json(&json!({"now": 3.0, "aircraft": []})),
    );
    wait_until(
        || {
            shared
                .tar_aircraft()
                .data
                .as_ref()
                .is_some_and(|tar| tar.aircraft.is_empty())
        },
        Duration::from_secs(2),
        "empty live snapshot",
    )
    .await;
    h.step(&mut app, 1.0 / 60.0, &[]);
    let zero = labels(&h);
    assert!(
        zero.iter().any(|l| l == "state: zero aircraft"),
        "zero aircraft state missing after empty poll: {zero:?}"
    );
    assert!(
        zero.iter()
            .any(|l| l.starts_with("0 aircraft overhead · tar1090 updated ")),
        "zero count missing after empty poll: {zero:?}"
    );
    assert!(
        nodes_with_prefix(&h, Role::ListItem, "live aircraft ").is_empty(),
        "empty poll must remove live rows"
    );
    poller.abort();
}
