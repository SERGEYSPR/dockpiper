#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "$0")/.."
exec cargo build --locked --release --bin dockpiper --features ui "$@"
