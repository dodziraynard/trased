# End-to-end suite

These tests run the real thing: the API built from this checkout, a real Postgres database,
the browser container built from this checkout, and Chrome driving the real website. Each
check is named for what a user would lose if it failed.

## Run it

Everything:

    python3 e2e/run.py

One area, or several:

    python3 e2e/run.py vault
    python3 e2e/run.py handoff_page dashboard

`python3 e2e/run.py --list` prints the areas. `make e2e` runs everything.

A run prints one line per area and, at the end, the totals and the name of every check that
failed with a short reason. It exits with 0 when everything passed and 1 otherwise. The full
output of each area is kept in `/tmp/trased-e2e/logs/<area>.log`, and screenshots of the pages
people use are in `/tmp/trased-e2e/shots/`. Set `E2E_WORK` to keep them somewhere else.

The whole suite takes about eight minutes. `survival` is three of them, because it waits for
real time to pass; every other area takes about a minute or less.

## What you need

- Docker, with the daemon running or startable by you. The suite starts `dockerd` if it is
  down and leaves it running.
- Postgres. The suite uses a server at `127.0.0.1:5544` as user `postgres`, and starts the
  one in `/tmp/pg` if nothing is listening. Point it at another with `E2E_PGHOST`,
  `E2E_PGPORT` and `E2E_PGUSER`. It creates databases named `trased_e2e_*` and drops them.
- Rust, to build `trased-api` and `browserd`.
- Node 22 and pnpm, to build the website, and npm for the small test host in `e2e/host`.
- Python 3.11 or later with the pinned packages, and Chrome for Playwright:

      pip install -r e2e/requirements.txt
      python3 -m playwright install chromium

### The browser image

Sessions run in the browser container, so the suite needs an image built from the checkout
under test. `run.py` builds it as its first step and tags it `trased-browser:e2e-<hash>`,
where the hash covers `crates/browserd`, `crates/trased-cdp`, `docker/trased-browser` and
`Cargo.lock`. An image with that tag is reused.

A full build pulls base images from Docker Hub. Where that is slow or rate-limited, set
`E2E_BROWSER_BASE` to any browser image you already have: the suite then copies this
checkout's `browserd` over the one in that image, which takes seconds.

    E2E_BROWSER_BASE=trased-browser:local python3 e2e/run.py

`E2E_BROWSER_IMAGE` names an image to use as it is, with no build.

## What it covers

| Area | What a user relies on |
| --- | --- |
| `usage` | Browser time is counted for the time a browser was really in use. |
| `encryption` | Saved profiles are unreadable in a copy of the database, a wrong or missing key never opens or overwrites one, and the browser's daemon refuses callers without its token. |
| `vault` | An agent signs in with a saved login and never sees the password: in page text, markdown, screenshots, snapshots, logs or the database. |
| `vault_access` | The owner decides which agent may use which login, and one account never sees another's. |
| `handoff_api` | An agent hands its browser to its person. Who may open the link, what the agent is kept out of, and every way it ends. |
| `handoff_page` | The page a person opens from that link, on a phone and on a desktop. |
| `handoff_view` | The same hand-off shown inside a chat app that supports MCP Apps, and the one-time pass that lets it in. |
| `dashboard` | Signing in, keys, sessions, profiles, the vault's page, billing, admin pages, and the same on a phone. |
| `connect` | A new person connects an app by signing in on the connector's page: the emailed link, the approval page, the key the app is given, and every refusal on the way. |
| `direct` | Code written for Playwright, Puppeteer or Stagehand drives a session's browser over its `cdp_url`: who may connect, the session's own calls alongside it, the vault left out once it has, private and local addresses still out of reach whatever the code sends, and the connection ending with the session and coming back after a restart. |
| `survival` | Open sessions, hand-offs, profiles and hidden passwords live through a restart or a crash of the server. |

## How it is put together

    e2e/run.py            runs the areas one after another and adds up the results
    e2e/areas/<area>.py   one script per area; each can also be run by itself
    e2e/lib/trased.py     everything shared
    e2e/lib/site.py       the practice site the browser visits
    e2e/host/             a stand-in chat app that mounts the in-chat view

Each area starts what it needs and takes it down again: its own database, its own API
process, its own browser containers, its own practice site. No area reads anything another
left behind. Ports are chosen when the run starts and checked to be free.

`e2e/lib/trased.py` holds:

- `ensure_services`, `build`, `browser_image`, `container`: the services and the builds.
- `Api`: one run of the server, with `signin`, `user_key`, `cli_key`, `http`, `mcp`, `tool`,
  `restart`, `term` (a polite stop) and `kill` (a crash).
- `S`: a browser session, with `look`, `text`, `click`, `type`, `login`, `shot` and the rest.
- `Site`: the practice site. `View`: the person's side of a hand-off.
- `serve_site`, `chat_host`: the website and the stand-in chat app.
- `guard`: every Chrome context a test opens must go through it. It stops any request to the
  analytics hosts, and the run fails if a page tried to make one.
- `secret_in` and `Api.leaks`: the strict search for a secret in everything the server sent
  back. It looks for the secret as written, percent-encoded, as HTML entities, with markdown
  escapes and inside JSON.
- `check`, `until`, `finish`.

## Adding a check

Find the area it belongs to and add one line:

    check("what the user would lose, in plain words", condition, detail_shown_on_failure)

Name it for the user. "The agent is kept out while its person has the browser" is a name.
"look returns 409" is the mechanism and belongs in the condition.

For a new area, copy the top of a small one such as `e2e/areas/usage.py`, end it with
`finish()`, and add its name to `AREAS` in `e2e/run.py`.

## What must stay out

A check earns its place when it fails because something a user relies on broke. A check that
fails because the product grew, or because a sentence was reworded, costs time and protects
nothing. Leave these out:

- How many tools there are, or the exact list of them. Check that the tool you use is there.
- How many of anything the product may add more of: sections, plans, fields, dependencies.
- Exact pixel sizes. Check that a thing fits the screen, or fills it, relative to the screen.
- Whole sentences of copy, in pages or in replies to an agent. Check that a refusal was a
  refusal, that two different endings say two different things, or that the reply carries
  the id or link the agent needs.
- The length or format of an id or a token, beyond what makes it safe.
- Exact shapes of JSON where one field is the point. Check that field.
- Timings, except where waiting is the behaviour under test.

Prefer what can be seen to have happened: the site received the password, the agent could
not read it, the other account got nothing, the session still answers after a restart.

## For the reader rewrite (PR #1)

That branch changes how a page's controls are written in page text. Today a control is
`[12] textbox "Email"` and its value follows as `value="..."`. On the branch the id and the
name share one pair of brackets, as in `[12 Email]`, and a value follows as `= "..."`. Every
test reads controls through four names near the middle of `e2e/lib/trased.py`:

- `CONTROL`, the pattern for one control, used by `controls` and `control_id`
- `values`, which reads what each field shows
- `MASK`, what a field shows in place of a password
- `HIDDEN`, what page text shows in place of hidden words

Change those four and no area needs to know the format changed. The branch also adds tools
and removes none that the suite calls (`handoff`, `handoff_wait`, `handoff_view`, `look`,
`close`), so nothing here names a tool it will not find.

Browser containers run with the guard that production runs with: pages reach public addresses and the practice site, and nothing else on this machine. `container(allow=[...])` lets more `host:port` pairs through for a test that needs them. Set `E2E_DB_PREFIX` (and `E2E_WORK`) when two checkouts run the suite at once on one Postgres.
