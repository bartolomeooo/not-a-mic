#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if [ "${1:-}" = "--universal" ]; then
  for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release --locked --target "$target"
  done
  mkdir -p target/release
  lipo -create -output target/release/not-a-mic \
    target/aarch64-apple-darwin/release/not-a-mic target/x86_64-apple-darwin/release/not-a-mic
else
  cargo build --release
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="dist/Not a Mic.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/not-a-mic "$app/Contents/MacOS/not-a-mic"
iconset=target/NotAMic.iconset
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z $size $size assets/icon.png --out "$iconset/icon_${size}x$size.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double assets/icon.png --out "$iconset/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/NotAMic.icns"
cp LICENSE "$app/Contents/Resources/LICENSE.txt"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Not a Mic</string>
  <key>CFBundleIdentifier</key><string>io.github.not-a-mic</string>
  <key>CFBundleExecutable</key><string>not-a-mic</string>
  <key>CFBundleIconFile</key><string>NotAMic</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>14.2</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>Not a Mic mixes your microphones into the virtual microphone.</string>
  <key>NSAudioCaptureUsageDescription</key>
  <string>Not a Mic can add the sound your Mac plays to the virtual microphone.</string>
</dict>
</plist>
EOF
codesign --force --sign - "$app"
echo "Built $app"
