#!/usr/bin/env bash
# Run from the project root. Simulate engine failures outside the checkout.
set -euo pipefail
base="$(mktemp -d)"
trap 'rm -rf -- "$base"' EXIT
src="$base/src"
bin="$src/engine/target/release/site-build"
mkdir -p "$src/scripts" "$(dirname "$bin")" "$base/content/blog" "$base/empty" "$base/bin"
cp scripts/build-site.mjs "$src/scripts/"
ln -s "$PWD/scripts/build.mjs" "$src/scripts/build.mjs"
export BLOG_BASE="$base" BLOG_ORIGIN=https://example.org SOURCE_DATE_EPOCH=1790812800
export SITE_CACHE_DIR="$base/cache" GALLERY_DIR="$base/empty"
unset SITE_BUILD_ENGINE SITE_PREVIOUS OUT_DIR CONTENT_DIR
printf '%s\n' '---' 'title: 自动回退测试' 'date: 2026-03-01' '---' '内容' > "$base/content/blog/sample.md"
cat > "$bin" <<'RUST'
#!/bin/sh
echo attempt >> "$BLOG_BASE/attempts"
mkdir -p "$OUT_DIR"
echo unfinished > "$OUT_DIR/partial.txt"
exit 42
RUST
chmod +x "$bin"
bash deploy/build-site.sh fallback > "$base/log" 2>&1
grep -q '自动回退到 Node.js' "$base/log"
test "$(wc -l < "$base/attempts")" = 1
first="$(readlink "$base/live")"
test ! -e "$first/partial.txt"
grep -q '自动回退测试' "$first/blog/sample/index.html"
grep -q 'https://example.org/blog/sample/' "$first/sitemap.xml"

# Direct Node mode must not even start Rust.
SITE_BUILD_ENGINE=node bash deploy/build-site.sh manual
test "$(wc -l < "$base/attempts")" = 1
second="$(readlink "$base/live")"
node test/compare-output.mjs "$first" "$second"

# Simulate a missing binary and a failing compiler. Keep the real Node builder.
mv "$bin" "$base/broken-rust"
printf '%s\n' '#!/bin/sh' 'exit 12' > "$base/bin/cargo"
chmod +x "$base/bin/cargo"
PATH="$base/bin:$PATH" bash deploy/build-site.sh compile-error > "$base/log" 2>&1
grep -q '自动回退到 Node.js' "$base/log"
live="$(readlink "$base/live")"
node test/compare-output.mjs "$first" "$live"

# A failed retry must leave the live release and content untouched.
mv "$base/broken-rust" "$bin"
mv "$src/scripts/build.mjs" "$base/original-node"
echo 'process.exit(7)' > "$src/scripts/build.mjs"
mkdir -p "$base/next/blog"
if bash deploy/build-site.sh fail "$base/next" > "$base/log" 2>&1; then exit 1; fi
grep -q 'Node.js 构建失败' "$base/log"
test "$(readlink "$base/live")" = "$live"
test -f "$base/content/blog/sample.md"
test -d "$base/next/blog"
test -z "$(find "$base/builds" -name 'partial.txt' -o -name '.site-retry-*')"
test "$(wc -l < "$base/attempts")" = 2
echo 'Rust failure, explicit Node, compilation failure and failed retry OK'
