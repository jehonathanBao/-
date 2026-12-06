ARG RUST_IMAGE=rust:1-bookworm
FROM ${RUST_IMAGE} AS build
WORKDIR /src
COPY services/alt-anomaly/Cargo.toml services/alt-anomaly/Cargo.lock services/alt-anomaly/
COPY services/alt-anomaly/src services/alt-anomaly/src
COPY src/alerts/discord_mentions.rs src/alerts/discord_mentions.rs
RUN cargo build --locked --release --manifest-path services/alt-anomaly/Cargo.toml

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/services/alt-anomaly/target/release/bacm-anomaly /app/bacm-anomaly
USER 10001:10001
EXPOSE 3011
ENTRYPOINT ["/app/bacm-anomaly"]
