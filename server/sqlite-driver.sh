#!/bin/sh
# Run only when deploying SQLite. Keep the driver next to blog-server.jar.
set -eu
cd "$(dirname "$0")"
mkdir -p build
version=3.50.3.0
file=$(mktemp build/driver.XXXXXX)
trap 'rm -f "$file"' EXIT
curl -fsSL "https://repo.maven.apache.org/maven2/org/xerial/sqlite-jdbc/$version/sqlite-jdbc-$version.jar" -o "$file"
if command -v sha256sum >/dev/null 2>&1; then set -- sha256sum; else set -- shasum -a 256; fi
echo "a3f53a2aa15ae9425a9e793bbe9c8e5288febeb4b65ef5c1a4e80d4c2045cf08  $file" | "$@" -c -
mv "$file" build/sqlite-jdbc.jar
