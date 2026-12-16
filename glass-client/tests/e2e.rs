mod common;

use glass_client::app::GlassClient;
use glass_client::config::PollConfig;
use glass_client::model::Stats;
use glass_client::net;
use glass_client::poll::{self, EndpointUrls};
use glass_client::state::{Demand, SharedState};
use glass_client::views::Tab;
use rust_glass::accessibility::{Node, Role};
use rust_glass::headless::Headless;
use rust_glass::input::Event;
use rust_glass::prelude::Vec2;
use rust_glass::App;

use std::time::Duration;
use url::Url;

use common::mock::MockServer;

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

fn click(h: &mut Headless, app: &mut GlassClient, center: Vec2) {
    h.step(app, 1.0 / 60.0, &[Event::PointerMoved(center)]);
    h.step(app, 1.0 / 60.0, &[Event::PointerDown]);
    h.step(app, 1.0 / 60.0, &[Event::PointerUp]);
    h.step(app, 1.0 / 60.0, &[]);
}

fn sample_stats(total: u64) -> Stats {
    Stats {
        total_aircraft: total,
        ..Stats::default()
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
    let overview_tab = find_node(&h, Role::Tab, "Overview");
    assert_eq!(overview_tab.selected, Some(true));
    let live_tab = find_node(&h, Role::Tab, "Live");
    assert_eq!(live_tab.selected, Some(false));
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
fn scripted_navigation_switches_every_tab_without_changing_demand() {
    let shared = SharedState::new();
    let mut app = GlassClient::new(shared.clone(), false, false);
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.settle(&mut app, 1.0);

    assert_eq!(app.active_tab(), Tab::Overview);
    assert_eq!(find_node(&h, Role::Tab, "Overview").selected, Some(true));
    assert_eq!(find_node(&h, Role::Heading, "Overview").label, "Overview");

    for tab in Tab::ALL.iter().copied().skip(1) {
        let center = find_node(&h, Role::Tab, tab.label()).rect.center();
        click(&mut h, &mut app, center);
        h.settle(&mut app, 0.25);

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
        assert!(
            labels(&h)
                .iter()
                .any(|l| l == &format!("source: {}", tab.endpoint())),
            "{} endpoint note missing: {:?}",
            tab.label(),
            labels(&h)
        );
        assert_eq!(
            find_node(&h, Role::Label, "connection status: loading").label,
            "connection status: loading"
        );
    }

    assert_eq!(
        shared.demand(),
        Demand::default(),
        "shell navigation must not start Fleet or profile fetches"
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
        !connected.iter().any(|l| l.starts_with("state:")),
        "connected screen should not show a state note: {connected:?}"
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
    let stale_note = find_node(&h, Role::Label, "state: stale");
    assert_eq!(stale_note.label, "state: stale");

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
    let empty_note = find_node(&offline_h, Role::Label, "state: empty");
    assert_eq!(empty_note.label, "state: empty");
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
    h.settle(&mut app, 1.0);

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
    let expected_label = format!("all-time aircraft: {expected}");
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

    let pixels = h.pixels();
    let path = common::save_png("checkpoint-5-connected", WIDTH, HEIGHT, &pixels);
    eprintln!("saved headless artifact {}", path.display());
    poller.abort();
}
