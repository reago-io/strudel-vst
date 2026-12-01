#!/bin/bash
# Run the standalone sandbox (egui editor + Rust sampler + ground-truth panel)
# for fast iteration without a DAW.
#   scripts/sandbox.sh            -> debug build, cargo run
#   scripts/sandbox.sh --release  -> release build
set -euo pipefail
cd "$(dirname "$0")/.."

if [ "${1:-}" = "--release" ]; then
  cargo run --release -p strudel-sandbox
else
  cargo run -p strudel-sandbox
fi
