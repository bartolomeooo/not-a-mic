#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build
driver=$(ls -dt target/debug/build/not-a-mic-*/out/NotAMic.driver | head -1)
test=$(mktemp -d)/smoke_test
xcrun clang -Wall -o "$test" driver/smoke_test.c -framework CoreAudio -framework CoreFoundation
"$test" "$driver/Contents/MacOS/NotAMic"
