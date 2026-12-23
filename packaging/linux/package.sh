#!/bin/bash
set -euo pipefail

mkdir -p target/bundle
stage=$(mktemp -d "$PWD/target/appimage.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT

# Pin both the deploy tool and the runtime that ships in the executable.
fetch() {
    curl --fail --location --silent --show-error --retry 3 "$1" -o "$stage/$2"
    echo "$3  $stage/$2" | sha256sum --check -
}
fetch https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage \
    linuxdeploy c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
fetch https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    runtime 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$stage/linuxdeploy"

export LINUXDEPLOY_OUTPUT_VERSION="${VERSION:-dev}"
export LDAI_OUTPUT="$PWD/target/bundle/OscGoesBrrr-linux-$LINUXDEPLOY_OUTPUT_VERSION.AppImage"
export LDAI_RUNTIME_FILE="$stage/runtime"
desktop-file-validate packaging/linux/oscgoesbrrr.desktop
install -Dm644 LICENSE "$stage/AppDir/usr/share/doc/oscgoesbrrr/LICENSE"
# linuxdeploy normally skips these audio libraries. The loader needs both
# even when the user has no system audio links configured.
"$stage/linuxdeploy" --appimage-extract-and-run \
    --appdir "$stage/AppDir" \
    --executable target/release/ogb-native \
    --desktop-file packaging/linux/oscgoesbrrr.desktop \
    --icon-file assets/icons/ogb-logo.png \
    --library "$(pkg-config --variable=libdir alsa)/libasound.so.2" \
    --library "$(pkg-config --variable=libdir libpipewire-0.3)/libpipewire-0.3.so.0" \
    --output appimage

# The updater identifies our mount by this exact executable path.
test "$stage/AppDir/AppRun" -ef "$stage/AppDir/usr/bin/ogb-native"
test -x "$LDAI_OUTPUT"
"$LDAI_OUTPUT" --appimage-version
