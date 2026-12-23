#!/usr/bin/env bash
# Download the Cellscope standards baseline (ETSI publications of the 3GPP
# Release 19 specifications listed in docs/standards/register.md) into
# docs/standards/local/, which is git-ignored.
#
# The documents are NOT committed: 3GPP/ETSI copyright terms do not grant a
# right to redistribute them. Each developer downloads them from the official
# ETSI server. See docs/standards/register.md.
#
# Usage: scripts/fetch-standards.sh [--verify-only]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$ROOT/docs/standards/local"
SUMS="$ROOT/docs/standards/checksums.sha256"
BASE="https://www.etsi.org/deliver/etsi_ts"

# ETSI number | ETSI path segment | 3GPP number
SPECS=(
  "145001|145000_145099/145001/19.00.00_60/ts_145001v190000p.pdf|45.001"
  "145002|145000_145099/145002/19.00.00_60/ts_145002v190000p.pdf|45.002"
  "145003|145000_145099/145003/19.00.00_60/ts_145003v190000p.pdf|45.003"
  "145004|145000_145099/145004/19.00.00_60/ts_145004v190000p.pdf|45.004"
  "145005|145000_145099/145005/19.00.00_60/ts_145005v190000p.pdf|45.005"
  "145008|145000_145099/145008/19.00.00_60/ts_145008v190000p.pdf|45.008"
  "145010|145000_145099/145010/19.00.00_60/ts_145010v190000p.pdf|45.010"
  "144004|144000_144099/144004/19.00.00_60/ts_144004v190000p.pdf|44.004"
  "144006|144000_144099/144006/19.00.00_60/ts_144006v190000p.pdf|44.006"
  "144018|144000_144099/144018/19.00.00_60/ts_144018v190000p.pdf|44.018"
  "124008|124000_124099/124008/19.05.00_60/ts_124008v190500p.pdf|24.008"
)

mkdir -p "$DEST"

if [[ "${1:-}" != "--verify-only" ]]; then
  for entry in "${SPECS[@]}"; do
    IFS='|' read -r _ path tgpp <<<"$entry"
    file="$DEST/$(basename "$path")"
    if [[ -s "$file" ]]; then
      echo "present: $(basename "$file") (3GPP TS $tgpp)"
      continue
    fi
    echo "fetching: $(basename "$file") (3GPP TS $tgpp)"
    curl --fail --location --silent --show-error --proto '=https' \
      --output "$file.part" "$BASE/$path"
    mv "$file.part" "$file"
  done
fi

if [[ -f "$SUMS" ]]; then
  echo "verifying checksums against docs/standards/checksums.sha256"
  (cd "$DEST" && shasum -a 256 -c "$SUMS")
else
  echo "no checksum file yet; recording one at docs/standards/checksums.sha256"
  (cd "$DEST" && shasum -a 256 ts_*.pdf) >"$SUMS"
fi
