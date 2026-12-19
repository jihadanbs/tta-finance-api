# Stage 1: Build binary
FROM rust:1.100-bookworm AS builder
WORKDIR /app

# Cache dependency dulu
COPY Cargo.toml Cargo.lock* ./
RUN mkdir src && echo "fn main() {}" > src/main.rs
RUN cargo build --release || true
RUN rm -rf src

# Copy source & build release
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release --locked

# Stage 2: Minimal runtime
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/tta-finance-api /app/tta-finance-api

EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["/app/tta-finance-api"]