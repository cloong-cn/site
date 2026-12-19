FROM node:22-trixie-slim AS node
WORKDIR /app
COPY package.json ./
RUN --mount=type=secret,id=npm_ca \
    if [ -f /run/secrets/npm_ca ]; then export NODE_EXTRA_CA_CERTS=/run/secrets/npm_ca; fi; \
    npm install --omit=dev --no-fund --no-audit

FROM eclipse-temurin:21-jdk-jammy AS java
WORKDIR /build
COPY server/src server/src
COPY server/build.sh server/sqlite.sql server/
RUN sh server/build.sh

FROM eclipse-temurin:21-jdk-jammy
WORKDIR /app
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /app/node_modules ./node_modules
COPY --from=java /build/server/build/blog-server.jar /opt/blog.jar
COPY --chown=1000:1000 . .
RUN command -v flock && node -v && mkdir -p /app/.cache && chown 1000:1000 /app/.cache
ENV LANG=C.UTF-8 HOME=/tmp
USER 1000:1000
