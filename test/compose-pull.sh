#!/usr/bin/env bash
# No registry or running containers are required.
set -euo pipefail
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/deploy" "$work/bin"
cp compose.yaml "$work/"
cp deploy/compose.sh "$work/deploy/"
cd "$work"
unset BLOG_IMAGE SITE_BUILD_ENGINE COMPOSE_FILE
docker compose config --format json > default.json
BLOG_IMAGE=ghcr.io/example/test:sha-abc SITE_BUILD_ENGINE=node docker compose config --format json > override.json
python3 - <<'PY'
import json
for config, image, engine in [('default', 'ghcr.io/cloong-cn/site:java', 'rust'),
                              ('override', 'ghcr.io/example/test:sha-abc', 'node')]:
    with open(config + '.json') as f:
        services = json.load(f)['services']
    assert all('build' not in s for s in services.values())
    assert all(services[s]['image'] == image for s in ['init', 'admin', 'comments'])
    assert services['admin']['environment']['SITE_BUILD_ENGINE'] == engine
PY

cat > bin/docker <<'DOCKER'
#!/bin/sh
echo "$*" >> calls
if [ "$2" = pull ] && [ -n "$FAIL_PULL" ]; then exit 1; fi
DOCKER
chmod +x bin/docker
export PATH="$work/bin:$PATH"
if FAIL_PULL=1 bash deploy/compose.sh blog.example.org; then exit 1; fi
test "$(cat calls)" = 'compose pull --policy always init'
cp .env original
: >calls
bash deploy/compose.sh
cmp original .env
diff -u - calls <<'EXPECTED'
compose pull --policy always init
compose up -d --no-build --pull missing --wait
EXPECTED
echo 'Pull-only deployment and pull failure handling OK'
