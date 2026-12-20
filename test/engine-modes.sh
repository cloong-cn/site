#!/usr/bin/env bash
# Run at the project root with the release binary already built.
set -euo pipefail
base="$(mktemp -d)"
trap 'rm -rf -- "$base"' EXIT
export BLOG_ORIGIN=https://example.org SOURCE_DATE_EPOCH=1790812800
export SITE_CACHE_DIR="$base/cache" SITE_PUBLISH=1
unset CONTENT_DIR OUT_DIR SITE_PREVIOUS SITE_BUILD_ENGINE
for mode in --static --dev --preview; do
  echo "Testing $mode"
  OUT_DIR="$base/node" node scripts/build.mjs "$mode"
  OUT_DIR="$base/rust" engine/target/release/site-build "$mode"
  node test/compare-output.mjs "$base/node" "$base/rust"
done

# Exercise the deployment script across engine switches in a private directory.
export BLOG_BASE="$base"
ln -s "$PWD" "$base/src"
mkdir -p "$base/content/blog"
printf '%s\n' '---' 'title: 发布测试' 'date: 2026-06-01' '---' '正文' > "$base/content/blog/example.md"
SITE_BUILD_ENGINE=node bash deploy/build-site.sh initial
first="$(readlink "$base/live")"
bash deploy/build-site.sh rust >"$base/default.log" 2>&1
grep -q "Rust built" "$base/default.log"
second="$(readlink "$base/live")"
test "$first" != "$second"
node test/compare-output.mjs "$first" "$second"
test "$first/blog/example/index.html" -ef "$second/blog/example/index.html"
if SITE_BUILD_ENGINE=invalid bash deploy/build-site.sh invalid; then exit 1; fi
test "$(readlink "$base/live")" = "$second"
echo 'Release switching, hard links and failure handling OK'
