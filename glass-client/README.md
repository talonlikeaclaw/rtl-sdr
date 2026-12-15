# glass-client

A native read-only desktop dashboard for the Pi's plane-stats and tar1090 data,
rendered with [`rust-glass`](https://github.com/MasterKPG/rust-glass) on a GPU.

The full design, API notes, test strategy, and checkpoints live in
[`PLAN.md`](./PLAN.md). This README covers how to run, test, and maintain the
client.

## Status

**Checkpoint 3 of 9 is complete.** All plane-stats and tar1090 endpoints now
have tolerant serde models and fixture/edge test coverage. The running app
still only fetches `/api/stats`; navigation and the other screens are not
implemented yet.

| Part | Status |
|---|---|
| Desktop skeleton window (gradient, glass panel, button) | Working |
| Design colour tokens and dark theme setup | Working |
| Config, `--pi`, URL/poll/theme environment variables | Working |
| Tolerant serde models for all plane-stats and tar1090 endpoints | Working |
| Custom tar1090 altitude handling (`"ground"`, null, feet) | Working |
| `/api/stats` fetch task, timeout, gzip, shared snapshot, UI waker | Working |
| First frame loading state + fetched `all-time aircraft` value | Working |
| `/api/stats` error state keeps last good data | Working |
| Fixture capture script and checked-in fixtures | Working |
| Edge fixtures for every model | Working |
| Offline fixture contract tests + model tests + unit tests | Working |
| Mock HTTP server and fetch/poll tests | Working |
| Live Pi contract test (typed models + removed-key drift) | Working |
| Headless GPU E2E smoke tests + PNG artifacts | Working |
| Shared scheduler, per-endpoint backoff, demand polling | Planned — Checkpoint 4 |
| Navigation and real dashboard screens | Planned — Checkpoints 5–8 |
| Resilience polish, docs polish, CI workflow | Planned — Checkpoint 9 |

Check `PLAN.md` for the complete checkpoint list. Update the table above at the
end of each checkpoint.

## Requirements

- **Rust 1.90 or newer** (rust-glass minimum). Verified on this workstation with
  Rust 1.94.1 and `cargo`/`rustc` on `PATH`.
- **A GPU with Vulkan** on Linux. The target workstation has an RTX 4070 Ti
  Super. Windows/DX12 and macOS/Metal are supported by rust-glass 0.4.0, but
  Linux/Vulkan is the gated target.
- **A desktop session** (X11 or Wayland) for the windowed app.
- **Network route to the Pi** (LAN or Tailscale) for the live app, fixture
  capture, and the live contract test. Offline tests do not need the Pi.
- `curl` and `jq` for `scripts/capture-fixtures.sh`.
- `rustfmt` and `clippy` for the checkpoint gate.

`rust-glass` is pinned to `=0.4.0` in `Cargo.toml`. Keep the exact pin unless
you deliberately update the UI code for a new version.

## Run the app

With the default Pi host name (`raspberrypi`):

```bash
cd glass-client
cargo run --release
```

With your own Pi host name:

```bash
cd glass-client
cargo run --release -- --pi raspberrypi
cargo run --release -- --pi 192.168.1.50
```

Or use the already-built release binary:

```bash
./glass-client/target/release/glass-client --pi raspberrypi
```

from the repository root, or:

```bash
cd glass-client
./target/release/glass-client --pi raspberrypi
```

If the binary is missing or stale, build it first:

```bash
cd glass-client
cargo build --release --locked
```

Close the window normally to exit. The current window contains:

- A dark gradient backdrop and one centered glass panel.
- The `glass-client` heading and a custom-painted mint label.
- A `Smoke test` button and counter.
- A stats line with one of these values:
  - `stats: waiting for data` before the first fetch completes.
  - `all-time aircraft: <N>` after `/api/stats` succeeds.
  - `stats error: <reason>` if the fetch fails with no prior data.
  - `last stats error: <reason>` under the last good value after a later
    failure.

Compare the displayed value with the API:

```bash
curl -sS http://raspberrypi:8081/api/stats | jq .total_aircraft
```

The first frame shows before the network call blocks. A slow or offline Pi must
not freeze the window.

## Configuration

The binary reads command-line arguments and environment variables at startup.
`--pi <host>` overrides both URL environment variables.

| Setting | Default | Meaning |
|---|---|---|
| `--pi <host>` | none | Sets plane-stats to `http://<host>:8081` and tar1090 to `http://<host>:8080`. Host name or IP only: no scheme, port, or path. |
| `PLANE_STATS_URL` | `http://raspberrypi:8081` | plane-stats API base URL. Must be `http` or `https`, with no query, fragment, or credentials. |
| `TAR1090_URL` | `http://raspberrypi:8080` | tar1090 base URL. Same validation rules. |
| `GLASS_POLL_LIVE_SECS` | `1` | tar1090 live feed interval. |
| `GLASS_POLL_FAST_SECS` | `10` | plane-stats fast tier, such as `/api/live`. |
| `GLASS_POLL_SLOW_SECS` | `30` | plane-stats 30-second tier. `/api/stats` currently uses this interval. |
| `GLASS_POLL_IDLE_SECS` | `60` | plane-stats 60-second tier. |
| `GLASS_REDUCE_MOTION` | `0` | Set to `1`/`true`/`yes`/`on` to reduce motion in rust-glass. |
| `GLASS_REDUCE_TRANSPARENCY` | `0` | Set to `1`/`true`/`yes`/`on` to make glass denser. |
| `RUST_LOG` | `info` | tracing filter. Use `RUST_LOG=glass_client=debug` to log successful polls without flooding dependency debug logs. |

Invalid URLs, invalid intervals, invalid boolean values, missing `--pi` values,
and unknown arguments cause a clear startup error. They do not panic.

The client stays on the LAN/Tailscale only. The APIs have no authentication.

## Test and verify

Run the checkpoint gate from `glass-client/`:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

The default test run includes:

- **Unit tests in `src/`** — config parsing and precedence, snapshot
  publish/success/error retention, waker safety, tar1090 altitude parsing, and
  tar1090 aircraft helpers.
- **`tests/fixtures.rs`** — validates every fixture, nested endpoint shapes,
  synthetic edge fixtures, and fixture size limits.
- **`tests/models.rs`** — deserializes every fixture into its typed model,
  checks every edge fixture, and verifies malformed payloads return errors
  without panics.
- **`tests/net.rs`** — starts the mock HTTP server. It checks fixture fetch,
  request path logging, HTTP 503, malformed JSON, timeouts, and poller
  publication into shared state.
- **`tests/e2e.rs`** — runs the real app with `rust-glass::headless::Headless`.
  It checks accessibility labels/roles, gradient pixels, custom-paint pixels,
  scripted button clicks, first-frame loading state, and the fetched stats value
  after the poller publishes. PNG artifacts go to:

  ```text
  target/glass-e2e/checkpoint-1-skeleton.png
  target/glass-e2e/checkpoint-2-stats.png
  ```

  The path uses `CARGO_TARGET_TMPDIR` when Cargo sets it; otherwise it falls
  back to `glass-client/target/glass-e2e/`.

The live Pi contract test is ignored by default. Run it explicitly:

```bash
GLASS_LIVE_TEST=1 cargo test --locked --test live_pi -- --ignored --nocapture
```

It sends GET requests to the fixed endpoints, checks required keys, parses each
live response into its typed model, and fails if a key that exists in the
checked-in fixture disappeared from the live response. Object responses are
compared recursively; arrays of objects are compared only when their rows have
a uniform key set, so optional per-aircraft tar1090 fields do not cause false
drift. Additive changes are allowed. It also fetches one live aircraft profile
and one live type profile and parses both into their typed models.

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
- Minimal/null/unknown-field forms for today, feed, activity, records,
  coverage, polar, types, countries, aircraft profile, type profile, and
  tar1090 stats.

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
│   ├── main.rs             # config, tracing, tokio runtime, poller, run()
│   ├── config.rs           # URLs, PollConfig, --pi/env parsing and validation
│   ├── model.rs            # tolerant serde models for all endpoints
│   ├── state.rs            # SharedState, Snapshot, publish/error, waker
│   ├── net.rs              # HTTP client, fetch_stats, poll_stats_loop
│   ├── app.rs              # GlassClient App
│   └── theme.rs            # DESIGN.md tokens + rust-glass theme setup
└── tests/
    ├── common/
    │   ├── mod.rs          # fixtures, key checks, removed-key drift, PNG writer
    │   └── mock.rs         # tiny async mock HTTP server
    ├── fixtures.rs         # offline fixture contract tests
    ├── models.rs           # fixture/edge/malformed model deserialization tests
    ├── net.rs              # fetch, error, timeout, and poller tests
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

- `src/poll.rs` — shared poll scheduler and per-endpoint backoff.
- `src/fmt.rs` — thousands, age, duration, and altitude formatting.
- `src/views/` — one file per screen.
- Fetchers for live, fleet, activity, records, coverage, countries, types,
  aircraft profile, feed, and tar1090. Models for all of these are already
  present.

## How it works

```mermaid
flowchart LR
    Env["--pi / env"] --> Config["config.rs"]
    Main["main.rs"] --> Config
    Main --> Runtime["tokio runtime"]
    Runtime --> Poller["net.rs poll_stats_loop"]
    Poller -->|GET /api/stats| Pi["Pi :8081"]
    Pi -->|JSON| Model["model.rs Stats"]
    Model --> State["state.rs SharedState"]
    State -->|"optional Waker wake"| App["app.rs GlassClient"]
    App -->|"reads snapshot, never HTTP"| Panel["rust-glass window"]
```

- `src/main.rs` initializes tracing, loads `Config`, creates a two-worker tokio
  runtime, creates `SharedState` and the reqwest client, then spawns
  `poll_stats_loop`. It calls `rust_glass::run` and keeps the runtime alive
  until the window closes. It aborts the poll task and shuts down the runtime
  after `run` returns.
- `src/config.rs` parses defaults, environment variables, and `--pi`. The parse
  function takes a closure for environment lookup, so tests do not mutate
  process environment variables. Base URLs gain a trailing slash so later
  relative joins preserve any path prefix.
- `src/state.rs` stores `Snapshot<Stats>` with `data`, `fetched_at`,
  `last_error`, and `attempts`. A successful publish replaces data and clears
  the error. A failed publish keeps the last good data and sets the error.
  Writes call `wake()` if a window waker is stored.
- `src/net.rs` sends requests with a per-request timeout and gzip support.
  Errors carry a short UI reason (`request timed out`, `request failed`,
  `HTTP 503`, `invalid JSON`) and a full detail string for logs. The poll loop
  fetches immediately, publishes success or failure, then sleeps for the
  interval. It is a simple loop for Checkpoint 2. Checkpoint 4 replaces it with
  the shared scheduler and 2× backoff.
- `src/app.rs` implements rust-glass `App`. In `setup`, it applies the theme and
  stores `ctx.waker()` when present. `Headless` has no window, so its waker is
  `None`; the app must tolerate that. In `update`, it copies the current stats
  snapshot, paints the backdrop and panel, and shows the loading, value, or
  error line. It never does HTTP on the UI thread.
- The poller publishes into shared state and calls `Waker::wake()`. rust-glass
  draws only when something changes, so the wake is what shows new data without
  waiting for mouse movement.

## Maintenance rules

- **Work one checkpoint at a time.** Each checkpoint ends with the gate above
  plus its checkpoint-specific live/E2E/manual check. Do not start the next
  checkpoint until the gate is green.
- **Keep `PLAN.md` and this README current.** Update the status table and the
  checkpoint table when a checkpoint completes.
- **Pin `rust-glass`.** It is pre-1.0. Keep UI calls inside `app.rs` and
  `views/` so an upgrade is contained.
- **Keep HTTP out of `update()`.** The UI thread reads snapshots only.
- **Handle schema drift twice.** Use tolerant serde (`Option`,
  `#[serde(default)]`, ignore unknown fields) for runtime stability. Use
  explicit required-key checks and the live contract test for early warning.
- **Keep config tests pure.** Pass argument and environment values into
  `Config::parse`; do not mutate process environment variables in tests.
- **Test polling with the mock server.** Use short test intervals and bounded
  waits. Never wait for real 30- or 60-second sleeps in tests.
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
| 2 | Walking skeleton and first fetch | Complete |
| 3 | Full models and contract coverage | Complete |
| 4 | State machine, scheduler, demand polling | Next |
| 5 | Shell, theme, navigation, status | Planned |
| 6 | Overview and Live | Planned |
| 7 | Fleet and aircraft profile | Planned |
| 8 | Remaining screens | Planned |
| 9 | Resilience, performance, docs, release | Planned |

## Troubleshooting

**The window shows `stats error: ...`.**
Check that the Pi is reachable and the `adsb` profile is up:

```bash
curl -sS http://raspberrypi:8081/api/stats | head -c 200
curl -sS http://raspberrypi:8080/data/aircraft.json | head -c 200
```

Use `--pi <host>` or `PLANE_STATS_URL` if the host name is different. Check
Tailscale or LAN DNS if `raspberrypi` does not resolve. Run with
`RUST_LOG=glass_client=debug` to see successful poll logs and full error details
without dependency debug output.

**The app exits with a configuration error.**
Read the message. Common causes: `--pi` contains `http://` or a port, an
interval is `0` or not a number, or a base URL has a query string or an
unsupported scheme. `--pi` accepts a host name or IP only.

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
The fixture, config, model, state, and net tests do not need a GPU:

```bash
cargo test --locked --test fixtures
cargo test --locked --test models
cargo test --locked --test net
```

**The live Pi test fails.**
Check the Pi is reachable. Use `PLANE_STATS_URL` and `TAR1090_URL` if the host
name is different. The live test checks schema drift; run
`./scripts/capture-fixtures.sh` after a server update if only fixture keys are
missing.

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
- Only `/api/stats` is connected so far. The remaining endpoints, navigation,
  tables, charts, and backoff arrive in later checkpoints.
