#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --release
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="dist/Not a Mic.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/release/not-a-mic "$app/Contents/MacOS/not-a-mic"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Not a Mic</string>
  <key>CFBundleIdentifier</key><string>io.github.not-a-mic</string>
  <key>CFBundleExecutable</key><string>not-a-mic</string>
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
