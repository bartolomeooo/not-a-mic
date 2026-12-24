#!/bin/sh
set -eu

downloads="https://github.com/bartolomeooo/not-a-mic/releases/latest/download"

fail() {
  echo "$1" >&2
  exit 1
}

case "$(uname -s) $(uname -m)" in
  Darwin*) archive="not-a-mic-macos-universal.zip" ;;
  "Linux x86_64") archive="not-a-mic-linux-x86_64.tar.gz" ;;
  *) fail "There is no ready-made version for $(uname -s) $(uname -m). See the README to build it." ;;
esac

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

echo "Downloading Not a Mic"
curl -fsSL --proto '=https' --retry 2 -O "$downloads/$archive" -O "$downloads/SHA256SUMS"
grep " $archive\$" SHA256SUMS > checksum || fail "The release has no checksum for $archive."
if command -v sha256sum >/dev/null; then
  sha256sum -c checksum >/dev/null || fail "The downloaded file is damaged."
else
  shasum -a 256 -c checksum >/dev/null || fail "The downloaded file is damaged."
fi

install_macos() {
  major=$(sw_vers -productVersion | cut -d. -f1)
  minor=$(sw_vers -productVersion | cut -d. -f2)
  if [ "$major" -lt 14 ] || { [ "$major" -eq 14 ] && [ "$minor" -lt 2 ]; }; then
    fail "Not a Mic needs macOS 14.2 or newer."
  fi
  folder=/Applications
  [ -w "$folder" ] || folder="$HOME/Applications"
  app="$folder/Not a Mic.app"
  mkdir -p "$folder"
  ditto -x -k "$archive" new
  codesign --verify --strict "new/Not a Mic.app" || fail "The app has a broken signature."
  if pgrep -xq not-a-mic; then
    fail "Close Not a Mic and run this again."
  fi
  rm -rf "$app"
  mv "new/Not a Mic.app" "$app"
  echo "Installed in $app"
  [ -n "${NOT_A_MIC_NO_OPEN:-}" ] || open "$app"
}

install_linux() {
  mkdir new
  tar -xzf "$archive" -C new
  data="${XDG_DATA_HOME:-$HOME/.local/share}"
  bin="$HOME/.local/bin"
  mkdir -p "$bin" "$data/applications" "$data/icons/hicolor/scalable/apps"
  rm -f "$bin/not-a-mic"
  install -m 755 new/not-a-mic "$bin/not-a-mic"
  install -m 644 new/logo.svg "$data/icons/hicolor/scalable/apps/not-a-mic.svg"
  cat > "$data/applications/not-a-mic.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Not a Mic
Comment=Mix any sound into one virtual microphone
Exec="$bin/not-a-mic"
Icon=not-a-mic
Categories=AudioVideo;Audio;Mixer;
EOF
  command -v pactl >/dev/null || echo "Also install pactl: the package is called pulseaudio-utils."
  echo "Installed in $bin/not-a-mic. You can start it from the app menu."
}

case "$archive" in
  *macos*) install_macos ;;
  *linux*) install_linux ;;
esac
