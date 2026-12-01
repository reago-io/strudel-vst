#!/bin/bash
# Dev build of the VST3 plugin: cargo-truce bundle + macOS hardening (PkgInfo,
# moduleinfo.json, plist keys, ad-hoc codesign).
#   scripts/build.sh              -> build + harden into target/bundles/
#   scripts/build.sh --install    -> also copy to ~/Library/Audio/Plug-Ins/VST3/
#   scripts/build.sh --debug      -> dev profile (faster compile, bigger binary)
# After --install, rescan in the DAW (Live: Preferences > Plug-Ins > Rescan,
# or Option+click Rescan to pick up a replaced bundle).
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE=()
if [ "${1:-}" = "--debug" ]; then
  PROFILE=(--debug)
  shift
fi

cargo truce build --vst3 -p strudel-plugin "${PROFILE[@]}"
bash scripts/harden-vst3.sh target/bundles/Strudel.vst3

if [ "${1:-}" = "--install" ]; then
  DEST="$HOME/Library/Audio/Plug-Ins/VST3/Strudel.vst3"
  rm -rf "$DEST"
  cp -R target/bundles/Strudel.vst3 "$DEST"
  echo "installed to $DEST"
fi
