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

FROM eclipse-temurin:21-jdk-jammy AS runtime
WORKDIR /app
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /app/node_modules ./node_modules
COPY --from=java /build/server/build/blog-server.jar /opt/blog.jar
COPY --chown=1000:1000 . .
RUN command -v flock && node -v && mkdir -p /app/.cache && chown 1000:1000 /app/.cache
ENV LANG=C.UTF-8 HOME=/tmp
USER 1000:1000

FROM runtime AS site-node
ENV SITE_BUILD_ENGINE=node

# Keep the standalone Node engine available if compilation fails.
FROM rust:1.85-bullseye AS compiler
WORKDIR /build
COPY engine/Cargo.toml engine/Cargo.lock ./
COPY engine/src ./src
RUN --mount=type=secret,id=npm_ca \
    if [ -f /run/secrets/npm_ca ]; then export CARGO_HTTP_CAINFO=/run/secrets/npm_ca; fi; \
    mkdir /export && if cargo build --release --locked; then \
      install -m 755 target/release/site-build /export/site-build; \
    else echo "Rust compilation failed, using Node.js" >&2; fi

FROM runtime AS site-rust
COPY --from=compiler /export/ /app/engine/target/release/
ENV SITE_BUILD_ENGINE=rust
