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
`#[serde(default)]` on optional fields, ignore unknown fields).

## Host requirements

- Rust 1.90+ (rust-glass minimum) and `cargo`.
- GPU with Vulkan (Linux/Windows) or DX12 (Windows). RTX 4070 Ti Super satisfies
  both; no special setup beyond the normal Nvidia driver.
- Network route to the Pi (LAN IP or Tailscale, e.g. `raspberrypi`).
- No Docker/image work on the Pi. Build and run on the desktop:
  `cd glass-client && cargo run --release`.

## Architecture

Single binary, one thread for the UI, async tasks for I/O.

```
glass-client/
  Cargo.toml
  Cargo.lock
  README.md
  src/
    main.rs          # config, tokio runtime, poller spawn, run(Options, App)
    config.rs        # PLANE_STATS_URL / TAR1090_URL, poll intervals
    model.rs         # serde structs mirroring the API (tolerant defaults)
    net.rs           # fetchers, timeout/backoff, snapshot publication
    state.rs         # Shared = Arc<RwLock<Data>>; per-endpoint data + age/error
    app.rs           # App impl: tabs, routing, theme, redraw scheduling
    theme.rs         # colors/typography/materials from DESIGN.md
    views/
      overview.rs    # today summary, live overhead, feeder, emergencies
      live.rs        # live overhead table (1 Hz tar1090)
      fleet.rs       # fleet table, search/filter/sort
      today.rs       # today digest + hour histogram
      activity.rs    # heatmap + line charts
      records.rs     # records
      coverage.rs    # coverage/polar
      types.rs       # type dex
      aircraft.rs    # single-aircraft profile
      feed.rs        # feeder status
```

### Data flow

- `state.rs` holds one `Snapshot` per endpoint: parsed data, `fetched_at`,
  `last_error`, and `stale` flag.
- `net.rs` spawns tokio tasks that poll and publish into the shared state; the
  UI thread only reads the latest snapshot — **never do HTTP in `update()`**.
- On publish, signal the UI to redraw (`rust-glass` only draws when something
  changes, so a timer alone will not wake it; use its redraw/notify mechanism or
  a small wakeup channel, verified against `GUIDE.md` at implementation time).
- On startup, render immediately with empty/loading panels; never block the
  first frame on the network.

### Polling cadence

| Source | Endpoint | Interval |
|---|---|---|
| tar1090 | `/data/aircraft.json` (also `/data/stats.json` if needed) | 1 s |
| plane-stats | `/api/live` | 10 s (matches server's 10 s poller) |
| plane-stats | `/api/feed` | 30 s |
| plane-stats | `/api/stats`, `/api/today`, `/api/emergencies` | 30 s |
| plane-stats | `/api/activity`, `/api/records`, `/api/coverage`, `/api/polar`, `/api/types`, `/api/countries` | 60 s |
| plane-stats | `/api/aircraft` (full fleet list) | 10 s while Fleet screen open; 60 s otherwise |
| plane-stats | `/api/aircraft/:hex`, `/api/type/:code` | on selection, then 60 s while open |

Timeouts: ~3 s for live, ~10 s for slow endpoints. On failure keep the last
good snapshot, record the error, and show "stale · Ns ago" — do not blank the
panels. Back off failed polls (2x up to 60 s) so an offline Pi doesn't spin.

### Config

Env vars (also accept `--pi <host>` to set both bases):

- `PLANE_STATS_URL` (default `http://raspberrypi:8081`)
- `TAR1090_URL` (default `http://raspberrypi:8080`)
- `GLASS_POLL_LIVE_SECS`, `GLASS_POLL_SLOW_SECS` (optional overrides)

Invalid URLs → clear startup error, not a panic.

### Visual design

- Translate `DESIGN.md` tokens into rust-glass `Theme`/materials: night ground
  `#070a0f`, sky-blue `#9ec5e8`, signal mint `#6ee7b7`, amber `#fbbf24`,
  instrument text `#e8edf4`, muted slate, hairline strokes, pill chips, rounded
  cards/panels.
- Glass needs content behind it: draw a subtle static gradient (night ground →
  deep blue) or slow gradient as the backdrop, with panels/cards floating over
  it. Keep animation minimal; respect reduced-motion/reduced-transparency
  settings rust-glass exposes.
- Layout: left/top navigation tab bar (Overview, Live, Fleet, Today, Activity,
  Records, Coverage, Types, Feed), content panel, scrolling tables.
- No map tiles; live aircraft rows show range/bearing/alt/speed and can display
  the hex/callsign/type. Optional "Open in tar1090" copies/launches a browser
  URL (`http://<pi>:8080/?icao=<hex>`), not an embedded map.

### Error and offline UX

- Header status pill: connected / stale / offline, with last-success age.
- Each panel shows last data plus a small stale note if its fetch failed.
- Empty state distinguishes "0 aircraft" from "no data yet".

## Implementation steps

### Step 0 — Scaffold and smoke test

- `glass-client/Cargo.toml`: `rust-glass` (pin exact crate version or git rev in
  `Cargo.lock`; rust-glass is early-stage and its API moves), `tokio`,
  `reqwest` (`json`, `rustls-tls`), `serde`, `serde_json`, `tracing`,
  `tracing-subscriber`.
- Minimal `App::update` window with background gradient + one glass panel.
- Fetch `/api/stats` once on a tokio task and render one field.

Verify: `cargo check`, `cargo run --release` shows a window on the desktop and
the fetched value matches `curl <pi>:8081/api/stats`.

### Step 1 — Models and poller

- `model.rs`: structs for `/api/stats`, `/api/live`, `/api/today`, `/api/feed`,
  `/api/emergencies`, `/api/activity`, `/api/records`, `/api/coverage`,
  `/api/polar`, `/api/types`, `/api/type/:code`, `/api/countries`,
  `/api/aircraft`, `/api/aircraft/:hex`. Generate from live JSON; make fields
  `Option`/`#[serde(default)]` where they can be null or added later.
- `state.rs` + `net.rs` pollers with timeout, backoff, and age tracking.
- Unit tests deserialize captured JSON fixtures from the live Pi for each model
  (catches schema drift offline).

Verify: run headless/debug log of each endpoint fetch from the desktop host
against the Pi; all endpoints return parsed models with no errors.

### Step 2 — Shell, theme, navigation

- `theme.rs` from `DESIGN.md`; `app.rs` tab shell + scrollable content area.
- Global status pill (connected/stale/offline + age).
- `cargo test` for model fixtures; visual check of the shell.

Verify: window renders theme and tabs; switching tabs does not refetch
unrelated endpoints.

### Step 3 — Overview + Live

- Overview: today's summary cards (heard today, new, countries, busiest
  day/hour, records), live overhead panel, feeder card, recent emergencies.
- Live: table from tar1090 `/data/aircraft.json` at 1 Hz with hex, callsign,
  type/registration (joined from `/api/live` where available), alt, speed,
  climb, range, bearing, last-seen age; sort by range.
- Handle `Alt::Ground`-style values (`alt_baro` can be `"ground"` in
  tar1090 JSON), missing position, missing callsign.

Verify: compare counts and rows against `curl <pi>:8080/data/aircraft.json` and
`curl <pi>:8081/api/live`; watch live table update while aircraft move.

### Step 4 — Fleet and aircraft profile

- Fleet screen: full list from `/api/aircraft`; search text field (debounced),
  category/military/today/new/altitude filters matching `plane-stats` query
  params (`q`, `cat`, `mil`, `today`, `new7`, `alt_min`, `alt_max`, `sort`,
  `dir`). If server filtering is preferred, pass query params; otherwise filter
  locally on the fetched list (pick one and keep it consistent with the web UI).
- Selecting a row fetches `/api/aircraft/:hex`: visits, callsigns, records,
  enrichment, route; show tar1090 URL/hex.

Verify: filter/search results match the web fleet table for the same inputs;
profile opens and matches `/aircraft/:hex`.

### Step 5 — Remaining screens

- Today (summary + hour histogram), Activity (heatmap grid + SVG/bar/line
  charts), Records, Coverage + polar, Types grid + type profile,
  Emergencies list, Feed detail.
- Use rust-glass list/table/scroll widgets; draw charts with its paint API
  (or simple bars) — no HTML/SVG engine in native mode.

Verify: each screen's headline numbers match the corresponding `/api/*` JSON.

### Step 6 — Resilience, polish, docs

- Simulate outage (stop/block Pi traffic, or wrong port) and confirm stale
  badges, backoff, recovery without restart.
- Check CPU/GPU near-idle with no changes; confirm redraws only on poll ticks
  (except any intentional animation).
- Write `glass-client/README.md` (host setup, URL config, run instructions,
  limitations). Add a line to the root `README.md` roadmap noting the optional
  desktop client.

Verify: desktop run against the live Pi for a session; disconnect/reconnect
test; `cargo test` passes.

## Risks / open questions

- **rust-glass API churn:** early-stage crate; pin the version/rev and keep UI
  code isolated in `app.rs`/`views/`.
- **API drift:** plane-stats JSON is unversioned. If a field changes, update
  models + fixtures; consider adding a minimal `/api/version` or schema note
  later only if the client becomes long-lived.
- **No auth:** bind access to LAN/Tailscale; do not port-forward.
- **Target OS:** plan works on Windows (DX12/Vulkan) and Linux (Vulkan); decide
  the build target's exact instructions when scaffolding (Nvidia driver only).
- **No native map:** tar1090 map stays in the browser; line is drawn between
  the glass dashboard and the browser map.
