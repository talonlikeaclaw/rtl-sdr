#!/usr/bin/env bash
# Refresh checked-in JSON fixtures from a live Pi.
# Large list endpoints are trimmed to representative samples; edge/ fixtures
# are synthetic and are not modified by this script.
set -euo pipefail

PI_URL="${PLANE_STATS_URL:-http://raspberrypi:8081}"
TAR_URL="${TAR1090_URL:-http://raspberrypi:8080}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/tests/fixtures"

mkdir -p "$OUT/plane_stats" "$OUT/tar1090" "$OUT/edge"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fetch() {
  local url="$1" dest="$2"
  curl -fsS --max-time 20 --compressed "$url" -o "$dest"
}

# Small endpoints: keep full captures, pretty-printed for review.
for name in stats live today emergencies feed activity records coverage polar countries; do
  fetch "$PI_URL/api/$name" "$TMP/$name.json"
  jq . "$TMP/$name.json" > "$OUT/plane_stats/$name.json"
done

# Large list endpoints: trim to representative rows while keeping every
# serialized field shape. Synthetic edge fixtures cover nulls/unknowns.
fetch "$PI_URL/api/aircraft" "$TMP/aircraft_full.json"
jq '
  . as $a
  | ( $a[0:20]
      + ([$a[] | select(.typecode == null)][0:4])
      + ([$a[] | select(.registration == null)][0:4])
      + ([$a[] | select(.last_emergency != null and .last_emergency != "none")][0:4])
    )
  | unique_by(.hex)
' "$TMP/aircraft_full.json" > "$OUT/plane_stats/aircraft.json"

fetch "$PI_URL/api/types" "$TMP/types_full.json"
jq '
  . as $a
  | ( $a[0:10]
      + ([$a[] | select(.wiki_title == null)][0:5])
      + ([$a[] | select(.wiki_title != null)][0:5])
    )
  | unique_by(.designator)
' "$TMP/types_full.json" > "$OUT/plane_stats/types.json"

# Dynamic detail endpoints: capture one real aircraft + one real type.
sample_hex="$(jq -r '.[0].hex' "$TMP/aircraft_full.json")"
sample_type="$(jq -r '.[0].designator' "$TMP/types_full.json")"
fetch "$PI_URL/api/aircraft/$sample_hex" "$TMP/aircraft_hex.json"
jq . "$TMP/aircraft_hex.json" > "$OUT/plane_stats/aircraft_hex.json"
fetch "$PI_URL/api/type/$sample_type" "$TMP/type_code.json"
jq . "$TMP/type_code.json" > "$OUT/plane_stats/type_code.json"

# tar1090 live feeds.
fetch "$TAR_URL/data/aircraft.json" "$TMP/tar_aircraft.json"
jq . "$TMP/tar_aircraft.json" > "$OUT/tar1090/aircraft.json"
fetch "$TAR_URL/data/stats.json" "$TMP/tar_stats.json"
jq . "$TMP/tar_stats.json" > "$OUT/tar1090/stats.json"

jq -n \
  --arg captured_at "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg pi "$PI_URL" \
  --arg tar "$TAR_URL" \
  --arg hex "$sample_hex" \
  --arg type "$sample_type" \
  '{
    captured_at: $captured_at,
    plane_stats_url: $pi,
    tar1090_url: $tar,
    sample_aircraft_hex: $hex,
    sample_type_designator: $type,
    trimming: "plane_stats/aircraft.json and plane_stats/types.json are trimmed representative samples; edge/ fixtures are synthetic"
  }' > "$OUT/manifest.json"

echo "fixtures captured from $PI_URL and $TAR_URL into $OUT"
