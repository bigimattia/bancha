#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/../.."
[[ "$(uname -s)" == Darwin ]] || { echo "Questa build richiede macOS e Xcode Command Line Tools." >&2; exit 1; }

root=$PWD
export MACOSX_DEPLOYMENT_TARGET=12.0
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
version=$(plutil -extract version raw -o - app/tauri.conf.json)
identifier=$(plutil -extract identifier raw -o - app/tauri.conf.json)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

for arch in aarch64 x86_64; do
  target="$arch-apple-darwin"
  cargo build --locked --release --target "$target" -p bancha -p keepawake-core
done

bundle="$stage/Bancha.app"
contents="$bundle/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources" "$stage/Bancha.iconset"
for bin in bancha bancha-cli; do
  lipo -create "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/$bin" \
    "$CARGO_TARGET_DIR/x86_64-apple-darwin/release/$bin" -output "$contents/MacOS/$bin"
  chmod 755 "$contents/MacOS/$bin"
  lipo -verify_arch arm64 x86_64 "$contents/MacOS/$bin"
done

for size in 16 32 128 256 512; do
  sips -z "$size" "$size" app/icons/icon.png --out "$stage/Bancha.iconset/icon_${size}x${size}.png" >/dev/null
  sips -z "$((size*2))" "$((size*2))" app/icons/icon.png --out "$stage/Bancha.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$stage/Bancha.iconset" -o "$contents/Resources/Bancha.icns"
cp LICENSE "$contents/Resources/LICENSE"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>bancha</string>
  <key>CFBundleIdentifier</key><string>$identifier</string>
  <key>CFBundleName</key><string>Bancha</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleIconFile</key><string>Bancha.icns</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$contents/Info.plist"

# Sign inside-out, ad hoc for private testing. Not Developer ID / notarized.
codesign --force --sign - "$contents/MacOS/bancha-cli"
codesign --force --sign - "$bundle"
codesign --verify --deep --strict --verbose=2 "$bundle"

mkdir -p "$root/dist/macos"
name="bancha-$version-macos-universal.zip"
ditto -c -k --sequesterRsrc --keepParent "$bundle" "$root/dist/macos/$name"
(cd "$root/dist/macos" && shasum -a 256 "$name" > "$name.sha256")
printf '%s\n' "$root/dist/macos/$name"
