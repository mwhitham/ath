# ath-host, the optional program that serves many athletes' records over HTTPS.
# docs/developers/host/install-and-start.mdx explains the configuration, and
# docs/developers/host/run-with-docker.mdx explains how to run this image. Each
# release publishes it for linux/amd64 and linux/arm64 (D385).
#
# Build from the repository root:
#
#   docker build -f host/Dockerfile -t ath-host .
#
# Run it with the settings in the ATH_HOST_SETTINGS environment variable and the
# data folder as a volume:
#
#   docker run -v ath-host-data:/data -e ATH_HOST_SETTINGS="$(cat ath-host.json)" -p 127.0.0.1:8080:8080 ath-host
#
# Or mount the folder that holds ath-host.json at /config. With no --config and no
# ATH_HOST_SETTINGS, the host reads /config/ath-host.json, as images before 3.3.0
# did, and its log says so:
#
#   docker run -v ath-host-data:/data -v /etc/ath-host:/config:ro -p 127.0.0.1:8080:8080 ath-host

# Keep this equal to the channel in rust-toolchain.toml. The install step below reads
# that file, so the build uses the pinned toolchain in any case.
ARG RUST_VERSION=1.100.0

FROM rust:${RUST_VERSION}-slim-trixie AS build
WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup toolchain install
COPY . .
RUN cargo build --release --locked -p athleticstandard-host --bin ath-host

FROM debian:trixie-slim
# The GitHub Container Registry shows these on the image's page, and the source
# address links the image to this repository.
LABEL org.opencontainers.image.title="ath-host" \
      org.opencontainers.image.description="ath-host, the optional Athletic Standard program that serves athletes' records over HTTPS" \
      org.opencontainers.image.source="https://github.com/mwhitham/ath" \
      org.opencontainers.image.licenses="MIT"
# The libSQL client reads the system's certificate authorities for TLS.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
# The host runs as its own user, without administrator rights. Only that user can
# read the data folder.
RUN useradd --system --user-group --uid 10001 --home-dir /data --no-create-home \
        --shell /usr/sbin/nologin ath-host \
    && mkdir -p /data /config \
    && chown ath-host:ath-host /data \
    && chmod 700 /data
COPY --from=build /src/target/release/ath-host /usr/local/bin/ath-host
USER ath-host
VOLUME ["/data"]
EXPOSE 8080
# Container platforms stop a container with SIGTERM; Railway sends nothing else.
# The host then takes no new connections, finishes the requests it has, and exits.
# It does the same on SIGINT.
STOPSIGNAL SIGTERM
ENTRYPOINT ["ath-host"]
# With no --config, the host reads its settings from ATH_HOST_SETTINGS, or else
# from /config/ath-host.json if that file is there.
CMD ["serve"]
