#!/usr/bin/env bash
# Run at repository root. Exercise the shipped alias matchers with an isolated
# HTTP server standing in for the admin's 301 handler. No host ports or volumes.
set -euo pipefail
for proxy in nginx caddy; do
  if [[ $proxy == nginx ]]; then
    image=nginx:alpine
    config=$(cat <<'CONF'
events {}
http {
    server { listen 127.0.0.1:8788; return 301 /blog/new/; }
    server {
        listen 8080;
        root /srv/blog/live;
CONF
      sed -n '/# Keep the internal alias marker/,/error_page 404/{ /error_page 404/!p; }' deploy/nginx.conf
      echo '} }')
  else
    image=caddy:2.11-alpine
    config=$(cat <<'CONF'
:8788 {
    redir * /blog/new/ 301
}
CONF
      sed -n '/^yourname.dev {/,$p' deploy/Caddyfile | sed 's/^yourname.dev {/:8080 {/')
  fi
  docker run --rm --network none -i --entrypoint sh "$image" -ec '
    mkdir -p /srv/blog/live/blog/old /srv/blog/live/blog/new
    cd /srv/blog/live/blog
    echo article > new/index.html
    for suffix in "" .gz .br; do echo new > "old/redirect.txt$suffix"; done
    if [ "$0" = nginx ]; then
      cat > /tmp/nginx.conf
      nginx -c /tmp/nginx.conf
    else
      cat > /tmp/Caddyfile
      caddy start --config /tmp/Caddyfile
    fi
    base=http://127.0.0.1:8080/blog
    for suffix in "" .gz .br; do
      if wget -Y off -S -O /dev/null "$base/old/redirect.txt$suffix" 2>/tmp/status; then cat /tmp/status; exit 1; fi
      grep -E "HTTP/1\.[01] 404" /tmp/status || { cat /tmp/status; exit 1; }
    done
    wget -Y off -S -O /tmp/article "$base/old/" 2>/tmp/status || { cat /tmp/status; exit 1; }
    grep -E "HTTP/1\.[01] 301" /tmp/status
    grep -x article /tmp/article
  ' "$proxy" <<< "$config"
done
