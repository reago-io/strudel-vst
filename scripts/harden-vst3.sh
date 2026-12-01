#!/bin/bash
# Post-build hardening for the macOS VST3 bundle.
# cargo-truce's stage_vst3_macos writes only Contents/{MacOS,Info.plist,_CodeSignature}.
# Working VST3 bundles (e.g. dubler-midi-capture) also have:
#   Contents/PkgInfo                  (8 bytes: "BNDL????")
#   Contents/Resources/moduleinfo.json (VST3 module metadata for fast scanning)
#   Info.plist keys: CFBundleDisplayName, CFBundleSignature, NSHighResolutionCapable
# This script adds all of those and re-signs ad-hoc.
set -euo pipefail

BUNDLE="${1:-target/bundles/Strudel.vst3}"
CID="8E9F7856193CB7CBA27449A0A5B8B823"
NAME="Strudel"
VENDOR="StrudelInst"
VERSION="0.1.0"

cd "$(dirname "$0")/.."
BUNDLE="$(realpath "$BUNDLE")"
CONTENTS="$BUNDLE/Contents"

echo "Hardening $BUNDLE"

# PkgInfo
printf 'BNDL????' > "$CONTENTS/PkgInfo"

# Resources/moduleinfo.json
mkdir -p "$CONTENTS/Resources"
cat > "$CONTENTS/Resources/moduleinfo.json" <<EOF
{
  "Name": "$NAME",
  "Version": "$VERSION",
  "Factory Info": {
    "Vendor": "$VENDOR",
    "URL": "https://strudel.cc",
    "Flags": {
      "Unicode": true,
      "Classes Discardable": false,
      "Component Non Discardable": false
    }
  },
  "Classes": [
    {
      "CID": "$CID",
      "Category": "Audio Module Class",
      "Name": "$NAME",
      "Vendor": "$VENDOR",
      "Version": "$VERSION",
      "SDKVersion": "VST 3.7.1",
      "SubCategories": ["Instrument", "Synth"],
      "ClassFlags": 0
    }
  ]
}
EOF

# Info.plist extra keys (idempotent)
plutil -insert CFBundleDisplayName -string "$NAME" "$CONTENTS/Info.plist" 2>/dev/null || \
  plutil -replace CFBundleDisplayName -string "$NAME" "$CONTENTS/Info.plist" 2>/dev/null || true
plutil -insert CFBundleSignature -string "????" "$CONTENTS/Info.plist" 2>/dev/null || \
  plutil -replace CFBundleSignature -string "????" "$CONTENTS/Info.plist" 2>/dev/null || true
plutil -insert NSHighResolutionCapable -bool true "$CONTENTS/Info.plist" 2>/dev/null || \
  plutil -replace NSHighResolutionCapable -bool true "$CONTENTS/Info.plist" 2>/dev/null || true

# Re-sign ad-hoc (required after modifying bundle contents)
codesign --force --sign - "$BUNDLE"
codesign -v "$BUNDLE"

# Remove quarantine if present (copied from build dir)
xattr -d com.apple.quarantine "$BUNDLE" 2>/dev/null || true

echo "Done. Bundle structure:"
find "$BUNDLE" | sed "s|$BUNDLE/||" | sort
