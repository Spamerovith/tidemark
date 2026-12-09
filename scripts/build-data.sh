#!/usr/bin/env bash
# Build assets/world.tmw from Natural Earth (downloads the data if needed).
set -euo pipefail
cd "$(dirname "$0")/.."
./scripts/fetch-data.sh
cargo run --release -p tidemark-data -- --raw data/raw --out assets/world.tmw
