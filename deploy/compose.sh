#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
if [ "$#" -gt 0 ]; then
  if ! [[ "$1" =~ ^[a-z0-9][a-z0-9.-]*\.[a-z]{2,}$ ]]; then
    echo "请传入纯域名，例如 bash deploy/compose.sh blog.example.com" >&2
    exit 1
  fi
  if [ -e .env ]; then
    grep -Fxq "BLOG_DOMAIN=$1" .env || { echo '已有 .env，请核对 BLOG_DOMAIN，未覆盖配置。' >&2; exit 1; }
  else
    printf 'BLOG_DOMAIN=%s\nBLOG_HTTP=80\nBLOG_HTTPS=443\nBLOG_INGEST=false\n' "$1" > .env
  fi
fi
# Pull before recreating any containers. All three app services use this image.
docker compose pull --policy always init
docker compose up -d --no-build --pull missing --wait
echo '查看后台地址、密码和验证器密钥：docker compose run --rm --no-deps init cat /keys/login'
