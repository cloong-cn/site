#!/bin/bash
set -eu
export BLOG_ORIGIN="$(cat /settings/origin)"
ln -sfn /app /srv/blog/src
flock -w 900 /srv/blog/.deploy.lock bash deploy/build-site.sh "Docker Compose"
exec java -jar /opt/blog.jar admin --config /settings/service.properties
