# The launcher: a browser container per session

Without it, Trased has a fixed set of browser containers (`TRASED_BROWSER_SLOTS`), and
sessions beyond that number are told no browser is free. With it, `trased-launcher` starts
a fresh `trased-browser` container when a session needs one and removes it when the session
ends. It keeps a few ready so a session rarely waits, and it can have a maximum.

Each container is the same image the fixed browsers run, one session per container as before:
browserd, one Chrome, its own token.

## How it works

- `trased-api` asks the launcher for a browser (`POST /acquire`) when a session opens. The
  launcher hands over a ready container from its warm pool, starting its Chrome first, and
  answers `{id, url, token, cdp_path}`. With none ready it starts one for the caller. At the
  maximum, with nothing starting, it answers 503 and the API gives the usual "No browser is
  free right now" answer.
- Every call the API makes to that browser (its DevTools socket, the direct connection,
  picking a session up after a restart) uses that browser's own token.
- When the session closes the API calls `POST /release {id}` and the container is removed.
- The launcher refills the warm pool in the background to `LAUNCHER_MIN_IDLE` ready browsers.
- Every 5 seconds it checks each browser. A container whose browser was let go (nobody
  connected to it for `LAUNCHER_ORPHAN_SECONDS`, as the fixed browsers already do) or that
  stopped answering is removed. A ready, unused container running an older image is replaced.

Who has which browser is never only in the launcher's memory. Docker labels mark the launcher's
containers (`trased.launcher=1`, `trased.launcher.pool`, `trased.lease=<id>`), and a browser
counts as in use while its own daemon says its Chrome is leased. A launcher that restarts lists
its containers and takes them over: leased ones stay their session's, ready ones rejoin the
warm pool, and broken ones are removed. Handing out a browser leases it with
`?only_if_free=1`, which browserd refuses (409) if anyone has it, so two launchers alive at once
during a deploy can't both hand out one browser.

`live_sessions` gains a `launcher_id` column (added on start, nothing removed). After an API
restart the API asks the launcher for that id (`GET /browsers/{id}`) and gets the address and
token back, so no browser token is ever stored in the database.

## Every container is started the same way

None of this comes from the caller; it is fixed in the launcher (`crates/trased-launcher/src/docker.rs`):

| Setting | Value |
| --- | --- |
| Image | `LAUNCHER_IMAGE` |
| User | `1001:1001` |
| seccomp | Chrome's profile, `docker/trased-browser/chrome-seccomp.json`, built into the launcher |
| Privileges | `no-new-privileges`, every capability dropped, none added, never privileged |
| Root filesystem | read-only, with `/tmp` as a tmpfs (Chrome's profile lives there and goes with the container) |
| Limits | `LAUNCHER_MEMORY_MB` (no swap beyond it), `LAUNCHER_CPUS`, `LAUNCHER_PIDS_LIMIT`, `/dev/shm` of `LAUNCHER_SHM_MB` |
| Network | `LAUNCHER_NETWORK` only; no port published on the host |
| Token | a new random 64-character `BROWSERD_TOKEN` per container, never logged |
| Restart policy | none: a container that dies is replaced, not restarted |
| Egress | browserd's guard, always on: pages reach public addresses only, other browsers included |

## Settings

### trased-launcher

| Variable | Default | What it is |
| --- | --- | --- |
| `LAUNCHER_TOKEN` | required | What the API sends as a bearer. 32 characters or more. |
| `LAUNCHER_IMAGE` | required | The browser image: a reference (`repo:tag`), or a repository alone for the newest image of it on the host. |
| `LAUNCHER_NETWORK` | required | The Docker network `trased-api` is on. |
| `DOCKER_HOST` | local socket | The socket proxy, `tcp://docker-proxy:2375`. |
| `LAUNCHER_MIN_IDLE` | 2 | Ready, unused browsers to keep. |
| `LAUNCHER_MAX` | empty, no cap | The most browser containers at once, in use, ready or starting. |
| `LAUNCHER_MEMORY_MB` | 2048 | Memory limit per browser container. |
| `LAUNCHER_CPUS` | 1.0 | CPU limit per browser container. |
| `LAUNCHER_PIDS_LIMIT` | 2048 | Processes and threads per browser container. |
| `LAUNCHER_SHM_MB` | 1024 | `/dev/shm` per browser container. |
| `LAUNCHER_START_TIMEOUT_SECONDS` | 60 | How long a new container gets to have its browser ready. |
| `LAUNCHER_ORPHAN_SECONDS` | 900 | How long a browser nobody is connected to is kept (an API restart reconnects well inside this). |
| `LAUNCHER_PORT` | 7500 | |
| `LAUNCHER_POOL` | `main` | Names this launcher's containers. Only change it to run a second, separate launcher on one host. |
| `LAUNCHER_ADDRESS` | `name` | How the API reaches a browser: by container name on the network. `ip` is for the test suite. |
| `LAUNCHER_EGRESS_ALLOW` | empty | Private `host:port` pairs the browsers' guard lets through. Tests only; leave empty in production. |
| `LAUNCHER_SECCOMP_FILE` | built in | Another seccomp profile. Leave unset. |

### trased-api

| Variable | What it is |
| --- | --- |
| `TRASED_LAUNCHER_URL` | `http://trased-launcher:7500` (the alias the compose file gives the launcher). Set: launcher mode. Unset or empty: the fixed list in `TRASED_BROWSER_SLOTS`, exactly as before. |
| `TRASED_LAUNCHER_TOKEN` | The launcher's `LAUNCHER_TOKEN`. |

The admin overview and System page show the launcher's counts (in use, ready, starting, the
maximum) in launcher mode.

## Coolify setup (to apply only once agreed)

Nothing below has been applied.

1. **Browser image.** The launcher starts containers from an image already on the server; it
   can't pull or build one (the proxy forbids it). Keep one existing browser app (for example
   `trased-browser-1`) building from `docker/trased-browser/Dockerfile` as it does now: every
   deploy of it leaves a new image on the server. On the server, `docker images` shows that
   image's repository name (Coolify names it after the app). Set `LAUNCHER_IMAGE` to that
   repository name alone: the launcher then uses the newest image of it, and replaces ready
   containers on an older image by itself. The browser image must include this branch's
   browserd (`?only_if_free=1`).
2. **Network.** Find the network trased-api is on:
   `docker inspect <trased-api container> --format '{{json .NetworkSettings.Networks}}'`.
   Set `LAUNCHER_NETWORK` to it. The launcher and every browser join it; nothing is published.
3. **New resource: the launcher and its socket proxy**, as one Docker Compose resource from this
   repository, compose file `docker/trased-launcher/launcher.compose.yml`, branch `main` once
   merged. Environment to set on it:
   - The proxy runs as root (root owns the socket) with every capability dropped, no new privileges and a read-only filesystem.
   - `LAUNCHER_TOKEN`: new, 32+ random characters (`openssl rand -hex 32`).
   - `LAUNCHER_IMAGE`, `LAUNCHER_NETWORK`: from steps 1 and 2.
   - `LAUNCHER_MIN_IDLE`, `LAUNCHER_MAX`, `LAUNCHER_MEMORY_MB`, `LAUNCHER_CPUS`: see "Sizing".
   - No domain, no published port. Health check: the image's own (`/health`).
   - Watch paths: `crates/trased-launcher/**`, `docker/trased-launcher/**`, `docker/trased-browser/chrome-seccomp.json`.
4. **The socket proxy** (in the same compose file): `wollomatic/socket-proxy:1.13.1`, with the
   socket mounted read-only, on a network only the launcher shares, answering only the launcher.
   Its allow-list, as regular expressions over the Docker API path:
   - GET: `_ping`, `version`, `containers/json`, `containers/<id or name>/json`, `images/json`, `images/<name>/json`
   - HEAD: `_ping`
   - POST: `containers/create`, `containers/trased-browser-…-<12 hex>/start`
   - DELETE: `containers/trased-browser-…-<12 hex>`
   - bind mounts in created containers: none (`-allowbindmountfrom` names an empty path)

   So the launcher can't exec into a container, pull or build an image, touch networks or
   volumes, or remove or start any container but its own browsers.
   `tecnativa/docker-socket-proxy` was the usual choice, but it allows by API section: turning on
   container creation also allows `exec` and removing any container. The wollomatic proxy matches
   each method against a path pattern and refuses bind mounts, so the allow-list can be exactly
   the launcher's calls.
5. **Switch trased-api over:** set `TRASED_LAUNCHER_URL` and `TRASED_LAUNCHER_TOKEN` on trased-api
   and redeploy it. Sessions open on the fixed browsers at that moment can't be carried over: they
   are closed (`browser_gone`) when the new API starts, and the fixed browsers let their Chrome
   go after their orphan time. Switch at a quiet moment.
   - To switch back: remove `TRASED_LAUNCHER_URL` (or empty it) and redeploy trased-api. Launched
     sessions still open then are closed as `browser_gone`, and their containers are let go
     after `LAUNCHER_ORPHAN_SECONDS` and removed.
6. Once launcher mode has run well for a while, the browser apps other than the image builder
   can be stopped.

## Deploys

- **Redeploying the launcher** does not touch any browser. A stopping launcher leaves every
  container running; the new one takes them all over. Sessions keep working throughout; only
  new sessions wait for the new launcher to answer. Two launchers alive at once can't hand out
  one browser twice.
- **Redeploying the browser image** changes only containers started afterwards. Busy browsers
  keep their image until their session ends; ready ones on the old image are replaced.
- **Redeploying trased-api** is as before: sessions are picked up on the same browsers.

## Sizing

`e2e/capacity.py` measures, on whatever machine runs it, how long a session takes to open
cold and warm and what a container uses idle and with a page open. Run it on the server, or
take its numbers from the workspace as a lower bound for a heavier real page.

- `LAUNCHER_MIN_IDLE`: how many sessions may open within a few seconds of each other without
  waiting for a cold start. Each ready browser costs its idle memory.
- `LAUNCHER_MAX`: about (memory the server can spare for browsers) / (memory per busy browser,
  with room for heavy pages), and no more than the CPUs can drive. Plan limits per account are
  unchanged; the maximum is for the server as a whole.

## Testing

    E2E_LAUNCHER=1 python3 e2e/run.py              every area, with browsers from the launcher
    python3 e2e/run.py launcher                     the launcher's own checks
    python3 e2e/capacity.py 10                      the sizing numbers on this machine
