#!/bin/bash
# Run the test suite. No DAW or plugin host needed.
#   scripts/test.sh            -> whole workspace (engine unit + golden + plugin smoke)
#   scripts/test.sh --engine   -> strudel-engine only
#   scripts/test.sh --golden   -> only the golden Engine-vs-Node tests
#   scripts/test.sh --plugin   -> strudel-plugin only
set -euo pipefail
cd "$(dirname "$0")/.."

case "${1:-}" in
  --engine) cargo test -p strudel-engine ;;
  --golden) cargo test -p strudel-engine --test golden ;;
  --plugin) cargo test -p strudel-plugin ;;
  "")       cargo test --workspace ;;
  *) echo "usage: $0 [--engine|--golden|--plugin]" >&2; exit 2 ;;
esac
