#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build
driver=$(find target/debug/build -path '*/not-a-mic-*/out/NotAMic.driver' -prune -exec stat -f '%m %N' {} + |
  sort -rn | head -1 | cut -d ' ' -f 2-)
test=$(mktemp -d)/smoke_test
xcrun clang -Wall -o "$test" driver/smoke_test.c -framework CoreAudio -framework CoreFoundation
"$test" "$driver/Contents/MacOS/NotAMic"
