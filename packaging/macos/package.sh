#!/bin/bash
set -euo pipefail

arch=x64
if [[ "$(uname -m)" == arm64 ]]; then arch=arm64; fi
name="target/bundle/OscGoesBrrr-macos-$arch-$VERSION"
app="target/dmg/OscGoesBrrr.app"
icons=target/OscGoesBrrr.iconset
logo=assets/icons/ogb-logo.png
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons" target/bundle
cp target/release/ogb-native "$app/Contents/MacOS/OscGoesBrrr"
cp packaging/macos/Info.plist "$app/Contents/Info.plist"
plutil -insert CFBundleVersion -string "$GITHUB_RUN_NUMBER" "$app/Contents/Info.plist"
plutil -insert CFBundleShortVersionString -string "${VERSION%%-*}" "$app/Contents/Info.plist"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$logo" --out "$icons/icon_${size}x$size.png" >/dev/null
    twice=$((2 * size))
    sips -z "$twice" "$twice" "$logo" --out "$icons/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/OscGoesBrrr.icns"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
ditto -c -k --keepParent "$app" "$name.zip"
ln -sfn /Applications target/dmg/Applications
hdiutil create -ov -volname OscGoesBrrr -srcfolder target/dmg -format UDZO "$name.dmg"
hdiutil verify "$name.dmg"
