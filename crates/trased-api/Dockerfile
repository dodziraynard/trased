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

# curl, wget and CA certificates are already in this image, so the runtime stage
# installs nothing: the deployment host's route to the default apt mirrors is unreliable.
FROM buildpack-deps:trixie-curl
WORKDIR /app

COPY --from=builder /app/target/release/trased-api /usr/local/bin/trased-api
COPY ./crates/trased-api/scripts/smoke.sh /usr/local/bin/trased-smoke
RUN chmod +x /usr/local/bin/trased-api /usr/local/bin/trased-smoke

USER 1001:1001

ENV TRASED_PORT=2030
EXPOSE 2030

# The same check the deployment host was already making from outside, now carried by the image:
# a new copy takes traffic only once it answers, and one that stops answering is replaced.
HEALTHCHECK --interval=5s --timeout=5s --start-period=5s --retries=10 \
    CMD curl -fsS "http://localhost:${TRASED_PORT}/health" > /dev/null || exit 1

CMD ["trased-api"]
