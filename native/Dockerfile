# The context is the tested release bundle produced by native-bundle.sh.
FROM debian:trixie-slim
WORKDIR /opt/site
COPY --chmod=755 site-native /usr/local/bin/site-native
COPY frontend ./frontend
RUN chmod -R a+rX frontend && ! command -v java && ! command -v node
USER 1000:1000
ENTRYPOINT ["/usr/local/bin/site-native"]
