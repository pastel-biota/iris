# syntax=docker/dockerfile:1

# Builds Iris from source. The release workflow publishes a prebuilt image instead
# (ghcr.io/pastel-biota/iris, from .github/workflows/Dockerfile); use this one to run
# an unreleased revision or a fork.
#
#   docker build -t iris .
#   docker run -v ./config:/config -v ./data:/data -p 8080:8080 iris
#
# The config is read from /config/iris.toml; its `ingest.dir` should point at a
# mounted volume (e.g. /data). See examples/ for a working setup.

FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked \
    && cp target/release/iris /iris

FROM ubuntu:24.04
WORKDIR /app
COPY --from=build /iris ./iris
RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 runner \
    && useradd --uid 10001 --gid runner --create-home runner
USER runner
EXPOSE 8080
ENTRYPOINT ["/app/iris", "-c", "/config/iris.toml"]
CMD ["server"]
