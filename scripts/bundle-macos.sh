#!/bin/sh
# Builds dist/PatchMic.app. macOS shows the microphone prompt under the app's own
# name only when it runs from a bundle.
set -eu
cd "$(dirname "$0")/.."
cargo build --release
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=dist/PatchMic.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/release/patchmic "$app/Contents/MacOS/patchmic"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>PatchMic</string>
  <key>CFBundleIdentifier</key><string>io.github.patchmic</string>
  <key>CFBundleExecutable</key><string>patchmic</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>14.2</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>PatchMic mixes your microphones into the virtual microphone.</string>
  <key>NSAudioCaptureUsageDescription</key>
  <string>PatchMic can add the sound your Mac plays to the virtual microphone.</string>
</dict>
</plist>
EOF
# Ad-hoc signature: fine on this Mac. Releases need a Developer ID and notarization.
codesign --force --sign - "$app"
echo "Built $app"
