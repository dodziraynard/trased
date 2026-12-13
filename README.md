# Trased

Cloud browsers and a browser MCP for AI agents. https://trased.dev

A monorepo: a Rust workspace (`crates/*`) and the site (`trased-web`).

| Path | What it is |
| --- | --- |
| `crates/trased-api` | The API (Rust, axum, Postgres). Today: the waitlist. |
| `trased-web` | The site (React Router, Vite, Tailwind), prerendered and served by nginx. |
| `docs/adr` | Decisions worth remembering. |

## Develop

```sh
pnpm install
cp crates/trased-api/env.example crates/trased-api/.env  # set DATABASE_URL
make dev            # API on :2030 and the site on :5173
make test-api
```

## API

| Route | |
| --- | --- |
| `GET /health` | `OK` when the database answers. |
| `POST /v1/waitlist` | `{ "email": "...", "source": "..." }`. Stores the address once and sends one confirmation email. |

Environment, read by `crates/trased-api/src/args.rs`:

| Variable | Default | |
| --- | --- | --- |
| `DATABASE_URL` | required | Postgres. Tables are created on boot (`src/db/store.rs`). |
| `TRASED_PORT` | `2030` | |
| `TRASED_PUBLIC_URL` | `http://localhost:2030` | |
| `TRASED_SITE_URL` | `https://trased.dev` | Linked from emails. |
| `RESEND_API_KEY` | unset | Without it, signups are stored and no email goes out. |
| `RESEND_FROM_EMAIL` | `Trased <founders@trased.dev>` | Must be a verified Resend sender. |

## Deploy

Coolify builds each service from its Dockerfile, with the repo root as the build context. Nothing goes through a registry.

| Service | Dockerfile | Port | Domain |
| --- | --- | --- | --- |
| `trased-api` | `crates/trased-api/Dockerfile` | 2030 | `api.trased.dev` |
| `trased-web` | `trased-web/Dockerfile` | 3000 | `trased.dev` |

Postgres is a Coolify-managed database in the same project.
