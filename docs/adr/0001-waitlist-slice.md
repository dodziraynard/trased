# 0001: The first slice is the waitlist

Date: 2026-12-13

## Decision

Ship the landing page and a waitlist before any browser code, in the layout the rest of Trased will grow into.

- One repo, laid out like Kario's: a Rust workspace under `crates/`, the site beside it, each service with its own Dockerfile built from the repo root.
- `trased-api` starts with one public route, `POST /v1/waitlist`. Sessions, the browser pool and the MCP server join this crate and its neighbours (`browserd`, `trased-cdp`) later.
- The site is static and calls `api.trased.dev` from the browser, so the API allows any origin.
- A signup is stored once per address (case-insensitive). A repeat gets the same answer as a first signup, so the form can't be used to check who has joined.
- The confirmation email is sent after the row is saved and never fails the request. With no `RESEND_API_KEY` the API still takes signups.
- Tables are created on boot in `src/db/store.rs`, as in Kario.
