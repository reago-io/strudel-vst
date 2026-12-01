#!/bin/bash
# Rebuild js/strudel.bundle.js (the QuickJS payload embedded via include_str!).
# Required after any edit to js/harness.mjs, js/entry.js, js/transpiler.mjs,
# js/plugin-mini.mjs, or any @strudel/* dependency — otherwise cargo tests and
# plugin builds run stale JS.
set -euo pipefail
cd "$(dirname "$0")/../js"

if [ ! -d node_modules ]; then
  echo "js/node_modules missing — run: cd js && npm ci" >&2
  exit 1
fi

npx esbuild entry.js --bundle --format=iife --global-name=__strudel --outfile=strudel.bundle.js
echo "rebuilt js/strudel.bundle.js ($(wc -c < strudel.bundle.js) bytes)"
