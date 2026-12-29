#!/bin/bash
# Makes dist/IPA Desk.app and a zip of it, with the bundled tools inside.
# Universal: one app for Apple silicon and Intel Macs.
# Signed ad hoc for this Mac, or with SIGN_IDENTITY="Developer ID Application: …"
# (hardened runtime) ready to be sent to Apple for notarization.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
IDENTITY=${SIGN_IDENTITY:--}

TRIPLES="aarch64-apple-darwin x86_64-apple-darwin"
for triple in $TRIPLES; do
  rustup target list --installed | grep -qx "$triple" ||
    { echo "请先运行 / run first: rustup target add $triple" >&2; exit 1; }
done
scripts/build-tools.sh & tools=$!
cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin || { wait $tools; exit 1; }
wait $tools
TARGET=$(cargo metadata --no-deps --format-version 1 | plutil -extract target_directory raw -o - -)
VERSION=$(cargo pkgid | sed 's/.*[#@]//')

APP="dist/IPA Desk.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Helpers" "$APP/Contents/Resources/licenses"
lipo -create "$TARGET"/{aarch64,x86_64}-apple-darwin/release/ipa-desk -output "$APP/Contents/MacOS/ipa-desk"
cp vendor/bin/* "$APP/Contents/Helpers/"
cp resources/AppIcon.icns "$APP/Contents/Resources/"
cp ../LICENSE.md vendor/licenses/* THIRD_PARTY_NOTICES.md "$APP/Contents/Resources/licenses/"
chmod -R u+w "$APP"
sed "s/@VERSION@/$VERSION/" resources/Info.plist >"$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist" >/dev/null

sign() {
  if [ "$IDENTITY" = - ]; then codesign --force --sign - "$@"; else
    codesign --force --timestamp --options runtime --sign "$IDENTITY" "$@"
  fi
}
for tool in idevice_id ideviceinfo ideviceinstaller; do sign "$APP/Contents/Helpers/$tool"; done
sign --entitlements resources/ipatool.entitlements "$APP/Contents/Helpers/ipatool"
sign "$APP"
codesign --verify --deep --strict "$APP"
for file in "$APP"/Contents/MacOS/* "$APP"/Contents/Helpers/*; do
  [ "$(lipo -archs "$file" | tr ' ' '\n' | sort | xargs)" = "arm64 x86_64" ] || { echo "$file: 缺少架构 / missing a processor" >&2; exit 1; }
done

ZIP="dist/IPA-Desk-$VERSION-universal.zip"
rm -f "$ZIP"
ditto -c -k --keepParent "$APP" "$ZIP"
echo "完成 / done: $APP, $ZIP"
