#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if grep -rnE '(^|[[:space:]])//|/\*' --include='*.rs' src build.rs; then
  echo "Remove the comments above. Use clear names, or explain it in a README." >&2
  exit 1
fi
long=$(find src -name '*.rs' ! -name tests.rs -exec wc -l {} + | awk '$2 != "total" && $1 > 500')
if [ -n "$long" ]; then
  echo "$long"
  echo "Split the files above: the limit is 500 lines." >&2
  exit 1
fi
