# The image every browser slot runs: Chrome and browserd, nothing else.
# Build context: the repo root.
#
# Run it with the seccomp profile beside this file, or Chrome's sandbox can't
# start and Chrome refuses to run (it is never started with --no-sandbox):
#
#   --security-opt seccomp=docker/trased-browser/chrome-seccomp.json
#   --security-opt no-new-privileges:true --cap-drop ALL
#   --read-only --tmpfs /tmp --shm-size 1g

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
RUN cargo chef cook --release --recipe-path recipe.json -p browserd

COPY ./Cargo.toml ./Cargo.lock ./
COPY ./crates ./crates
RUN cargo build --release --bin browserd

FROM ubuntu:26.04
WORKDIR /app

# Bootstrap HTTPS before Ubuntu's ca-certificates package is installed.
COPY --from=chef /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
# Use the mirror verified from the deployment host; the default endpoints time out.
RUN sed -i 's|http://archive.ubuntu.com/ubuntu|https://mirrors.edge.kernel.org/ubuntu|g; s|http://security.ubuntu.com/ubuntu|https://mirrors.edge.kernel.org/ubuntu|g' \
    /etc/apt/sources.list.d/ubuntu.sources \
    && echo 'Acquire::https::CaInfo "/etc/ssl/certs/ca-certificates.crt";' > /etc/apt/apt.conf.d/99https-ca

# What Chrome links against, and fonts so pages don't render as boxes.
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    unzip \
    tini \
    fonts-liberation \
    fonts-noto-core \
    fonts-noto-cjk \
    fonts-noto-color-emoji \
    libasound2t64 \
    libatk-bridge2.0-0t64 \
    libatk1.0-0t64 \
    libatspi2.0-0t64 \
    libcairo2 \
    libcups2t64 \
    libdbus-1-3 \
    libdrm2 \
    libexpat1 \
    libgbm1 \
    libglib2.0-0t64 \
    libnspr4 \
    libnss3 \
    libpango-1.0-0 \
    libudev1 \
    libx11-6 \
    libxcb1 \
    libxcomposite1 \
    libxdamage1 \
    libxext6 \
    libxfixes3 \
    libxkbcommon0 \
    libxrandr2 \
    && rm -rf /var/lib/apt/lists/*

# Chrome for Testing: Google's own Chrome build for automation. Unlike the
# stable channel it never updates itself and every version stays downloadable,
# so this image builds the same browser every time. Bump it deliberately.
ARG CHROME_VERSION=158.0.8127.107
RUN curl -fsSL -o /tmp/chrome.zip "https://storage.googleapis.com/chrome-for-testing-public/${CHROME_VERSION}/linux64/chrome-linux64.zip" \
    && unzip -q /tmp/chrome.zip -d /opt \
    && rm /tmp/chrome.zip \
    && ln -s /opt/chrome-linux64/chrome /usr/bin/google-chrome

COPY --from=builder /app/target/release/browserd /usr/local/bin/browserd
RUN chmod +x /usr/local/bin/browserd

# Not root: Chrome's sandbox is the namespace kind, which needs no privileges.
USER 1001:1001
ENV HOME=/tmp
ENV BROWSER_MODE=headless
ENV BROWSERD_PORT=7400
EXPOSE 7400

# An init as pid 1 to reap Chrome's children when a lease ends.
ENTRYPOINT ["tini", "--"]
CMD ["browserd"]
