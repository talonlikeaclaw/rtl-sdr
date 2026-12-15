# glass-client — native rust-glass dashboard

Plan for a native desktop client that reads the Pi's APIs and renders them in
[`rust-glass`](https://github.com/MasterKPG/rust-glass) on a LAN host with a GPU
(target: RTX 4070 Ti Super, Vulkan/DX12).

## Scope

**In scope:** a separate read-only Rust desktop app in `glass-client/` that
polls the Pi's HTTP endpoints and shows the plane-stats data with the Liquid
Glass look.

**Not in scope:** server changes, writes to plane-stats/tar1090, a map renderer
(open tar1090 in the browser for the map), Docker/Pi deployment, auth, internet
exposure.

Nothing on the Pi changes. The Pi already exposes everything needed:

- `http://<pi>:8081` — plane-stats JSON API, bound `0.0.0.0`.
- `http://<pi>:8080` — tar1090 `data/aircraft.json` / `data/stats.json`, 1 Hz.

The APIs are unversioned and unauthenticated: keep the client on LAN/Tailscale
only, and treat server schema changes as a client breakage risk (use
`#[serde(default)]` and `Option` on optional fields, ignore unknown fields).

### Screens

The web UI's pages are Dashboard, Today, Activity, Types, Records, Countries,
Coverage; Feed and Emergencies are Dashboard panels. The native shell keeps the
web parity screens and adds client-specific views:

- **Overview** — today summary cards, live overhead, feeder card, recent
  emergencies, "open map" action.
- **Live** — 1 Hz tar1090 table joined with `/api/live`.
- **Fleet** — server-filtered/sorted fleet table + search.
- **Aircraft profile** — selected from Fleet/Live (`/api/aircraft/:hex`).
- **Today** — summary, 24-hour histogram, records, new arrivals.
- **Activity** — 7×24 heatmap and chart series.
- **Records**.
- **Coverage** — coverage summary and polar plot.
- **Countries** — country table (adds the web `/countries` screen).
- **Types** — type grid + type profile (`/api/type/:code`, opened from Types or
  an aircraft profile).
- **Feed** — feeder + network detail; shares the single `/api/feed` snapshot
  with the Overview feeder card.
- **Emergencies** — an Overview panel only (no separate tab; `/api/emergencies`
  supports `?limit=1..500`).

## Host requirements

- Rust 1.90+ (verified on this workstation: Rust 1.94.1, `rustfmt` and `clippy`
  available) and `cargo`.
- Primary target: **Linux/Vulkan** on this workstation (verified RTX 4070 Ti
  Super, Vulkan 1.4). Windows/DX12 and macOS/Metal are supported by rust-glass
  0.4.0 and should stay buildable, but Linux is the gated target.
- Pin `rust-glass = "=0.4.0"` in `Cargo.toml` and commit `Cargo.lock`.
  rust-glass is pre-1.0 and its API moves; keep UI calls isolated in
  `app.rs`/`views/`.
- Network route to the Pi (LAN IP or Tailscale, e.g. `raspberrypi`).
- Build and run on the desktop: `cd glass-client && cargo run --release -- --pi raspberrypi`.

## Architecture

Single binary, one thread for the UI, async tasks for I/O.

```
glass-client/
  Cargo.toml
  Cargo.lock
  README.md
  scripts/
    capture-fixtures.sh
  src/
    lib.rs           # exposes modules/App for integration tests
    main.rs          # config, tracing, tokio runtime, poller, run(Options, App)
    config.rs        # URLs, PollConfig, CLI/env parsing
    model.rs         # serde structs mirroring the APIs (tolerant defaults)
    net.rs           # fetchers, timeout/backoff, snapshot publication
    poll.rs          # poll scheduler/backoff logic + PollConfig (pure)
    state.rs         # Shared = Arc<RwLock<Data>>; keyed snapshots and status
    app.rs           # App impl: tabs, routing, theme, redraw scheduling
    theme.rs         # DESIGN.md tokens, materials, custom text helpers
    fmt.rs           # thousands, age, duration, altitude formatting
    views/
      overview.rs    # today summary, live overhead, feeder, emergencies
      live.rs        # live overhead table (1 Hz tar1090)
      fleet.rs       # fleet table, search/filter/sort
      today.rs       # today digest + hour histogram
      activity.rs    # heatmap + line charts
      records.rs     # records
      coverage.rs    # coverage/polar
      countries.rs   # country breakdown
      types.rs       # type dex + type profile
      aircraft.rs    # single-aircraft profile
      feed.rs        # feeder/network detail
  tests/
    fixtures/        # captured + synthetic JSON fixtures
    common/mod.rs    # fixture loader, mock server, Headless harness/PNG writer
    fixtures.rs      # fixture validity/key-contract tests (no GPU)
    live_pi.rs       # ignored live Pi contract test
    e2e.rs           # headless App E2E against a mock server
```

### Data flow

- `net.rs`/`state.rs` hold one keyed `Snapshot<T>` per endpoint/resource:
  parsed data, `fetched_at`, `last_error`, `generation`, and status
  (`connected` / `stale` / `offline`). Fixed endpoints use a static key;
  `/api/aircraft` query results, `/api/aircraft/:hex`, and `/api/type/:code`
  use keyed resources with latest-wins generations and a small bounded cache.
- Backoff and error state are per endpoint/resource; a failing profile must not
  delay `/api/stats`.
- `net.rs` spawns tokio tasks that poll and publish into shared state; the UI
  thread only reads the latest snapshot — **never do HTTP in `update()`**.
- On publish, wake the UI. Verified against rust-glass 0.4.0:
  `ctx.waker()` returns `Option<Waker>` (`Some` with a real window, `None` in
  `Headless`), and `Waker::wake()` requests a frame from another thread. Capture
  the waker in `App::setup` and store it as `Option<Waker>` in shared state;
  headless tests read shared state and step the app.
- Relative ages ("stale · Ns ago", header age) need a 1 Hz UI tick:
  `ctx.request_repaint_after(Duration::from_secs(1))` while ages are visible.
  rust-glass draws only changed tiles; verify idle frames stay limited to poll
  ticks + the age deadline.
- On startup, render immediately with empty/loading panels; never block the
  first frame on the network.

### Polling cadence

| Source | Endpoint | Interval |
|---|---|---|
| tar1090 | `/data/aircraft.json` | 1 s |
| tar1090 | `/data/stats.json` | 30 s (only if used) |
| plane-stats | `/api/live` | 10 s (matches server's 10 s poller) |
| plane-stats | `/api/feed` | 30 s |
| plane-stats | `/api/stats`, `/api/today`, `/api/emergencies?limit=20` | 30 s |
| plane-stats | `/api/activity`, `/api/records`, `/api/coverage`, `/api/polar`, `/api/types`, `/api/countries` | 60 s |
| plane-stats | `/api/aircraft` (fleet list, server-filtered) | 10 s while Fleet open; on open if stale; **no polling while closed** |
| plane-stats | `/api/aircraft/:hex` | while profile open: immediate, then 60 s |
| plane-stats | `/api/type/:code` | while type profile open: immediate, then 60 s |

Timeouts: ~3 s for live/tar1090, ~10 s for plane-stats slow endpoints.
On failure keep the last good snapshot, record the error, and show
"stale · Ns ago" — do not blank panels. Back off failed polls 2× up to 60 s per
endpoint/resource; reset on success so an offline Pi does not spin.

### Config

Env vars (also accept `--pi <host>` to set both bases):

- `PLANE_STATS_URL` (default `http://raspberrypi:8081`)
- `TAR1090_URL` (default `http://raspberrypi:8080`)
- `GLASS_POLL_LIVE_SECS` (tar1090, default 1)
- `GLASS_POLL_FAST_SECS` (plane-stats `/api/live`, default 10)
- `GLASS_POLL_SLOW_SECS` (default 30 s tier)
- `GLASS_POLL_IDLE_SECS` (default 60 s tier)
- `GLASS_REDUCE_MOTION`, `GLASS_REDUCE_TRANSPARENCY` (map to rust-glass theme
  flags; rust-glass 0.4.0 does not read OS accessibility settings itself)

Invalid URLs or non-positive intervals → clear startup error, not a panic.
`PollConfig` is injectable so tests use millisecond intervals without touching
env vars.

### API contract notes

Verified against the live Pi:

- `/api/stats` ~1 KB; `/api/live` small (currently 1–4 airborne);
  `/api/today` ~19 KB; `/api/feed` ~0.6 KB; `/api/emergencies` currently `[]`
  (200; fields when present: `ts, hex, squawk, emergency`);
  `/api/activity` ~11 KB; `/api/records` ~6 KB; `/api/coverage` ~5 KB;
  `/api/polar` ~8 KB; `/api/countries` ~6 KB.
- `/api/aircraft`: ~1.4 MB raw / ~213 KB gzip for ~2530 rows; supports
  server-side `q, cat (fixed|heli), mil, today, new7, interesting, privacy,
  emergency, regular, dormant, alt_min, alt_max, country, sort, dir`.
  `page` is ignored by the API; it returns the full filtered list. **Use
  server-side filtering/sorting** so results match the web UI's SQL/TZ
  semantics; enable reqwest `gzip`.
- `/api/types`: ~240 KB raw / ~55 KB gzip for ~205 types; `/api/type/:code`
  returns `{type, airframes, operators}`; `/api/aircraft/:hex` returns
  `{aircraft, callsigns, enrichment, route, schedule, visits}`.
- `/api/polar` includes SVG path strings (`path`, `recent_path`) for the web
  page, plus numeric `points`, `recent_points`, `rings`, `center`, `width`,
  `height`. Native rendering uses the numeric fields only.
- `/api/activity.heatmap` has `rows` (7 weekday rows), `max`, `peak_weekday`,
  `peak_hour`; series `range`, `messages`, `unique`, `growth`, `coverage` are
  `{day, value}` or coverage objects.
- tar1090 `aircraft.json` can have `alt_baro: "ground"`, missing lat/lon,
  missing callsign, `dbFlags` bits (military/interesting/PIA/LADD), `category`,
  `r_dst`, `seen`, `seen_pos`.

Fixtures are captured from the live Pi by `scripts/capture-fixtures.sh`.
Large arrays are trimmed to representative samples (all field shapes preserved;
synthetic edge fixtures cover nulls, missing fields, unknown fields,
`alt_baro: "ground"`, empty arrays, malformed JSON). `tests/live_pi.rs` is an
ignored live contract test (`GLASS_LIVE_TEST=1 cargo test --test live_pi --
--ignored`) that checks endpoint reachability, parseability, critical keys, and
removed-key drift against the fixtures.

### Visual design

- Translate `DESIGN.md` tokens into rust-glass theme/materials and custom paint
  helpers: night ground `#070a0f`, sky-blue `#9ec5e8`, signal mint `#6ee7b7`,
  amber `#fbbf24`, instrument text `#e8edf4`, faint slate `#8b97a8`, hairline
  strokes, pill chips, rounded cards/panels.
- rust-glass 0.4.0 limits: `Theme` exposes only `dark`, `accent`, `glass_tint`,
  `adaptive`, `reduce_transparency`, `reduce_motion`, `increase_contrast`,
  materials, and sizes; text colors come from `Surface` grays; `TextStyle` has
  size/weight/mono/wrap/align (no letter-spacing or tabular-num controls). Exact
  DESIGN tokens, uppercase tracked labels, and tabular numerals therefore need
  custom paint/text helpers or documented deviations. The built-in `table` is
  equal-width/non-interactive; Fleet uses a custom table/scroll list.
- Glass needs content behind it: draw a subtle static night-ground → deep-blue
  gradient (and optional soft orbs/grid) as the backdrop, with panels/cards
  floating over it. Keep animation minimal.
- Layout: left/top navigation tab bar (Overview, Live, Fleet, Today, Activity,
  Records, Coverage, Countries, Types, Feed), content panel, scrolling tables.
- No map tiles; live aircraft rows show range/bearing/alt/speed and
  hex/callsign/type. Optional "Open in tar1090" opens/copies
  `http://<pi>:8080/?icao=<hex>` (validated/encoded hex), not an embedded map.

### Error and offline UX

- Status classification: **connected** when the last poll succeeded;
  **stale** when last-good data exists but the latest poll failed or age exceeds
  the endpoint threshold; **offline** when no endpoint has ever succeeded, or
  all fail past the offline threshold.
- Header status pill: connected / stale / offline + last-success age.
- Each panel shows last data plus a small stale note if its fetch failed.
- Empty state distinguishes "0 aircraft" from "no data yet".

### Dependencies

- `rust-glass = "=0.4.0"` (exact pin; lockfile committed).
- `tokio` (`rt-multi-thread`, `macros`, `time`, `sync`; `test-util` for tests).
- `reqwest` (`default-features = false`, `json`, `rustls-tls`, `gzip`).
- `serde` (`derive`), `serde_json`, `url`, `tracing`, `tracing-subscriber`.
- `chrono` if local timestamp formatting is needed (same choice as plane-stats).
- Dev-deps: mock HTTP server (`wiremock` or tiny axum/tokio responder for
  tests), `png` for headless screenshot artifacts.

## Testing and engineering workflow

### Test pyramid

1. **Unit (no network/GPU):** config/URL parsing, fixture/edge parsing,
   formatting, range/bearing, chart geometry, poll scheduling/backoff, state
   transitions.
2. **Contract/fixtures:** every fixture parses; synthetic edge fixtures; removed
   required keys fail; optional live Pi contract test (`#[ignore]`) checks live
   endpoints and key drift.
3. **Headless E2E (GPU, no window):** `rust_glass::headless::Headless` runs the
   real `App` with scripted pointer/key events against a programmable mock HTTP
   server. Use `ctx.set_accessibility(true)` + `ctx.access_nodes()` for
   semantic assertions (labels/roles/values) and save PNG artifacts to
   `target/glass-e2e/` for human review. Do not golden-diff PNGs across OSes:
   rust-glass text uses platform fonts. Headless draws at `Quality::Full`.
4. **Live Pi checks:** manual per-UI-checkpoint comparison against `curl` and
   the web UI; optional live contract test in CI/local.

### Harness details

- **Mock server:** serves fixtures, logs exact request paths/queries, can inject
  delays, closed connections, HTTP errors, malformed JSON, and can mutate
  tar1090 aircraft between ticks. Tests use injected `PollConfig` with
  millisecond intervals and wait with bounded timeouts.
- **Backoff/scheduler tests:** pure unit tests with a manual clock/tick; no
  real 60 s waits.
- **Headless tests:** lib crate exposes state/App so tests construct the app
  directly. Because `ctx.waker()` is `None` in headless, tests wait for the
  poller to publish into shared state, then step the app; window wake behavior
  is checked in the manual desktop smoke.
- **Artifacts:** helper writes RGBA `Headless::pixels()` to
  `target/glass-e2e/<name>.png`; CI uploads them for review.
- **CI:** GitHub Actions workflow for `glass-client`: `cargo fmt --check`,
  `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`,
  headless capture on Ubuntu with `libxkbcommon-dev libwayland-dev
  mesa-vulkan-drivers` (lavapipe), upload artifacts. Local GPU host remains the
  performance/visual gate.
- **Logging:** `tracing`; warn/info on poll state transitions/errors with
  latency, debug for routine polls so the 1 Hz loop does not flood logs.

### Checkpoint gate

Each checkpoint is a single commit/PR and ends with:

```bash
cd glass-client
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

Plus the checkpoint-specific live/E2E/manual checks listed below. Do not start
the next checkpoint until the gate is green.

## Checkpoints

### Checkpoint 1 — De-risk, harness, fixture harvest

- Create crate skeleton with `src/lib.rs` + thin `src/main.rs`, pinned deps,
  `.gitignore`, and initial module layout.
- Confirm rust-glass 0.4.0 capabilities with tests: `Headless` render of
  gradient + glass panel, accessibility nodes, scripted click, custom painter
  text/colors, `ctx.waker()` behavior in headless (None) and window (manual).
- Lock design decisions: theme mapping/custom paint scope, screen scope
  (Countries added; Emergencies in Overview; Feed shares one snapshot; type
  profile inside Types), Linux/Vulkan target.
- Capture representative fixtures for every endpoint + tar1090 `aircraft.json`
  and `stats.json`; trim large arrays; add `scripts/capture-fixtures.sh` and
  synthetic edge fixtures (including non-empty emergencies and `alt_baro:
  ground`); add fixture validity/key-contract tests and ignored live Pi contract
  test.
- Add minimal skeleton App rendering the gradient + glass panel so the binary
  has a runnable smoke surface.

**Gate:** `fmt`/`clippy`/`cargo test` green; `GLASS_LIVE_TEST=1 cargo test
--test live_pi -- --ignored` green; headless smoke produces non-blank PNG and
expected accessibility text; `cargo run --release` shows the skeleton window on
the desktop.

### Checkpoint 2 — Walking skeleton and first fetch

- `config.rs`: env URLs, `--pi <host>`, poll overrides, invalid URL/interval
  startup errors (no panic).
- `/api/stats` model + tolerant parsing; fetch task in `net.rs`; shared snapshot
  state; minimal App renders one fetched field; tokio runtime/waker lifecycle
  wired.
- Mock HTTP server harness and config/model/state tests; headless E2E renders
  fixture value; manual window smoke compares to `curl`.

**Gate:** above tests green; `cargo run --release -- --pi raspberrypi` shows the
stats value matching `curl :8081/api/stats`; first frame renders before network
completes.

### Checkpoint 3 — Full models and contract coverage

- All plane-stats + tar1090 models with `Option`/`#[serde(default)]`, ignoring
  unknown fields; custom tar1090 handling (`alt_baro: "ground"`, missing
  position/callsign).
- Fixture-driven serde tests and edge fixtures for every model; live contract
  test validates all endpoints and removed-key drift.

**Gate:** all model/edge tests + live contract test green; no panic on malformed
payloads.

### Checkpoint 4 — State machine, scheduler, demand polling

- Keyed per-resource snapshots with generations/latest-wins; status
  classification (connected/stale/offline); per-endpoint backoff/timeouts;
  demand signals for Fleet open and selected profile/type; coalesced waker;
  1 Hz age repaint.
- Remove background `/api/aircraft` polling while Fleet is closed.

**Gate:** scheduler unit tests with manual clock; mock-server E2E verifies
cadence/paths/query params, no unrelated fetch on tab switch, stale retention,
error isolation, backoff cap/reset, no polling stampede; no long real sleeps.

### Checkpoint 5 — Shell, theme, navigation, status

- Theme tokens + custom paint helpers, gradient backdrop, glass panels/cards,
  nav shell, status pill, loading/empty/stale states; reduced
  motion/transparency flags; accessibility names.
- Headless E2E: scripted navigation across every tab, active tab/title/status
  in accessibility tree, PNG artifacts; idle repaint test.

**Gate:** navigation/idle/accessibility tests green; screenshots reviewed
against DESIGN.md; manual window check.

### Checkpoint 6 — Overview and Live

- Overview summary cards, live overhead, feeder card, recent emergencies.
- Live 1 Hz table joined with `/api/live`; sort by range; handle ground/missing
  position/callsign; optional tar1090 link.

**Gate:** mock-server mutation E2E (appear/move/ground/disappear, join, empty
vs zero); manual Pi comparison against `curl :8080/data/aircraft.json` and
`:8081/api/live`.

### Checkpoint 7 — Fleet and aircraft profile

- Fleet custom table with server-side filters/sort matching web UI: debounced
  search, all filter params, alt range, country, sort/dir; latest-wins; keep
  last rows while updating.
- Row selection fetches `/api/aircraft/:hex`; profile shows identity, visits,
  callsigns, enrichment, route, schedule, records, tar1090 URL/hex, type link.

**Gate:** mock server asserts exact query strings/encoding, debounce, stale
response handling; headless interaction tests for selection/back/filter state;
live parity matrix against web fleet table and `/aircraft/:hex`.

### Checkpoint 8 — Remaining screens

- Today, Activity (heatmap + charts), Records, Coverage + polar, Countries,
  Types + type profile, Feed detail, Emergencies panel.
- Chart geometry/scale pure functions; shared number/age/duration formatters.

**Gate:** chart unit tests + per-screen headless E2E accessibility assertions
against fixtures + PNG artifacts; live value matrix vs `/api/*` and web pages.

### Checkpoint 9 — Resilience, performance, docs, release

- Outage/recovery polish (startup offline, mid-session outage, wrong port,
  timeout, HTTP 503, malformed JSON, recovery without restart); idle/perf
  measurement; README (setup, URLs, `--pi`, run, test/E2E commands, Linux/Vulkan
  notes, limitations); root README roadmap line; CI workflow.
- Final live desktop session and release build.

**Gate:** outage E2E shows 2× backoff cadence and recovery; idle frames limited
to poll/age ticks; full gate (`fmt`, `clippy -D warnings`, all tests, release
build) green; live session checklist complete.

## Risks / open questions

- **rust-glass API churn:** early-stage crate; pin `=0.4.0` and keep UI code
  isolated in `app.rs`/`views/`.
- **Visual fidelity limits:** rust-glass theme/text API does not expose every
  DESIGN.md token or typographic feature; custom painting or documented
  deviations are required. Validate in Checkpoint 1/5.
- **API drift:** plane-stats JSON is unversioned. Tolerant parsing hides field
  renames, so keep the live contract test key-presence checks and fixtures
  current.
- **No auth:** bind access to LAN/Tailscale; do not port-forward.
- **GPU CI:** headless tests need Vulkan; Linux CI can use Mesa lavapipe, but
  performance timing is only meaningful on the local GPU.
- **No native map:** tar1090 map stays in the browser; line is drawn between
  the glass dashboard and the browser map.
