# Reader benchmark

How much an agent has to read to see and work a web page, and whether it can, for the browser tools agents use today. Every reader runs on the same live pages in the same Chrome, one after another, three times over, and is scored on what the page held while it ran.

## Results

From the run in [`results/runs/2026-12-14T23-45-20/`](results/runs/2026-12-14T23-45-20/report.md): 20 pages, seven readers, three runs of each, Trased built from `b4e4c57`. The five pages with a consent step (bbc-news, guardian, youtube-search, shop-search, gov-uk) were run again, every reader, on `b918a3a`, after a fix to how the driver accepts consent; the report says so.

- **Tokens per task.** On the tasks both finished, Trased used 97% fewer tokens than Playwright MCP (15 tasks), DevTools MCP (16) and agent-browser (12), 96% fewer than agent-browser with `snapshot -i` (9) and 94% fewer than Playwright MCP tuned (15).
- **First look.** Median 419 tokens; the other readers 3,960 to 9,570.
- **Whole page.** Median 2,492 tokens to see all of a page; the other readers 3,960 to 9,570.
- **Tasks finished.** Trased 19 of 20 (55 of 60 runs). DevTools MCP 16, Playwright MCP 15 with either setting, agent-browser 13, agent-browser with `snapshot -i` 9. The one task another reader finished and Trased did not is guardian (agent-browser, two runs of three).
- **Tool definitions.** Trased's 16 browser tools take 1,792 tokens; Playwright MCP's 25 take 4,700 and DevTools MCP's 37 take 7,849.

Each run's folder holds every reader's calls and replies, so every figure can be checked against what was returned.

## What is measured

For each page, each reader is scored four ways.

- **First look.** Tokens from opening the page to seeing it: the reply to the open call, plus a look if that reply does not show the page.
- **Whole page.** Tokens to see all of the page: the first look, then every scroll until the reader says the page has ended. For a reader that returns the whole page at once, this is its first look.
- **Coverage.** Of the facts and controls on the page, how many the reader showed without clicking anything. A reader that can scroll keeps scrolling until it says the page has ended.
- **A ten-step task.** Read something on screen, read something below the fold, click through, search, check a state, go back. A small driver works it the way an agent would: it acts on what it has seen, and when the thing it needs isn't there it uses the reader's own find (with the words it is looking for) if it has one, looks again, reads the page for a reading step, then scrolls down and back up. It clicks the control named exactly as the step says, wherever that shows; only when no view names it exactly does it take the latest control whose name holds the words. Every reader gets the same driver. A task succeeds when every step worked and the browser ends on the expected URL. Tokens are counted over every call the task made.

Tokens are counted with `o200k_base` (js-tiktoken) on the text each tool returns. The tool definitions an agent is sent once per conversation are counted separately (`run.json`, and the per-reader table).

### Readers

| Id | What | Version |
| --- | --- | --- |
| `trased` | Trased's reader through its MCP tools (`trased-reader`, built from `crates/trased-api`: the same code as the hosted service) | this repository |
| `trased-before` | The same, built from the commit before this benchmark: the reader as it was | `TRASED_BEFORE` |
| `playwright` | Playwright MCP with its defaults | @playwright/mcp 0.0.87 |
| `playwright-tuned` | Playwright MCP with `--snapshot-mode none`, using `browser_find` | @playwright/mcp 0.0.87 |
| `agent-browser-i` | agent-browser's CLI, `snapshot -i` (what its skill guide tells agents to use), `read` for text | agent-browser 0.45.0 |
| `agent-browser` | agent-browser's CLI, full `snapshot` | agent-browser 0.45.0 |
| `devtools` | Chrome DevTools MCP, `take_snapshot` | chrome-devtools-mcp 1.16.0 |

Each page is run three times. A run is a reference capture, then each reader in turn, one at a time, then a second reference capture. The readers' order turns by one each run, so the first reader to reach a site changes. Figures are the median of the three runs, with the lowest and highest beside them; a reader finishes a task when it finishes in at least two of the three runs.

Each reader gets its own fresh Chrome per page and per measure (system Google Chrome, the flags Trased's browser containers use, a new profile), and connects to it over CDP. Chrome runs headed, each on a virtual display of its own (Xvfb): headless Chrome says "HeadlessChrome" in its user agent and client hints, and some sites serve it a different page. Chrome's password manager is off, as in Trased's browser containers: after a sign-in it opens a dialog over the tab that takes every click.

### Pages

Twenty pages. Eighteen are public sites, chosen to cover what agents meet: news front pages, a repository, an encyclopedia article, a long essay, a large data table, documentation, search results, a shop, a government site with a consent banner, a web-components app, and two sign-in flows on sites built for testing (saucedemo.com, the-internet.herokuapp.com, books.toscrape.com). Two cases no public site offers safely are served locally from `fixtures/`: a payment form in a frame from another origin, and a page built from closed shadow roots.

| Id | URL | Cases |
| --- | --- | --- |
| hacker-news | https://news.ycombinator.com/ | list, below-fold, nameless-controls |
| bbc-news | https://www.bbc.co.uk/news | news, consent, below-fold |
| guardian | https://www.theguardian.com/uk | news, consent, cross-origin-frame, below-fold |
| github-repo | https://github.com/microsoft/playwright-mcp | code-host, rows, below-fold |
| wikipedia-article | https://en.wikipedia.org/wiki/Alan_Turing | article, search, below-fold |
| books-to-scrape | https://books.toscrape.com/ | shop-listing, below-fold, sandbox |
| saucedemo-sign-in | https://www.saucedemo.com/ | sign-in, password, sandbox |
| python-docs | https://docs.python.org/3/library/json.html | docs, search, below-fold |
| youtube-search | https://www.youtube.com/results?search_query=lofi+beats | search-results, heavy-app, below-fold |
| duckduckgo-search | https://html.duckduckgo.com/html/?q=rust+async+runtime | search-results, below-fold |
| long-article | https://paulgraham.com/greatwork.html | article, below-fold, long |
| data-table | https://en.wikipedia.org/wiki/List_of_countries_and_dependencies_by_population | table, hundreds-of-rows, below-fold |
| shop-search | https://www.ikea.com/gb/en/search/?q=desk | shop-listing, consent, below-fold |
| gov-uk | https://www.gov.uk/ | consent, search, below-fold |
| mdn-docs | https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/details | docs, shadow-dom, below-fold |
| chromestatus | https://chromestatus.com/features | app, shadow-dom, below-fold |
| form-state | https://the-internet.herokuapp.com/checkboxes | form-state, sandbox |
| sign-in-errors | https://the-internet.herokuapp.com/login | sign-in, password, sandbox |
| cross-origin-frame | fixtures/checkout.html | cross-origin-frame, fixture |
| closed-shadow-dom | fixtures/parcel.html | shadow-dom, closed-shadow-dom, fixture |

Each page lists the facts and controls a reference reading finds on it (`extract`) and its ten-step task (`task`).

### What the page held

In each run, before the readers start and again after they finish, a reference capture loads the page with Playwright and reads the facts and controls straight from the DOM, recording the network traffic to a HAR file. Coverage is scored only against facts and controls both captures agree on, so a story that dropped off a front page mid-run counts against no one. Task values (the section to open, the fact to find below the fold) come from the first capture. Each reader's file records the page Chrome was served (its URL and title), so a block page or an empty one shows.

## Running it

Needs Linux, Node 22+, Google Chrome, Xvfb and a Rust toolchain.

```bash
cargo build --release -p trased-api --bin trased-reader
cd bench/reader
npm ci
node run.mjs                                    # every page, every reader, three runs
node run.mjs --pages hacker-news,gov-uk --readers trased,playwright --runs 1
node report.mjs                                 # tables for the latest run
```

Results go to `results/runs/<time>/`: per page and run, `<page>/run-<n>/truth.json` (both captures, what they agree on, and the readers' order) and one file per reader with every call it made and the text it returned. `run.json` records the commit the readers were built from. `report.md` is written next to them. HAR recordings go to `results/recordings/<time>/`, which is not committed: they hold whole pages and run to hundreds of megabytes. They are published with each release of results.

`TRASED_READER` points the benchmark at another build of the reader, `TRASED_BEFORE` at the build `trased-before` runs (default `target/baseline/trased-reader`), and `BENCH_CHROME` at another Chrome.

## Reading the numbers

- Live pages change between loads. The two reference captures in each run bound what changed, the HAR files show what each load received, and three runs in turning order show how much a figure moves.
- The task driver is a script that works every task the same way for each reader. It measures what a task costs with each reader and whether the reader gives an agent what it needs. Full agent runs with a model are a separate measure.
- Text is matched loosely: case, quotes, dashes and spacing are ignored, and text a page splits across elements is joined. A fact counts as shown if its words appear in order.
- Token counts are `o200k_base`. Other tokenizers count differently, by about the same factor for every reader.
- Each reader runs with its own defaults or documented settings.
