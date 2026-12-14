#!/bin/sh
# Builds target/Quire.app. Local use: ad-hoc signature. Set SIGN_ID for a Developer ID.
# UNIVERSAL=1 builds arm64 and x86_64 and joins them with lipo (needs the x86_64-apple-darwin target).
set -eu
cd "$(dirname "$0")/.."
APP=target/Quire.app
if [ "${UNIVERSAL:-0}" = 1 ]; then
  for t in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release -p quire-app --target "$t"
  done
  BIN=target/quire-universal
  lipo -create -output "$BIN" \
    target/aarch64-apple-darwin/release/quire target/x86_64-apple-darwin/release/quire
else
  cargo build --release -p quire-app
  BIN=target/release/quire
fi
rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/quire"
cp assets/Info.plist "$APP/Contents/Info.plist"
cp assets/Quire.icns "$APP/Contents/Resources/"
python3 -I scripts/licenses.py "$APP/Contents/Resources"
codesign --force --sign "${SIGN_ID:--}" --options runtime "$APP"
# Distribution (M6): xcrun notarytool submit Quire.zip --keychain-profile quire --wait && xcrun stapler staple "$APP"
echo "Built $APP"
