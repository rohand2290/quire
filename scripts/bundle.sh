#!/bin/sh
# Builds target/Quire.app. Local use: ad-hoc signature. Set SIGN_ID for a Developer ID.
set -eu
cd "$(dirname "$0")/.."
cargo build --release -p quire-app
APP=target/Quire.app
rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/quire "$APP/Contents/MacOS/quire"
cp assets/Info.plist "$APP/Contents/Info.plist"
cp assets/Quire.icns "$APP/Contents/Resources/"
codesign --force --sign "${SIGN_ID:--}" --options runtime "$APP"
# Distribution (M6): xcrun notarytool submit Quire.zip --keychain-profile quire --wait && xcrun stapler staple "$APP"
echo "Built $APP"
