#!/usr/bin/env bash
# Smoke-test the actual runtime without a registry connection or production volumes.
set -euo pipefail
image="${1:?Supply an image to test}"
run_engine() {
  local mode="$1"
  shift
  docker run --rm --network none "$@" \
    -e SITE_PUBLISH=1 -e CONTENT_DIR=/tmp/articles -e GALLERY_DIR=/tmp/empty \
    -e OUT_DIR=/tmp/site -e BLOG_ORIGIN=https://example.org -e SOURCE_DATE_EPOCH=1790812800 \
    "$image" bash -ec '
      test "$SITE_PREBUILT" = 1
      if command -v cargo; then exit 1; fi
      mkdir -p /tmp/articles/blog
      printf "%s\n" "---" "title: Hello" "date: 2026-01-01" "---" "Hello world" > /tmp/articles/blog/hello.md
      node scripts/build-site.mjs > /tmp/build.log 2>&1 || { cat /tmp/build.log >&2; exit 1; }
      cat /tmp/build.log >&2
      if grep -q "编译 Rust" /tmp/build.log; then exit 1; fi
      if [ "$1" = rust ]; then
        grep -Eq "^Rust built [0-9]+ pages," /tmp/build.log
        if grep -Fq -e "自动回退到 Node.js" -e "使用 Node.js 构建站点" /tmp/build.log; then exit 1; fi
      else
        grep -q "自动回退到 Node.js" /tmp/build.log
      fi
      cd /tmp/site
      sha256sum index.html blog/hello/index.html sitemap.xml rss.xml
    ' bash "$mode"
}
rust="$(run_engine rust)"
# Mask the binary in a temporary container without changing the image.
node="$(run_engine fallback --tmpfs /app/engine/target/release)"
test "$rust" = "$node"
echo 'Rust and Node fallback outputs match'
