# Build context: the repo root.
# ===============================
# Stage 1 – Build
# ===============================
FROM node:22-bookworm AS builder
WORKDIR /app

RUN npm install -g pnpm@10

# Copy workspace config and manifests first for layer caching
COPY pnpm-workspace.yaml package.json pnpm-lock.yaml ./
COPY trased-web/package.json ./trased-web/
RUN pnpm install --frozen-lockfile

COPY trased-web ./trased-web

WORKDIR /app/trased-web
RUN pnpm run build

# ===============================
# Stage 2 – Runtime
# ===============================
FROM nginx:alpine AS production

COPY --from=builder /app/trased-web/build/client /usr/share/nginx/html
COPY trased-web/nginx/default.conf /etc/nginx/conf.d/default.conf

EXPOSE 3000

CMD ["nginx", "-g", "daemon off;"]
