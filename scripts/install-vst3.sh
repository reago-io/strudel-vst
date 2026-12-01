#!/bin/bash
# Harden (if needed) and install the already-built VST3 bundle into the
# per-user plugin directory that Ableton Live scans.
#   scripts/install-vst3.sh [path-to-bundle]   (default: target/bundles/Strudel.vst3)
set -euo pipefail
cd "$(dirname "$0")/.."

BUNDLE="${1:-target/bundles/Strudel.vst3}"
if [ ! -d "$BUNDLE/Contents/MacOS" ]; then
  echo "$BUNDLE is not a built bundle — run scripts/build.sh first" >&2
  exit 1
fi
if [ ! -f "$BUNDLE/Contents/PkgInfo" ]; then
  bash scripts/harden-vst3.sh "$BUNDLE"
fi

DEST="$HOME/Library/Audio/Plug-Ins/VST3/Strudel.vst3"
rm -rf "$DEST"
cp -R "$BUNDLE" "$DEST"
echo "installed to $DEST"
echo "next: Live > Preferences > Plug-Ins > Rescan (Option+click to force)"
