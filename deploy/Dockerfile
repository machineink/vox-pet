# The vox-pet server's image: the server, Litestream and the start script.
# Cloudflare Containers runs it behind the edge Worker (apps/edge); it runs the
# same anywhere else (Kubernetes, a VM), given the environment in start.sh.
#
#   docker build -f deploy/Dockerfile -t vox-pet .
#
# Build from the repository's root.

ARG RUST_VERSION=1.100
ARG DEBIAN=bookworm
# Litestream streams the SQLite database to R2 (start.sh). The SHA-256 is the
# one in the release's checksums.txt.
ARG LITESTREAM_VERSION=0.5.18
ARG LITESTREAM_SHA256=d3687b9fd0f2e9426bbd3da828429ff3f1dfc5c9b74d54fdf028e4ee510e7dea

FROM rust:${RUST_VERSION}-${DEBIAN} AS server
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p vox-pet \
    && mkdir -p /out && cp target/release/vox-pet /out/

FROM debian:${DEBIAN}-slim AS litestream
ARG LITESTREAM_VERSION
ARG LITESTREAM_SHA256
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL -o /tmp/litestream.tar.gz "https://github.com/benbjohnson/litestream/releases/download/v${LITESTREAM_VERSION}/litestream-${LITESTREAM_VERSION}-linux-x86_64.tar.gz" \
    && echo "${LITESTREAM_SHA256}  /tmp/litestream.tar.gz" | sha256sum -c - \
    && mkdir -p /out && tar xzf /tmp/litestream.tar.gz -C /out litestream

FROM debian:${DEBIAN}-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tini \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home-dir /var/lib/vox-pet --create-home vox-pet
COPY --from=server /out/vox-pet /opt/vox-pet/bin/vox-pet
COPY --from=litestream /out/litestream /opt/vox-pet/bin/litestream
COPY --chmod=755 deploy/start.sh /opt/vox-pet/bin/start.sh
COPY deploy/litestream.yml /opt/vox-pet/etc/litestream.yml
ENV PATH=/opt/vox-pet/bin:$PATH
USER 10001
EXPOSE 7710
# tini passes SIGTERM on: Litestream syncs once more after the server stops.
ENTRYPOINT ["/usr/bin/tini", "--", "/opt/vox-pet/bin/start.sh"]
