#!/bin/sh
# Builds a universal Quire.app, zips it for a GitHub release, and writes Casks/quire.rb
# with the zip's version and sha256. Upload the zip to the release tagged v<version>.
set -eu
cd "$(dirname "$0")/.."
VERSION=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" assets/Info.plist)
CARGO_VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
if [ "$VERSION" != "$CARGO_VERSION" ]; then
  echo "Info.plist says $VERSION but Cargo.toml says $CARGO_VERSION" >&2
  exit 1
fi

UNIVERSAL=1 ./scripts/bundle.sh
mkdir -p target/dist
ZIP=target/dist/Quire-$VERSION.zip
rm -f "$ZIP"
ditto -c -k --keepParent target/Quire.app "$ZIP"
SHA=$(shasum -a 256 "$ZIP" | cut -d ' ' -f 1)

sed -e "s/@VERSION@/$VERSION/" -e "s/@SHA256@/$SHA/" scripts/quire.rb.in > Casks/quire.rb
echo "Wrote $ZIP ($SHA) and Casks/quire.rb"
echo "Next: upload $ZIP to the GitHub release v$VERSION, then commit Casks/quire.rb"
