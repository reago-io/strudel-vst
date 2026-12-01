#!/bin/bash
# Full inner dev loop: rebuild the embedded JS bundle, run all tests,
# build + harden + install the VST3. Stop at the first failure.
#   scripts/dev.sh
set -euo pipefail
cd "$(dirname "$0")/.."

bash scripts/bundle-js.sh
bash scripts/test.sh
bash scripts/build.sh --install
echo "dev loop done — rescan plugins in the DAW if the bundle changed"
