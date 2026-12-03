FROM docker.io/library/rust:1-bookworm AS builder
WORKDIR /src
COPY Cargo.toml ./
# Cache dependencies before copying source.
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release && rm -rf src
COPY src ./src
RUN touch src/main.rs && cargo build --release

FROM docker.io/library/debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /src/target/release/nostr-bench-rs /usr/local/bin/nostr-bench-rs
ENTRYPOINT ["/usr/local/bin/nostr-bench-rs"]
