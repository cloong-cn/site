#!/bin/sh
# Both backends compile with JDK 21. Only SQLite loads the optional driver at runtime.
set -eu
cd "$(dirname "$0")"
mkdir -p build
classes=$(mktemp -d build/classes.XXXXXX)
trap 'rm -rf "$classes"' EXIT
if command -v javac >/dev/null 2>&1; then
  javac --release 21 -encoding UTF-8 -Xlint:all -Werror -d "$classes" $(find src -name '*.java')
else
  java -m jdk.compiler/com.sun.tools.javac.Main -encoding UTF-8 -Xlint:all -Werror -d "$classes" $(find src -name '*.java')
fi
printf 'Main-Class: blog.server.Main\nClass-Path: sqlite-jdbc.jar\n' > build/manifest.txt
if command -v jar >/dev/null 2>&1; then
  set -- jar
else
  set -- java -m jdk.jartool/sun.tools.jar.Main
fi
"$@" --create --file build/blog-server.jar --manifest build/manifest.txt -C "$classes" . sqlite.sql
echo "已生成 $(pwd)/build/blog-server.jar"
