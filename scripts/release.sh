#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
current=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
IFS=. read -r major minor patch <<EOF
$current
EOF
case "${1:-}" in
  major) next="$((major + 1)).0.0" ;;
  minor) next="$major.$((minor + 1)).0" ;;
  patch) next="$major.$minor.$((patch + 1))" ;;
  *) echo "Usage: $0 major|minor|patch" >&2; exit 1 ;;
esac
if [ -n "$(git status --porcelain)" ]; then
  echo "Commit or stash your changes first." >&2
  exit 1
fi
git fetch origin master
git switch -c "release-$next" origin/master
sed "s/^version = \"$current\"/version = \"$next\"/" Cargo.toml > Cargo.toml.new
mv Cargo.toml.new Cargo.toml
cargo update --package not-a-mic
git commit -am "Release $next"
git push -u origin "release-$next"
gh pr create --title "Release $next" --label release \
  --body "Merging this publishes version $next for all systems."
