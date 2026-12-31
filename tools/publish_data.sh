#!/usr/bin/env bash
# Publish the songbook data to R2 (plan 006 D1), so a song added goes live in about a minute without an app deploy:
# the app reads /api/data/<file> first and falls back to the copy bundled in its build.
#
#   1. checks: the library and guide tests (codes, ranges, guides point at songs, no unofficial copy of an official
#      song); nothing is uploaded unless they pass
#   2. the data must be committed and pushed to develop: every deploy uploads the release's own copy again, so data
#      that only lived in R2 would be lost at the next release
#   3. upload library.json, mv_guides.json, mv_songs.json, popularity.json and the phone page's songs.txt, then read them back from prod
#
# Usage: tools/publish_data.sh        (KTV_URL overrides the site read back)
set -euo pipefail
cd "$(dirname "$0")/.."
WRANGLER="npx --yes wrangler@4.141.0"
BUCKET=ktv-data
URL=${KTV_URL:-https://ktv-rs.solana-thailand.workers.dev}
FILES=(library.json mv_guides.json mv_songs.json popularity.json)

git diff --quiet HEAD -- "${FILES[@]/#/assets/}" || { echo "commit the songbook files in assets/ first" >&2; exit 1; }
git fetch -q origin develop
git merge-base --is-ancestor HEAD origin/develop || { echo "push this commit to develop first (the next deploy republishes develop's data)" >&2; exit 1; }

cargo test --quiet --locked --test library_test --test catalog_test
cargo test --quiet --locked --manifest-path tools/ktv-tools/Cargo.toml --test harvest_test --test mv_test --test mv_songs_test --test popularity_test

out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
cargo run --quiet --locked --example songs_index > "$out/songs.txt"

for file in "${FILES[@]}"; do
    $WRANGLER r2 object put "$BUCKET/$file" --file "assets/$file" --content-type application/json --remote
done
$WRANGLER r2 object put "$BUCKET/songs.txt" --file "$out/songs.txt" --content-type "text/plain; charset=utf-8" --remote

for file in "${FILES[@]}"; do
    curl -fsS "$URL/api/data/$file" | cmp -s - "assets/$file" || { echo "prod does not serve the new $file yet" >&2; exit 1; }
done
curl -fsS "$URL/api/data/songs.txt" | cmp -s - "$out/songs.txt" || { echo "prod does not serve the new songs.txt yet" >&2; exit 1; }
echo "published: $(rg -c '^    \[' assets/library.json) library songs; open apps pick them up within a minute of a reload"
