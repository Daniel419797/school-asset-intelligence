# Build the production API from the Rust workspace.
FROM rust:1.94-bookworm AS builder
WORKDIR /app
COPY crates ./crates
RUN cargo build --release --locked --manifest-path crates/Cargo.toml -p sai-server

# Minimal runtime image; PostgreSQL migrations are embedded in the binary.
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home sai
COPY --from=builder /app/crates/target/release/sai-server /usr/local/bin/sai-server
USER sai
ENV SAI_BIND_ADDRESS=0.0.0.0:10000
ENV SAI_LOG_LEVEL=info
EXPOSE 10000
ENTRYPOINT ["/usr/local/bin/sai-server"]
