# Build context: the repo root.
FROM rust:1.96-trixie AS chef
WORKDIR /app
RUN cargo install cargo-chef --locked

FROM chef AS planner
COPY ./Cargo.toml ./Cargo.lock ./
COPY ./crates ./crates
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
WORKDIR /app

COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json

COPY ./Cargo.toml ./Cargo.lock ./
COPY ./crates ./crates

WORKDIR /app/crates/trased-api
RUN cargo build --release --bin trased-api

FROM debian:trixie-slim
WORKDIR /app

RUN apt-get update && apt-get install -y \
    ca-certificates \
    curl \
    tini \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/trased-api /usr/local/bin/trased-api
RUN chmod +x /usr/local/bin/trased-api

RUN addgroup --gid 1001 trased \
    && adduser --uid 1001 --gid 1001 --home /app --disabled-password --gecos "" trased
USER trased

ENV TRASED_PORT=2030
EXPOSE 2030

ENTRYPOINT ["tini", "--"]
CMD ["trased-api"]
