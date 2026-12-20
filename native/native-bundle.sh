#!/usr/bin/env bash
# Run from the project root on a CI runner with Rust, Node and npm dependencies.
set -euo pipefail
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
cargo test --release --locked --manifest-path native/Cargo.toml
cargo build --release --locked --manifest-path native/Cargo.toml
export SITE_NATIVE="$PWD/native/target/release/site-native" NATIVE_ASSETS="$out/frontend"
OUT_DIR="$NATIVE_ASSETS" node scripts/build.mjs --frontend-only
OUT_DIR="$out/example" BLOG_ORIGIN=https://example.org "$SITE_NATIVE" build
python3 test/native.py
if [[ -n "${PG_TEST_PORT:-}" ]]; then
  NATIVE_FIXTURE_PG_PORT="$PG_TEST_PORT" python3 test/native.py
fi
mkdir "$out/bundle"
cp "$SITE_NATIVE" "$out/bundle/"
mv "$NATIVE_ASSETS" "$out/bundle/frontend"
image=${NATIVE_IMAGE:-site-native:local}
docker build --file native/Dockerfile --tag "$image" "$out/bundle"
cp -R content "$out/sample"
chmod -R a+rX "$out/sample"
docker run --rm --read-only --tmpfs /tmp --network none \
  -v "$out/sample:/example:ro" -e CONTENT_DIR=/example -e OUT_DIR=/tmp/site \
  -e BLOG_ORIGIN=https://example.org "$image" build
if [[ -n "${PG_TEST_PORT:-}" ]]; then
  python3 test/native-compose.py
fi
NATIVE_COMPOSE_SQLITE=1 python3 test/native-compose.py
if [[ "${NATIVE_MIGRATION_TEST:-}" == 1 ]]; then
  NATIVE_ASSETS="$out/bundle/frontend" PGHOST=127.0.0.1 PGUSER=postgres \
    PGPASSWORD="$NATIVE_TEST_PG_PASSWORD" python3 test/to-sqlite.py
fi
