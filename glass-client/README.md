# glass-client

A native read-only desktop dashboard for the Pi's plane-stats and tar1090 data,
rendered with [`rust-glass`](https://github.com/MasterKPG/rust-glass) on a GPU.

The full design, API notes, test strategy, and checkpoints live in
[`PLAN.md`](./PLAN.md). This README covers how to run, test, and maintain the
client.

## Status

**Checkpoint 7 of 9 is complete.** Fleet and the aircraft profile are real
screens. Fleet uses server-side filtering and sorting with a debounced search,
all web-query filters, responsive columns, local 100-row paging, latest-wins
requests, and retained rows while a new query loads. Selecting a row opens the
profile with identity, enrichment, route, records, last-observed values,
callsigns, schedule, visits, tar1090 links, and a type link. The remaining tabs
are placeholders until Checkpoint 8.

| Part | Status |
|---|---|
| Dashboard shell: backdrop, header, sidebar, content panel | Working |
| Design colour tokens, theme setup, custom paint helpers | Working |
| Navigation across Overview, Live, Fleet, Today, Activity, Records, Countries, Coverage, Types, Feed | Working |
| Global connected/stale/offline/loading status pill with age | Working |
| Loading, empty, and stale state notes | Working |
| Reduced motion / reduced transparency flags | Working |
| Overview: live overhead, summary cards, feeder card, emergencies | Working |
| Live: 1 Hz table, `/api/live` join, range sort, ground/missing fields | Working |
| Live tar1090 map links (`OpenUrl`) | Working |
| Fleet: server-side filters/sort, debounced search, country/alt range, clear all | Working |
| Fleet: responsive columns, 100-row pager, retained rows, latest-wins | Working |
| Fleet tar1090 map links and profile row selection | Working |
| Aircraft profile: identity, enrichment, route, records, observed, callsigns | Working |
| Aircraft profile: schedule bars/summary, visits, tar1090 links, type link | Working |
| Profile nullable enrichment/route tolerant handling | Working |
| Empty/no-data vs zero-aircraft live states | Working |
| Shared formatters (`fmt.rs`) for units, ranges, bearings, age, duration, UTC | Working |
| Config, `--pi`, URL/poll/theme environment variables | Working |
| Tolerant serde models for all plane-stats and tar1090 endpoints | Working |
| Custom tar1090 altitude handling (`"ground"`, null, feet) | Working |
| Shared scheduler for all fixed endpoints | Working |
| Per-endpoint timeouts, 2× backoff to 60 s, reset on success | Working |
| Per-endpoint snapshots + connected/stale/offline classification | Working |
| Keyed fleet/profile/type snapshots + latest-wins generations | Working |
| Demand signals for Fleet, aircraft profile, and type profile | Working |
| Bounded keyed cache (8 entries per resource) | Working |
| Coalesced UI waker + 1 Hz age repaint | Working |
| No `/api/aircraft` polling while Fleet is closed | Working |
| Fixture capture script and checked-in fixtures | Working |
| Edge fixtures for every model | Working |
| Offline fixture contract tests + model tests + unit tests | Working |
| Mock HTTP server, fetch, cadence, demand, backoff tests | Working |
| Live Pi contract test (typed models + removed-key drift) | Working |
| Headless GPU E2E shell, navigation, Overview, Live, Fleet, profile, mutation tests + PNG artifacts | Working |
| Remaining dashboard screens | Planned — Checkpoint 8 |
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

- A static night gradient with a faint instrument grid.
- A header with `plane-stats`, `NATIVE FLIGHT DECK`, and the global status pill
  (`loading`, `connected · Ns ago`, `stale · Ns ago`, or `offline · no data`).
- Sidebar tabs for Overview, Live, Fleet, Today, Activity, Records, Countries,
  Coverage, Types, and Feed.
- A real **Overview** screen: live overhead table, summary cards, feeder
  status, and recent emergencies.
- A real **Live** screen: 1 Hz aircraft table joined with `/api/live`, sorted by
  range, with altitude/speed/climb/range/bearing/seen columns and a `Map` link
  that opens `http://<pi>:8080/?icao=<hex>` in the browser.
- A real **Fleet** screen: debounced search, all server filter chips, country
  and altitude fields, sortable headers, `Clear all`, paged results (100 rows
  per page), retained previous rows while updating, and `Map` links. Click a
  row to open its aircraft profile.
- An **aircraft profile** opened from a Fleet row: latest state cards, identity
  and enrichment, route, records, last observed, callsigns, schedule bars and
  summary, visits, tar1090 map/trace links, and a type link. `Back to fleet`
  returns with search, filters, and page state preserved.
- Placeholder glass cards for the remaining screens until Checkpoint 8.
- Loading, empty, stale, and zero-aircraft notes when applicable.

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
  checks every edge fixture (including null profile enrichment/route), and
  verifies malformed payloads return errors without panics.
- **`tests/net.rs`** — checks JSON fetch success, request path logging, HTTP
  503, malformed JSON, and timeouts.
- **`tests/poll.rs`** — starts the mock server with all fixture routes. It
  checks fixed endpoint paths and cadence, no demand polling before demand, no
  `/api/aircraft` polling while Fleet is closed, canonical Fleet query params,
  latest-wins discarded responses, demand switching without unrelated fetches,
  stale-data retention, error isolation, backoff retry bounds, recovery, and
  that a failing profile does not delay stats polling.
- **`tests/fleet.rs`** — drives the real app against the mock server. It checks
  Fleet fixture rendering and map links; search debounce; combined filter/country/
  altitude exact query encoding; sort toggle direction and query params; Clear
  all reset; previous rows retained while updating; delayed old response
  discarded; profile request/selection; profile accessibility values; map link;
  Back preserving filters/search; and the Type link switching to Types with type
  profile demand. PNG artifacts: `checkpoint-7-fleet.png`,
  `checkpoint-7-profile.png`.
- **`tests/e2e.rs`** — runs the real app with `rust-glass::headless::Headless`.
  It checks the shell backdrop, accessibility labels/roles, gradient and
  sky-blue custom-paint pixels, all 10 navigation tabs by scripted clicks with
  Fleet-only demand, active tab/content title/status pill in the accessibility
  tree, loading/connected/stale/empty states, reduced motion/transparency flags,
  idle behavior, and the 1 Hz age repaint deadline. It also checks Overview
  fixture values/feed/emergencies, Live join/sort/ground/missing fields/tar1090
  link, empty vs zero-aircraft states, and a mock-server mutation sequence
  (appear, move, ground, disappear, join, empty). PNG artifacts go to:

  ```text
  target/glass-e2e/checkpoint-5-shell.png
  target/glass-e2e/checkpoint-6-overview.png
  target/glass-e2e/checkpoint-6-live.png
  target/glass-e2e/checkpoint-7-fleet.png
  target/glass-e2e/checkpoint-7-profile.png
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
and one live type profile and parses both into their typed models. Profile
`enrichment` and `route` are optional because the live API returns `null` for
some aircraft.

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
│   ├── fmt.rs              # shared unit, range, bearing, age, UTC formatting
│   ├── model.rs            # tolerant serde models for all endpoints
│   ├── state.rs            # snapshots, keyed caches, demand, coalesced waker
│   ├── net.rs              # HTTP client and generic JSON fetch/error mapping
│   ├── poll.rs             # scheduler, backoff, endpoint URLs, poll tasks
│   ├── app.rs              # GlassClient App shell, layout, 1 Hz age repaint
│   ├── theme.rs            # DESIGN.md tokens + rust-glass theme setup
│   └── views/
│       ├── mod.rs          # Tab definitions, ViewState, screen dispatch
│       ├── components.rs   # backdrop, header/status pill, nav, states, cards
│       ├── overview.rs     # Overview screen
│       ├── live.rs         # live join/sort/table and map links
│       ├── fleet.rs        # Fleet filters/sort/paging/table and state
│       └── profile.rs      # aircraft profile panels, tables, links
└── tests/
    ├── common/
    │   ├── mod.rs          # fixtures, key checks, removed-key drift, PNG writer
    │   └── mock.rs         # tiny async mock HTTP server
    ├── fixtures.rs         # offline fixture contract tests
    ├── models.rs           # fixture/edge/malformed model deserialization tests
    ├── net.rs              # JSON fetch, error, and timeout tests
    ├── poll.rs             # cadence, demand, latest-wins, backoff tests
    ├── live_pi.rs          # ignored live Pi contract test
    ├── e2e.rs              # headless GPU E2E tests
    ├── fleet.rs            # Fleet/profile interaction and query E2E tests
    └── fixtures/
        ├── manifest.json
        ├── plane_stats/    # captured plane-stats endpoint fixtures
        ├── tar1090/        # captured tar1090 fixtures
        └── edge/           # synthetic edge-case fixtures
```

### Planned modules (later checkpoints)

See `PLAN.md` for the full architecture. The main additions are:

- `src/views/` — remaining real screens (Today, Activity, Records, Countries,
  Coverage, Types, Feed) replacing the shell placeholders.
- Type profile UI wired to the existing `selected_type` state and type demand.

## How it works

```mermaid
flowchart LR
    Env["--pi / env"] --> Config["config.rs"]
    Main["main.rs"] --> Config
    Main --> Runtime["tokio runtime"]
    Runtime --> Poller["poll.rs fixed + demand tasks"]
    Poller -->|"fixed endpoints + backoff"| Pi["Pi :8081 and :8080"]
    Pi -->|JSON| Model["model.rs"]
    Model --> State["state.rs snapshots"]
    UI["views/Fleet/profile via ViewState"] -->|"Fleet query + profile/type keys"| State
    State -->|"coalesced Waker + 1 Hz age deadline"| App["app.rs GlassClient"]
    App -->|"reads snapshots, never HTTP"| Panel["rust-glass shell window"]
```

- `src/main.rs` initializes tracing, loads `Config`, creates a two-worker tokio
  runtime, creates `SharedState` and the reqwest client, then spawns the shared
  poller. It calls `rust_glass::run` and keeps the runtime alive until the
  window closes. It aborts the poller and shuts down the runtime after `run`
  returns.
- `src/config.rs` parses defaults, environment variables, and `--pi`. The parse
  function takes a closure for environment lookup, so tests do not mutate
  process environment variables. Base URLs gain a trailing slash so later
  relative joins preserve any path prefix. `PollConfig` also carries injectable
  intervals, timeouts, and the device backoff cap (60 s by default).
- `src/state.rs` stores one typed `Snapshot` per fixed endpoint plus keyed
  `KeyedSnapshots` for Fleet, aircraft profile, and type profile. Every snapshot
  holds data, `fetched_at`, `last_error`, `attempts`, and `generation`; status
  classifies it as loading, connected, stale, or offline. Keyed resources use
  latest-wins generations and a bounded 8-entry cache. `Demand` is published
  through a `watch` channel; activating/deactivating a keyed resource bumps its
  generation synchronously so stale responses are discarded. Publish calls
  request a UI wake; multiple requests coalesce until the app acknowledges its
  frame.
- `src/net.rs` sends requests with a per-request timeout and gzip support.
  Errors carry a short UI reason (`request timed out`, `request failed`,
  `HTTP 503`, `invalid JSON`) and a full detail string for logs.
- `src/poll.rs` defines the fixed endpoint set, URL builders, `ResourceSchedule`
  (manual-clock-testable backoff), and the async poller. Every fixed endpoint
  runs its own loop and timeout. Failed polls double the delay up to the cap;
  success resets it. The demand watcher starts, cancels, and restarts Fleet,
  aircraft-profile, and type-profile tasks when their key/generation changes.
  Fleet uses canonical server query parameters and is never polled while
  closed.
- `src/app.rs` implements rust-glass `App`. In `setup`, it applies the theme and
  stores `ctx.waker()` when present. `Headless` has no window, so its waker is
  `None`; the app must tolerate that. In `update`, it acknowledges any pending
  wake, computes the aggregate status, paints the static backdrop, header with
  status pill, sidebar navigation, and content panel, then delegates the active
  screen to `views`. It keeps `ViewState` for Fleet search/filters/paging/profile
  selection and selected type designator, clears the profile when leaving Fleet,
  handles screen actions (type-profile navigation), and calls `sync_demand` so
  the poller only fetches Fleet while the list is visible, the selected profile
  while it is open, and the selected type on the Types screen. While a
  last-success age is visible it requests a repaint after 1 second. It never
  does HTTP on the UI thread.
- `src/views/` holds the UI. `Tab` lists the 10 screens and their metadata;
  `ViewState` and `ScreenAction` carry state/actions across frames.
  `components.rs` paints the DESIGN.md backdrop, status pill, nav, state notes,
  stat cards, key/value grids, and glass cards using tokens from `theme.rs`,
  and adds accessibility nodes for custom-painted elements.
  `views/live.rs` joins tar1090 rows with `/api/live`, sorts by range, formats
  columns, and emits `OpenUrl` host commands for tar1090 links.
  `views/overview.rs` composes the live overhead panel, summary cards, feeder
  key/value grid, and recent emergencies.
  `views/fleet.rs` owns `FleetState`, debounced search (400 ms), all server
  filters/chips, country/altitude fields, sortable headers, `Clear all`,
  responsive table columns, 100-row paging, retained rows, latest-wins display,
  row selection, and map links. `views/profile.rs` renders the profile from the
  keyed `/api/aircraft/:hex` snapshot: latest state, identity/enrichment/route,
  records, last observed, callsigns, schedule bars/summary, visits, tar1090
  links, and type navigation. `fmt.rs` holds shared number, altitude, speed,
  climb, range, bearing, age, duration, and UTC formatters.
- The poller publishes into shared state and calls `Waker::wake()` through the
  coalescing gate. rust-glass draws only when something changes, so the wake is
  what shows new data without waiting for mouse movement.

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
| 4 | State machine, scheduler, demand polling | Complete |
| 5 | Shell, theme, navigation, status | Complete |
| 6 | Overview and Live | Complete |
| 7 | Fleet and aircraft profile | Complete |
| 8 | Remaining screens | Next |
| 9 | Resilience, performance, docs, release | Planned |

## Troubleshooting

**The status pill shows `offline · no data` or `state: empty`.**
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
cargo test --locked --test poll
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
- No embedded map. The tar1090 map stays in the browser. Live table rows have a
  `Map` link that opens tar1090 in the default browser.
- No authentication. Use it on a trusted LAN or Tailscale network only.
- Linux/Vulkan is the primary target. Windows/DX12 and macOS/Metal support comes
  from rust-glass but is not gated on this workstation.
- Overview, Live, Fleet, and the aircraft profile are implemented. The other
  seven tabs are shell placeholders until Checkpoint 8. The profile type link
  already switches to Types and selects type-profile demand; the Types view
  renders that demand in Checkpoint 8.
- Fleet fetches the full filtered `/api/aircraft` list and pages locally 100
  rows at a time; it does not send a `page` parameter because the server API
  returns the full list. Search/filters/sort are sent to the server using the
  web UI's query parameter order and encoding.
- Aircraft profile `enrichment` and `route` are optional; live responses can
  return `null` for them.
- The shell uses no animation; reduced-motion is honored by immediate state
  changes and reduced-transparency uses opaque surfaces instead of clear glass.
- Polling uses the production 60 s backoff cap; tests inject shorter intervals
  and caps through `PollConfig`.
