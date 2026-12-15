# trased-launcher: starts a browser container per session. Build context: the repo root.
#
# It reaches Docker only through the socket proxy named by DOCKER_HOST (see docs/launcher.md),
# never through a mounted socket, so it runs as an ordinary user with nothing mounted.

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
RUN cargo chef cook --release --recipe-path recipe.json -p trased-launcher

COPY ./Cargo.toml ./Cargo.lock ./
COPY ./crates ./crates
# The browsers' seccomp profile is built into the launcher, so every container it starts gets it.
COPY ./docker/trased-browser/chrome-seccomp.json ./docker/trased-browser/chrome-seccomp.json
RUN cargo build --release --bin trased-launcher

# curl for the health check; nothing else is needed at run time.
FROM buildpack-deps:trixie-curl
COPY --from=builder /app/target/release/trased-launcher /usr/local/bin/trased-launcher
USER 1001:1001
ENV LAUNCHER_PORT=7500
EXPOSE 7500
HEALTHCHECK --interval=5s --timeout=5s --start-period=10s --retries=10 \
    CMD curl -fsS "http://localhost:${LAUNCHER_PORT}/health" > /dev/null || exit 1
# Stopping it leaves every browser container running; the next copy takes them over.
STOPSIGNAL SIGTERM
CMD ["trased-launcher"]
