# The context is the tested release bundle produced by native-bundle.sh.
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends libavif-bin && rm -rf /var/lib/apt/lists/*
WORKDIR /opt/site
COPY --chmod=755 site-native /usr/local/bin/site-native
COPY frontend ./frontend
RUN chmod -R a+rX frontend && ! command -v java && ! command -v node
USER 1000:1000
ENTRYPOINT ["/usr/local/bin/site-native"]
