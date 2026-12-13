# Trased

Cloud browsers and a browser MCP for AI agents. https://trased.dev

This repo is a monorepo. Today it holds the first slice: the landing page and the waitlist.

| Path | What it is |
| --- | --- |
| `web/` | The landing page, a single static `index.html` served by nginx. nginx also forwards `/v1/*` to the API, so the waitlist form posts to its own origin. |
| `crates/trased-api/` | The API (Rust, axum). `POST /v1/waitlist` stores an email once in Postgres and, when `RESEND_API_KEY` is set, sends one confirmation. `GET /healthz` checks the database. |
| `docker-compose.yml` | The whole stack: `trased-web`, `trased-api`, `postgres`. Coolify builds it from the Dockerfiles here. |

## Run it locally

```sh
SERVICE_PASSWORD_POSTGRES=dev docker compose up --build
```

Then add a port to `trased-web` (for example `ports: ["8080:80"]`) or reach it through your own proxy.

## Environment

| Variable | Needed | Purpose |
| --- | --- | --- |
| `SERVICE_PASSWORD_POSTGRES` | yes | Postgres password. Coolify generates it. |
| `RESEND_API_KEY` | no | Sends the waitlist confirmation. Without it, signups are stored and no email goes out. |
| `WAITLIST_FROM` | no | Sender, default `Trased <hello@trased.dev>`. The domain must be verified in Resend. |

## Reading the waitlist

```sh
docker compose exec postgres psql -U trased -d trased -c 'select email, created_at from waitlist order by id desc'
```
