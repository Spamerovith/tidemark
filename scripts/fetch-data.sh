#!/usr/bin/env bash
# Download Natural Earth 10m admin-0/admin-1 (public domain) into data/raw.
set -euo pipefail
cd "$(dirname "$0")/.."
RAW=data/raw
BASE=https://naciscdn.org/naturalearth/10m/cultural
mkdir -p "$RAW"
for n in ne_10m_admin_0_countries ne_10m_admin_1_states_provinces; do
  if [ ! -f "$RAW/$n/$n.shp" ] && [ ! -f "$RAW/$n/$n.dbf" ]; then
    echo "downloading $n"
    curl -fsSL --retry 4 --retry-delay 5 -A "Mozilla/5.0 (tidemark build)" -o "$RAW/$n.zip" "$BASE/$n.zip"
    mkdir -p "$RAW/$n"
    unzip -oq "$RAW/$n.zip" -d "$RAW/$n"
    rm -f "$RAW/$n.zip"
  fi
done
cat "$RAW/ne_10m_admin_1_states_provinces/"*.VERSION.txt 2>/dev/null || true
