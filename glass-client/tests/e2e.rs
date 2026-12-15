mod common;

use glass_client::app::GlassClient;
use glass_client::config::PollConfig;
use glass_client::net;
use glass_client::poll::{self, EndpointUrls};
use glass_client::state::SharedState;
use rust_glass::accessibility::Role;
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

fn button_center(h: &Headless, label: &str) -> Vec2 {
    h.ctx
        .access_nodes()
        .iter()
        .find(|n| n.role == Role::Button && n.label == label)
        .unwrap_or_else(|| {
            panic!(
                "button {label:?} not in accessibility tree: {:?}",
                labels(h)
            )
        })
        .rect
        .center()
}

#[test]
fn headless_renders_gradient_glass_accessibility_and_custom_paint() {
    let mut app = GlassClient::default();
    let mut h = headless();
    // Headless has no window, so there is no waker; the real window smoke test
    // covers the Some(waker) path.
    assert!(
        h.ctx.waker().is_none(),
        "headless must not expose a window waker"
    );

    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.settle(&mut app, 1.0);

    let all = labels(&h);
    assert!(
        all.iter().any(|l| l == "glass-client"),
        "heading missing: {all:?}"
    );
    assert!(
        all.iter().any(|l| l == "button presses: 0"),
        "counter missing: {all:?}"
    );
    assert!(
        all.iter().any(|l| l == "signal mint token"),
        "custom-painted label missing: {all:?}"
    );
    assert!(h
        .ctx
        .access_nodes()
        .iter()
        .any(|n| n.role == Role::Heading && n.label == "glass-client"));
    assert!(h
        .ctx
        .access_nodes()
        .iter()
        .any(|n| n.role == Role::Button && n.label == "Smoke test"));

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

    // SIGNAL_MINT is the only green-dominant colour in the skeleton; finding
    // such pixels proves the custom-painted text reached the framebuffer.
    let has_mint = pixels
        .chunks_exact(4)
        .any(|p| p[1] > p[2].saturating_add(10) && p[1] > 60);
    assert!(has_mint, "expected custom-painted mint text pixels");

    let path = common::save_png("checkpoint-1-skeleton", WIDTH, HEIGHT, &pixels);
    eprintln!("saved headless artifact {}", path.display());
}

#[test]
fn scripted_click_updates_state_and_accessibility() {
    let mut app = GlassClient::default();
    let mut h = headless();
    app.setup(&mut h.ctx);
    h.ctx.set_accessibility(true);
    h.settle(&mut app, 1.0);

    let center = button_center(&h, "Smoke test");
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(center)]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);
    h.step(&mut app, 1.0 / 60.0, &[]);
    h.settle(&mut app, 0.5);

    assert_eq!(app.clicks(), 1);
    let all = labels(&h);
    assert!(
        all.iter().any(|l| l == "button presses: 1"),
        "counter did not update after scripted click: {all:?}"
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
        before.iter().any(|l| l == "stats: waiting for data"),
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
            .any(|l| l.starts_with("stats age: ") && l.ends_with("(connected)")),
        "relative age/status missing from UI: {after:?}"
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
    let path = common::save_png("checkpoint-4-stats", WIDTH, HEIGHT, &pixels);
    eprintln!("saved headless artifact {}", path.display());
    poller.abort();
}
