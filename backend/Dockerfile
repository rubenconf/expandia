FROM rust:1-slim AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --home /app expandia
WORKDIR /app
COPY --from=build /app/target/release/expandia-api /usr/local/bin/expandia-api
COPY data ./data
RUN mkdir cache && chown expandia cache
USER expandia
EXPOSE 8080
CMD ["expandia-api"]
