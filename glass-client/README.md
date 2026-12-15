# glass-client

A native read-only desktop dashboard for the Pi's plane-stats and tar1090 data,
rendered with [`rust-glass`](https://github.com/MasterKPG/rust-glass) on a GPU.

The full design, API notes, test strategy, and checkpoints live in
[`PLAN.md`](./PLAN.md). This README covers how to run, test, and maintain the
client.

## Status

**Checkpoint 1 of 9 is complete.** The repository currently contains a working
skeleton window and the test/fixture base. It does **not** connect to the Pi
yet.

| Part | Status |
|---|---|
| Desktop skeleton window (gradient, glass panel, button) | Working |
| Design colour tokens and dark theme setup | Working |
| Fixture capture script and checked-in fixtures | Working |
| Offline fixture contract tests | Working |
| Ignored live Pi contract test | Working |
| Headless GPU E2E smoke tests + PNG artifacts | Working |
| Config, `--pi`, and URL environment variables | Planned — Checkpoint 2 |
| `/api/stats` fetch, models, poller, shared state | Planned — Checkpoint 2+ |
| Navigation and real dashboard screens | Planned — Checkpoints 5–8 |
| Outage handling, docs polish, CI workflow | Planned — Checkpoint 9 |

Check `PLAN.md` for the complete checkpoint list. Update the table above at the
end of each checkpoint.

## Requirements

- **Rust 1.90 or newer** (rust-glass minimum). Verified on this workstation with
  Rust 1.94.1 and `cargo`/`rustc` on `PATH`.
- **A GPU with Vulkan** on Linux. The target workstation has an RTX 4070 Ti
  Super. Windows/DX12 and macOS/Metal are supported by rust-glass 0.4.0, but
  Linux/Vulkan is the gated target.
- **A desktop session** (X11 or Wayland) for the windowed app.
- **Network route to the Pi** (LAN or Tailscale) only when you capture fixtures
  or run the live contract test. Offline tests do not need the Pi.
- `curl` and `jq` for `scripts/capture-fixtures.sh`.
- `rustfmt` and `clippy` for the checkpoint gate.

`rust-glass` is pinned to `=0.4.0` in `Cargo.toml`. Keep the exact pin unless
you deliberately update the UI code for a new version.

## Run the app

From the repository root:

```bash
cd glass-client
cargo run --release
```

Or run the already-built release binary directly:

```bash
./glass-client/target/release/glass-client
```

from the repository root, or:

```bash
cd glass-client
./target/release/glass-client
```

If the binary is missing or stale, build it first:

```bash
cd glass-client
cargo build --release --locked
```

Close the window normally to exit. The current skeleton window contains:

- A dark gradient backdrop.
- One centered glass panel with the `glass-client` heading.
- A custom-painted mint label.
- A `Smoke test` button that increments a counter.

The skeleton does not read command-line arguments or environment variables yet.
`--pi` and the URL variables below arrive in Checkpoint 2.

## Configuration

### Current scripts and tests

The fixture capture script and the ignored live test use these environment
variables now:

| Variable | Default | Used by |
|---|---|---|
| `PLANE_STATS_URL` | `http://raspberrypi:8081` | `capture-fixtures.sh`, `live_pi.rs` |
| `TAR1090_URL` | `http://raspberrypi:8080` | `capture-fixtures.sh`, `live_pi.rs` |

Example with your own Pi host:

```bash
PLANE_STATS_URL=http://192.168.1.50:8081 \
TAR1090_URL=http://192.168.1.50:8080 \
./scripts/capture-fixtures.sh
```

### Planned for the app (Checkpoint 2 — not implemented yet)

The desktop client will accept:

- `--pi <host>` to set both base URLs from one host name.
- `PLANE_STATS_URL` (default `http://raspberrypi:8081`).
- `TAR1090_URL` (default `http://raspberrypi:8080`).
- `GLASS_POLL_LIVE_SECS` (tar1090 interval, default 1).
- `GLASS_POLL_FAST_SECS` (plane-stats `/api/live`, default 10).
- `GLASS_POLL_SLOW_SECS` (30-second tier).
- `GLASS_POLL_IDLE_SECS` (60-second tier).
- `GLASS_REDUCE_MOTION=1` and `GLASS_REDUCE_TRANSPARENCY=1` (theme flags).

Invalid URLs or intervals must produce a clear startup error, not a panic. The
client stays on the LAN/Tailscale only. The APIs have no authentication.

## Test and verify

Run the checkpoint gate from `glass-client/`:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

The default test run includes:

- **Unit tests** (when present).
- **`tests/fixtures.rs`** — validates every fixture, nested endpoint shapes,
  synthetic edge fixtures, and fixture size limits.
- **`tests/e2e.rs`** — runs the real app with `rust-glass::headless::Headless`.
  It checks accessibility labels/roles, gradient pixels, custom-paint pixels,
  and scripted button clicks. It writes a PNG artifact to:

  ```text
  target/glass-e2e/checkpoint-1-skeleton.png
  ```

  The path uses `CARGO_TARGET_TMPDIR` when Cargo sets it; otherwise it falls
  back to `glass-client/target/glass-e2e/`.

The live Pi contract test is ignored by default. Run it explicitly:

```bash
GLASS_LIVE_TEST=1 cargo test --locked --test live_pi -- --ignored --nocapture
```

It sends GET requests to the fixed endpoints, checks required keys, and fails
if a key that exists in the checked-in fixture disappeared from the live
response. It allows additive changes. It also fetches one live aircraft profile
and one live type profile.

The E2E tests need a GPU/Vulkan adapter, but no window. `rust-glass` uses
`Quality::Full` in headless mode. The tests do not compare PNGs byte-for-byte,
because text uses the operating system font and renders differently on each OS.

### CI without a GPU

The plan uses GitHub Actions on Ubuntu with Mesa's software Vulkan driver
(lavapipe) for headless tests:

```bash
sudo apt-get install -y libxkbcommon-dev libwayland-dev mesa-vulkan-drivers
```

The CI workflow itself is Checkpoint 9 work.

## Refresh fixtures

Fixtures are saved JSON responses from the Pi under `tests/fixtures/`.

```bash
cd glass-client
./scripts/capture-fixtures.sh
```

The script:

1. Fetches all fixed endpoints from the two base URLs.
2. Pretty-prints small responses.
3. Trims `/api/aircraft` and `/api/types` to representative rows so each fixture
   stays under 100 KB.
4. Fetches one live aircraft profile and one live type profile.
5. Fetches tar1090 `aircraft.json` and `stats.json`.
6. Writes `manifest.json` with the capture time, source URLs, sample IDs, and
   trimming note.

The synthetic files under `tests/fixtures/edge/` are checked in by hand. The
script does not overwrite them. They cover cases that live data may not contain
at capture time:

- Non-empty emergency log (live `/api/emergencies` is currently `[]`).
- `alt_baro: "ground"`, missing position, and unknown fields in tar1090 data.
- Partial stats object with unknown fields.
- Aircraft rows with null fields and unknown fields.

Refresh fixtures when the Pi schema changes, after a server update, or when a
test starts failing on missing keys. Then run the fixture tests and the live
contract test.

## Project layout

```text
glass-client/
├── PLAN.md                 # design, decisions, test strategy, checkpoints 1–9
├── README.md               # this file
├── Cargo.toml              # dependencies; rust-glass pinned to =0.4.0
├── Cargo.lock              # committed lock file
├── scripts/
│   └── capture-fixtures.sh
├── src/
│   ├── lib.rs              # library root (exposes modules to integration tests)
│   ├── main.rs             # thin desktop entry point
│   ├── app.rs              # GlassClient App skeleton
│   └── theme.rs            # DESIGN.md tokens + rust-glass theme setup
└── tests/
    ├── common/mod.rs       # fixtures, key checks, removed-key drift, PNG writer
    ├── fixtures.rs         # offline fixture contract tests
    ├── live_pi.rs          # ignored live Pi contract test
    ├── e2e.rs              # headless GPU E2E tests
    └── fixtures/
        ├── manifest.json
        ├── plane_stats/    # captured plane-stats endpoint fixtures
        ├── tar1090/        # captured tar1090 fixtures
        └── edge/           # synthetic edge-case fixtures
```

### Planned modules (later checkpoints)

See `PLAN.md` for the full architecture. The main additions are:

- `src/config.rs` — URLs, `--pi`, poll config, validation.
- `src/model.rs` — tolerant serde models for all APIs.
- `src/net.rs` — fetch tasks, timeouts, gzip, snapshot publication.
- `src/poll.rs` — poll scheduler and backoff logic.
- `src/state.rs` — keyed snapshots and connected/stale/offline status.
- `src/fmt.rs` — thousands, age, duration, and altitude formatting.
- `src/views/` — one file per screen.

## How it works

- `src/main.rs` sets the window options and calls `rust_glass::run` with
  `GlassClient::default()`.
- `GlassClient` implements the rust-glass `App` trait. `setup` applies the theme.
  `update` describes the whole UI every frame.
- The backdrop gradient is drawn first. Glass panels need content behind them.
- Widgets create accessibility nodes automatically. Custom-painted content must
  call `ui.access(...)` to create a node.
- `tests/e2e.rs` uses `rust_glass::headless::Headless` to run the real app
  without a window. It sends scripted pointer events and reads the accessibility
  tree and framebuffer.
- `Headless` has no window, so `ctx.waker()` returns `None` there. A real window
  returns `Some(Waker)`. Later pollers must treat the waker as optional.
- The plan keeps all HTTP on tokio tasks. `App::update` only reads snapshots.
  Poll results wake the UI with the rust-glass waker. Relative ages use
  `ctx.request_repaint_after(1s)`.

## Maintenance rules

- **Work one checkpoint at a time.** Each checkpoint ends with the gate above
  plus its checkpoint-specific live/E2E/manual check. Do not start the next
  checkpoint until the gate is green.
- **Keep `PLAN.md` and this README current.** Update the status table and the
  checkpoint notes when a checkpoint completes.
- **Pin `rust-glass`.** It is pre-1.0. Keep UI calls inside `app.rs` and
  `views/` so an upgrade is contained.
- **Keep HTTP out of `update()`.** The UI thread reads snapshots only.
- **Handle schema drift twice.** Use tolerant serde (`Option`,
  `#[serde(default)]`, ignore unknown fields) for runtime stability. Use
  explicit required-key checks and the live contract test for early warning.
- **Refresh fixtures instead of hand-editing captured files.** Keep synthetic
  edge fixtures separate under `tests/fixtures/edge/`.
- **Keep fixtures under 100 KB.** Trim large arrays to representative samples.
  Generate large row counts in code for performance tests.
- **Do not golden-diff screenshots across operating systems.** Assert through
  the accessibility tree and state. Save PNGs for human review.
- **Add accessibility nodes to custom paint.** Charts and custom tables must
  expose labels or values for tests and screen readers.
- **Treat URLs as LAN/Tailscale only.** The APIs have no authentication. Do not
  add internet exposure.
- **Remember `target/` is ignored.** PNG artifacts are local/CI review files,
  not committed.

## Checkpoints

| # | Checkpoint | Status |
|---|---|---|
| 1 | De-risk, harness, fixture harvest | Complete |
| 2 | Walking skeleton and first fetch | Next |
| 3 | Full models and contract coverage | Planned |
| 4 | State machine, scheduler, demand polling | Planned |
| 5 | Shell, theme, navigation, status | Planned |
| 6 | Overview and Live | Planned |
| 7 | Fleet and aircraft profile | Planned |
| 8 | Remaining screens | Planned |
| 9 | Resilience, performance, docs, release | Planned |

## Troubleshooting

**The window does not open or exits with a Vulkan error.**
Check the Vulkan adapter:

```bash
vulkaninfo --summary
```

The workstation may print a loader warning about `liblsfg-vk-layer.so`. That
warning is harmless if `vulkaninfo` still lists the NVIDIA GPU. The headless
tests fail with "no graphics adapter" if Vulkan cannot create an adapter.

**Headless tests fail on a machine without a GPU.**
Headless rendering still needs Vulkan. Install Mesa's software Vulkan driver
(`mesa-vulkan-drivers` on Debian/Ubuntu) or run the GPU tests on a GPU host.
The fixture tests do not need a GPU:

```bash
cargo test --locked --test fixtures
```

**The live Pi test fails.**
Check the Pi is reachable and the `adsb` profile is up:

```bash
curl -sS http://raspberrypi:8081/api/stats | head -c 200
curl -sS http://raspberrypi:8080/data/aircraft.json | head -c 200
```

Use `PLANE_STATS_URL` and `TAR1090_URL` if the host name is different. Check
Tailscale or LAN DNS if `raspberrypi` does not resolve.

**`cargo` fails on the Rust version.**
rust-glass 0.4.0 requires Rust 1.90 or newer. Run `rustc --version` and
`cargo --version`.

**The window is slow or blurry.**
Use the release build: `cargo run --release`. Debug builds are much slower.
Check that the NVIDIA driver is active with `vulkaninfo --summary`.

## Scope and limitations

- Read-only client. It does not write to plane-stats or tar1090.
- No embedded map. The tar1090 map stays in the browser. The client provides a
  link to it when implemented.
- No authentication. Use it on a trusted LAN or Tailscale network only.
- Linux/Vulkan is the primary target. Windows/DX12 and macOS/Metal support comes
  from rust-glass but is not gated on this workstation.
- The skeleton has no network connection yet. Real data starts in Checkpoint 2.
