FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --manifest-path src-tauri/features/misty_node/Cargo.toml \
    && cp src-tauri/features/misty_node/target/release/misty-node /misty-node

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /misty-node /usr/local/bin/misty-node
ENV MISTY_NODE_DATA=/data
VOLUME ["/data"]
ENTRYPOINT ["/usr/local/bin/misty-node"]
