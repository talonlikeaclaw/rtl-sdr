mod common;

use glass_client::app::GlassClient;
use rust_glass::accessibility::Role;
use rust_glass::headless::Headless;
use rust_glass::input::Event;
use rust_glass::prelude::Vec2;
use rust_glass::App;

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
