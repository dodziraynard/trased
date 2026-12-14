# Sessions that outlive the server

**Read this before the first deploy.** This change touches `browserd`, so the first deploy
rebuilds the browser containers, and that ends every open session once. The API running
today has also written nothing down about its sessions, so they would end on this first
deploy in any case. Pick a quiet moment for it. Every deploy after that one leaves open
sessions running.

## What it does

When `trased-api` restarts (a deploy or a crash), open browser sessions carry on under the
same session ids. The browser keeps running in its container while the API is away, and the
next API run picks the session up where it was: same page, same cookies, same typed text.

## How it works

1. Every open session has a row in `live_sessions`: which key owns it, which browser
   container it is on, which page in that browser, its settings, its profile, and when it
   was last used. The row is written when the session opens, kept current as it changes,
   and deleted when the session closes.
2. Each API run has a random id and writes a heartbeat to `api_instances` every 2 seconds.
   A session row names the run driving it (`driver`).
3. A run takes a session only when it has no driver, or its driver's heartbeat is more than
   8 seconds old. That one rule covers a clean stop, a crash, and two runs alive at once:
   exactly one run drives a session at a time.
4. Taking a session means: connect to its browser, attach to the same page, set the page up
   again (viewport, blocking, the profile's storage script), restore an open hand-off, and
   put it back in memory. If the page is gone, the session is closed with reason
   `browser_gone`.
5. A call for a session this run does not hold yet waits up to 25 seconds for it to be
   picked up. The agent gets its answer late; it is not told "No such session".
6. The first reply after a pick-up says so in plain words, including that ids of controls
   inside embedded frames are new.
7. On SIGTERM the run stops taking new sessions, lets calls in flight finish (15 seconds at
   most), writes each session down, clears `driver`, and exits. Browsers are left running.
8. Passwords held for a session and a profile's site storage are written only sealed with
   the vault key. Without `TRASED_VAULT_KEY`, a session that holds either is closed on
   restart with reason `server_restart`; its profile stays as last saved.
9. `browserd` keeps a browser that nobody is connected to for 15 minutes
   (`BROWSERD_ORPHAN_SECONDS`, `0` for no limit), then releases it. While nobody is
   connected it accepts message boxes the page raises, so the page cannot freeze, and
   counts them; the agent is told on the next reply.
10. Plan limits, one-session-per-profile and one-session-per-browser are enforced in the
    database, so they hold across restarts and across two runs alive at once.

## What is kept, rebuilt, dropped

| State | Across a restart |
| --- | --- |
| Session id, owner, key | Kept (`live_sessions`) |
| Browser container and page | Kept; the browser never stops |
| Page content, cookies, typed text, scroll, page scripts' state | Kept (lives in the browser) |
| Ids of controls on the main page | Kept |
| Viewport, ad blocking, cookie-banner setting | Kept as settings, applied again |
| Profile name and its site storage | Kept (sealed) |
| Passwords typed by `login` or by the person in a hand-off (so they stay hidden) | Kept (sealed) |
| Open hand-off: link, time left, who holds the page | Kept (`handoffs` table) |
| Outcome of the last hand-off | Kept |
| Session start time, usage minutes | Kept; one unbroken length |
| Idle clock | Kept, to within 15 seconds |
| Ids of controls inside embedded frames | Rebuilt; they change, and the agent is told |
| Live view connections (hand-off page, in-chat view) | Rebuilt; they reconnect by themselves |
| A `handoff_wait` in flight | Answers "waiting"; the agent calls it again |
| Extra tabs a page opened | Dropped; only the session's own page is picked up |
| "Already told" markers for hand-off and cookie-banner notes | Dropped; a note may repeat once |
| MCP sign-in codes, in-chat view passes and Google sign-in states that were mid-flow | Dropped; that step is started again |

## When things go wrong

| Case | What happens |
| --- | --- |
| API killed outright (no SIGTERM) | The next run takes its sessions once the heartbeat is 8 seconds old |
| New run starts before the old one stops | The new run waits; calls reaching it wait up to 25 seconds; it takes each session the moment the old run lets go |
| Old run stops before the new one starts | Rows have no driver; the new run takes them at start |
| Browser container removed or restarted while the API was down | Session closed as `browser_gone`; the profile is left as last saved, nothing is saved over it |
| Browser does not answer within 20 seconds at pick-up | Session closed as `browser_gone` |
| No vault key and the session holds a password or a profile | Session closed as `server_restart` |
| API stays down longer than 15 minutes | Each browser releases itself; sessions close as `browser_gone` at the next start |
| Session was half open when the API died | Its browser is released and the row removed |
| A page raised a message box while nobody was connected | Accepted by `browserd`; the agent is told |
| Hand-off open during the restart | The person's page reconnects (up to 4 tries, then a Reconnect button); the agent stays locked out until Done, Cancel or the time limit |
| Another run took a session this run still has in memory | This run drops it without closing it |

## Coolify

The design holds in either order: new container first or old container stopped first. Two
things on the Coolify side decide how smooth a deploy feels:

- The stop must be SIGTERM with at least 20 seconds before the kill (15 seconds of drain
  plus writing sessions down). With a shorter stop time, sessions still survive; calls in
  flight are cut off and the next run waits 8 seconds before taking over.
- The browser containers must not be redeployed together with the API. A browser container
  restart ends its session.

The API image has no health check. Adding one would let Coolify start the new container
before stopping the old one, which shortens the gap; it is optional.

## First deploy, step by step

1. Pick a quiet moment. Open sessions end on this deploy.
2. Confirm `TRASED_VAULT_KEY` is set on `trased-api`. Without it, sessions with a profile
   or a held password end at every restart.
3. Rebuild and redeploy the browser containers (`trased-browser-N`) so they run the new
   `browserd`. Optional: set `BROWSERD_ORPHAN_SECONDS` (default 900).
4. Deploy `trased-api`. It creates `live_sessions` and `api_instances` at start, and ends
   any session rows left open by the old run as `server_restart`.
5. Check: open a session, restart `trased-api`, call `look` with the same session id. The
   reply carries the note about the restart and the page is as it was.

From then on, deploying `trased-api` alone leaves sessions open. Deploying a browser
container ends the session on that container.
