# Multi-stage build; keeps the final image small
FROM rust:1.81-slim AS builder

WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY shared-types/ ./shared-types/
COPY agent/ ./agent/

# Build with dev-mode feature (no OS privileges needed in Docker)
RUN cargo build --release --features dev-mode -p safenet-agent

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /build/target/release/safenet-agent /usr/local/bin/

ENV RUST_LOG=safenet_agent=info
EXPOSE 9090 8080

ENTRYPOINT ["safenet-agent"]
