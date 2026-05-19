# syntax=docker/dockerfile:1

FROM rust:1.95.0-bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY src ./src
COPY tests ./tests

RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

RUN useradd --system --uid 10001 --create-home --home-dir /home/issue issue \
    && mkdir -p /data \
    && chown -R issue:issue /data
WORKDIR /app

COPY --from=builder /app/target/release/issue-tracker /usr/local/bin/issue-tracker
COPY --chmod=755 docker/entrypoint.sh /usr/local/bin/issue-tracker-entrypoint

ENV ISSUE_TRACKER_STATE_DIR=/data
VOLUME ["/data"]
EXPOSE 8787

USER issue
ENTRYPOINT ["issue-tracker-entrypoint"]
CMD ["serve"]
