# Handoff: make the page reader the best there is, and prove it

Written 13 December 2026 for whoever picks this up with a terminal on the server.
It covers the goal, the numbers to hit, how to measure them, what is wrong with the
reader today, and where everything lives.

## Repositories

- **Trased** (this repo, private): https://github.com/dodziraynard/trased. Default branch `main`.
- **Kario** (the first customer; its screenshot and page-reading tools call Trased): https://github.com/karioai/kario
- Live: https://trased.dev (site), https://api.trased.dev (API), https://api.trased.dev/mcp (MCP), https://trased.dev/docs/api (reference)

The readers to benchmark against:

- Playwright MCP: https://github.com/microsoft/playwright-mcp
- agent-browser: https://github.com/vercel-labs/agent-browser
- Stagehand: https://github.com/browserbase/stagehand
- browser-use: https://github.com/browser-use/browser-use
- Chrome DevTools MCP: https://github.com/ChromeDevTools/chrome-devtools-mcp
- WebClaw: https://github.com/kuroko1t/webclaw

## The goal

Trased's reader is the part that turns a live page into short text an agent can act on
(`look`). The plan is to make it measurably the best, publish it as open source with a
reproducible benchmark, and launch it on Hacker News. The hosted service is the paid
version of the same thing.

Open-sourcing the reader is proposed, not decided. Raynard makes that call. Build as if
it will be extracted: keep the reader free of anything specific to the hosted service.

## The targets

Measured over the benchmark described below. All of them, not a subset.

| Measure | Target |
| --- | --- |
| Tokens for a 10-step task, against Playwright MCP (default settings) | 98% fewer |
| Same, against agent-browser (`snapshot -i`) | at least 50% fewer |
| Task success | equal to or above the best competitor on every task |
| Blind-spot tasks: cross-origin frames, shadow DOM, content below the fold | all pass |
| First look at a page, median | 400 tokens or under |
| Each later step, median | 100 tokens or under |
| Tool definitions (the MCP `tools/list` payload) | under 1,500 tokens |

The headline these would earn: "an open-source browser for agents: 98% fewer tokens than
Playwright MCP, half of agent-browser's, and it passes the tasks both fail."

These are targets, not results. Nothing here has been measured like for like. If the
measured numbers come out lower, the launch uses the measured numbers. A claim that does
not reproduce would sink the post.

Why these numbers: the two closest front-page posts each led with "98% fewer tokens"
(Semble, 445 points; a context-saving MCP server, 570 points). "Fewer tokens than
Playwright MCP" alone is taken: agent-browser's users already report about 93%. The news
has to be beating agent-browser while passing tasks the others fail.

## The benchmark to build first

Nothing gets optimised until this exists, because every later change is judged by it.

**Readers compared**

- Trased `look` (this repo)
- Playwright MCP, default settings, and again tuned (`--snapshot-mode none`, depth limits)
- agent-browser (`snapshot -i`, and full `snapshot`)
- Stagehand v4 and Chrome DevTools MCP if time allows

**Pages: real, live sites.** Not hand-written fixtures. Raynard was explicit about this.
Around 20, covering: a news front page with a consent banner (BBC, the Guardian), Hacker
News, a GitHub repository, a Wikipedia article, a shop listing, a docs site, YouTube, a
search-results page, a long article, a data table with hundreds of rows. Hand-built pages
only where no public site offers the case safely; for sign-in flows use public demo
sites such as saucedemo.com and books.toscrape.com.

**Making live pages repeatable**

- Point every reader at the same URL within the same minute.
- Record the page's network traffic on each run (HAR or a web archive) so a run can be
  replayed exactly. Published numbers come from live runs; the recording is what lets
  anyone reproduce them.
- Score against what the page contained at that moment, taken from the recording, not
  against answers written in advance. "What is the top story" has no fixed answer.

**Three scores per reader per page**

1. **Tokens** of what the reader returns. Use a real tokenizer, not characters ÷ 4.
2. **Coverage**: of the facts an agent must be able to read and the controls it must be
   able to target on that page, how many are present and usable in the output. One
   academic comparison found coverage correlates strongly with end-to-end task success
   (Spearman 0.889 on WorkArena) and is hundreds of times cheaper to measure than agent
   runs, so this is the inner-loop metric.
3. **Tokens over a 10-step task**, summing everything the reader returns across the
   steps. This is where diffs show, and it is the headline number.

Then a smaller set of full agent runs (same model, same prompt, only the browser tool
changes, several runs each) for the success-rate column.

**Where it runs.** On the server, so all readers see the web from the same place. A
container for the benchmark was proposed to Raynard and not yet approved: ask before
creating anything in Coolify or on the host.

**Publish** the task list, the scripts and the recordings alongside the results.

## What is wrong with the reader today

Found by reading Hacker News and a GitHub repository through the live service on
13 December. Most serious first.

1. **No way to scroll.** `look` returns one screen. There is no scroll action in the
   REST API or the MCP tools, and no marker that more exists below. Story 24 onward on
   Hacker News cannot be reached except by `read` (whole page as markdown, no ids). The
   reader even prints "… more on this page than fits; scroll or narrow down" at 600
   lines, with no scroll to offer. This is a correctness hole, not a size problem.
2. **No diffs.** Every `look`, and every `click` and `navigate`, returns the full screen
   again. Old screens pile up in the agent's context. Playwright MCP has an incremental
   mode and agent-browser has `--delta`.
3. **Rows are not kept together.** One Hacker News story is seven separate lines. A
   GitHub file row is split across lines with nothing tying file, commit message and
   date together. Compressing a row to one line is where WebClaw got its 79% saving on
   Hacker News.
4. **Fragment noise.** GitHub commit messages come out as three links each, including a
   link whose entire name is `)`.
5. **Nameless controls.** Hacker News upvote arrows print as `link ""`. An agent cannot
   tell what they do. Fall back to title, aria-label, a nearby label, or the link's
   destination.
6. **No link destinations**, even on request.
7. **No narrowing.** No search within the page, no controls-only mode, no subtree.
8. **Wasteful ids.** Ids are the browser's node ids and run to four digits. Short
   sequential ids cost fewer tokens. They must stay valid for the actions that follow.
9. **A likely bug.** Story 19 on Hacker News came out without its "points" text, and its
   age link had an out-of-sequence id. Probably the rule that drops text repeated by a
   neighbouring node.
10. **Stacked paragraphs are over-joined.** Separate paragraphs can come out as one line
    (seen on example.com). Known for a while, not fixed.

What already works and should not regress: cross-origin frames (read through their own
CDP sessions), same-site frames, values and states (focused, disabled, expanded,
checked, selected), ids on controls only, passwords and one-time codes masked, cookie
banners accepted before reading, a click refused with a reason when something covers the
target.

A sample of today's output, for reference:

```
[149] link "Hacker News"
[151] link "new"
  cell "1."
[17] link ""
[187] link "Disappearing White Christmas"
[191] link "adriankrebs.ch"
  text "118 points by"
[201] link "hubraumhugo"
[205] link "3 hours ago"
[209] link "65 comments"
```

## What the other readers do

| Reader | Representation | Reported size | Worth copying |
| --- | --- | --- | --- |
| Playwright MCP | Whole-page accessibility tree, a ref on every node | Wikipedia 16,044 tokens, GitHub 19,409, Hacker News 14,547 | Incremental snapshots; depth and subtree targeting; a find tool |
| agent-browser (Vercel Labs) | Accessibility tree with `@e1` refs | 200–400 tokens per interactive snapshot; 1,364 tokens for a six-step test against 7,779 | `-i` interactive only, `-c` compact, `-d` depth, `-s` selector scope, `--delta`, `-u` link URLs |
| WebClaw | Same tree, tighter format | 51–79% smaller than Playwright on those three pages | Refs on interactive elements only; one line per table row |
| Stagehand v4 | Pruned DOM merged with the accessibility tree | Median 6.9k input tokens per call against 12.9k–14.1k for Playwright MCP | Highest read and act accuracy in one six-way test |
| browser-use | Indexed interactive DOM | Not measured | Its known failures: drops single-character text, does not mark the selected option |

Treat every figure in that table as a claim to verify. They come from blog posts and
vendors' own write-ups, each on different pages with different methods.

Findings that should shape the design:

- Size and accuracy are separate. In a six-way test, accuracy did not follow token count.
- The cost that hurts is accumulation across steps, more than the size of one snapshot.
- Blind spots others have: cross-origin frames, closed shadow DOM, form state, anything
  below the fold when using screenshots.
- Playwright MCP's tool definitions cost about 13.7k tokens before any work starts.
  Trased has nine tools. Keep the list short.

Sources:

- https://playwright.dev/mcp/snapshots
- https://itnext.io/why-does-playwright-mcp-use-so-many-tokens-da56b6dbd2db
- https://dev.to/kuroko1t/how-accessibility-tree-formatting-affects-token-cost-in-browser-mcps-n2a
- https://python.plainenglish.io/6-ways-to-translate-a-web-page-into-llm-context-using-python-545228458f9c
- https://arxiv.org/abs/2605.29397 (observation reduction; coverage as a proxy)
- https://arxiv.org/abs/2510.03204 (FocusAgent)
- https://arxiv.org/abs/2508.04412 (D2Snap)

## Suggested order of work

1. Benchmark harness, with today's reader as the first data point.
2. Scrolling, with a "more above / more below" marker. Without it the coverage score
   fails on any long page.
3. Diffs: after an action, return what changed.
4. Rows on one line; fix fragment links and nameless controls.
5. Short stable ids.
6. Narrowing: controls only, find, subtree, optional link URLs.
7. Rerun everything, then the full agent runs.

## Where things live

- `crates/trased-api/src/browser/page.rs`: the reader. `look` (line ~390) builds the
  text; `read_tree` walks Chrome's accessibility tree in reading order for the page and
  each frame; `frames` finds same-site and cross-site frames; `settle` waits for the
  page to stop changing; `click`, `type_text`, `press` are the actions; `markdown` is
  the whole-page reader behind `read` and `/v1/capture`. `MAX_LINES` is 600 and
  `MAX_NAME` 80.
- `crates/trased-api/src/browser/session.rs`: a session, its frames, the element ids
  handed out for frame controls (ids from 10,000,000 up), open and close.
- `crates/trased-api/src/browser/profile.rs`: saved profiles (cookies and local storage).
- `crates/trased-api/src/server/handlers/sessions.rs`: the REST handlers.
- `crates/trased-api/src/server/mcp/tools.rs`: the MCP tools and their descriptions.
- `crates/trased-cdp`: the Chrome DevTools Protocol client.
- `crates/browserd`, `docker/trased-browser/`: the browser container. It runs a pinned
  Chrome for Testing with the sandbox on, which needs
  `docker/trased-browser/chrome-seccomp.json`. Never use `--no-sandbox`.
- `trased-web/app/lib/openapi.ts`: the public API document. `/docs/api` is rendered from
  it, so a new parameter or endpoint goes here too.
- `trased-web/app/lib/docs-mcp.md`: the MCP guide.
- `trased-web/app/lib/landing-pages.ts`: search landing pages. Their answers state what
  the product does; update them when that changes.

**Running it locally**

```bash
# A browser container
docker build -f docker/trased-browser/Dockerfile -t trased-browser:local .
docker run -d --name tb1 \
  --security-opt seccomp=docker/trased-browser/chrome-seccomp.json \
  --security-opt no-new-privileges --cap-drop ALL --shm-size 1g \
  -p 127.0.0.1:7400:7400 trased-browser:local

# The API, against a Postgres you provide
DATABASE_URL=postgres://… TRASED_PORT=2031 \
TRASED_BROWSER_SLOTS=headless:http://127.0.0.1:7400 \
cargo run --bin trased-api

# A key with no account and no plan limits
cargo run --bin trased-api -- keys create bench
```

`TRASED_ALLOW_PRIVATE=on` lets sessions open local addresses, for testing only.
`cargo test -p trased-api` runs the unit tests (19 today). The end-to-end scripts used
so far were written in a scratch workspace and are not in this repository; the ones
worth recreating are the REST flow, the MCP and OAuth flow, frames and cookie banners,
and saved profiles.

**Production**

Coolify project "Trased" on the server `harry`: `trased-api`, `trased-web`, three
`trased-browser-N` containers and a Postgres. Every app deploys from `main` on push.
A deploy of `trased-api` restarts it and closes open sessions. `trased-smoke`, inside
the API image, runs a server-side check and creates and revokes its own key.

## Known state outside the reader

So nobody is surprised:

- Saved profiles store cookies unencrypted, and the privacy policy still says nothing
  from a session is kept. Deferred by Raynard, not forgotten.
- `browserd` has no authentication, and pages can reach other containers by redirect
  until the browsers are on a separate network.
- The checkout carries per-session branding and "shared account" tagging from when it
  ran on Kario's Stripe account. Billing is now on Trased's own account; that code is
  unnecessary but harmless.
- A completed payment has not been tested end to end.
- Cookie-banner wording is matched in English only.

## Raynard's standing rules

- Commits under `Raynard Dodzi Helegah <dodzireynard@gmail.com>`, with no AI
  attribution and no co-author lines. Same in the Kario repository.
- Do what is asked and no more.
- Never attach a domain, route or new piece of infrastructure without saying so first
  and getting agreement.
- Never raise where the server is hosted, and never limit plans or capacity on the
  grounds of resources.
- Use a maintained library before writing something by hand.
- No blind waits: poll for the state you need.
- Session tokens only, no JWTs. Internal routes follow Kario's convention (`/api/…`).
- The repository is a monorepo structured like Kario's.
- Research before proposing. Take on competitors directly.
- Selling copy: no "X, not Y" constructions, no limitation language, outcomes first.
- Product email is `founders@trased.dev` everywhere.
- Never enter or handle live secrets (API keys, OAuth client secrets, Stripe keys). He
  sets those himself in Coolify.
