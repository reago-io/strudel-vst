#!/bin/bash
# Release build: all default formats (release profile) into target/bundles/,
# hardened + signed, then collected into dist/.
#
# Signing/notarization:
#   - no env vars set  -> ad-hoc codesign (dev/test machines, local DAWs)
#   - DEVELOPER_ID set -> sign with that Developer ID ("Developer ID Application: …")
#   - plus NOTARY_PROFILE set -> staple the notarization ticket
#     (requires APPLE_ID/TEAM_ID credentials in the keychain or env)
#
#   scripts/release.sh                 -> vst3 only (fast)
#   scripts/release.sh --all           -> every format in the crates' default features
#   scripts/release.sh --vst3 --debug  -> debug-profile vst3 (local testing)
set -euo pipefail
cd "$(dirname "$0")/.."

FORMATS=(--vst3)
PROFILE=()
if [ "${1:-}" = "--all" ]; then
  FORMATS=()
elif [ "${1:-}" = "--debug" ]; then
  PROFILE=(--debug)
fi

if [ ${#FORMATS[@]} -eq 0 ]; then
  cargo truce build -p strudel-plugin "${PROFILE[@]}"
else
  cargo truce build "${FORMATS[@]}" -p strudel-plugin "${PROFILE[@]}"
fi

mkdir -p dist
rm -rf dist/*

for bundle in target/bundles/*.vst3; do
  [ -e "$bundle" ] || continue
  bash scripts/harden-vst3.sh "$bundle"
  if [ -n "${DEVELOPER_ID:-}" ]; then
    codesign --force --sign "$DEVELOPER_ID" --timestamp "$bundle"
  fi
  codesign -v "$bundle"
  cp -R "$bundle" dist/
done

# Other formats (AU/CLAP/standalone) are plain bundles truce already signed ad-hoc.
for bundle in target/bundles/*.component target/bundles/*.clap target/bundles/*.appex target/bundles/*.app; do
  [ -e "$bundle" ] || continue
  cp -R "$bundle" dist/ 2>/dev/null || true
done

if [ -n "${DEVELOPER_ID:-}" ] && [ -n "${NOTARY_PROFILE:-}" ]; then
  for artifact in dist/*; do
    xcrun notarytool submit "$artifact" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$artifact"
  done
fi

echo "release artifacts:"
ls -la dist/
