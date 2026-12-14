# Directory listings

Where Trased's MCP server is listed, what each listing needs, and the copy to paste.
Last updated 14 December 2026.

## Status

| Directory | Status | Who |
| --- | --- | --- |
| Official MCP Registry | **Live** as `dev.trased/browser` 0.1.1 (icon and repository link added) | done |
| mcptry | **Claimed** on 14 December 2026 by a TXT record on `trased.dev`; status badge is in the public README | done |
| API Tracker | Imports the registry; nothing to submit | wait, then check |
| Glama | Imports the registry; claim the listing after it appears | Raynard, GitHub sign-in |
| PulseMCP | Submissions paused; says it will pick up registry entries | wait |
| Claude Connectors Directory | Not submitted | Raynard, paid Claude plan |
| awesome-remote-mcp-servers (jaw9c) | **Pull request open**: [#4131](https://github.com/jaw9c/awesome-remote-mcp-servers/pull/4131), 14 December 2026. The list has about 3,000 open pull requests, so expect a long wait | wait |
| Smithery | Closed to submissions: accounts shut on 31 October 2026, now a curated directory run by Arcade | nothing to do |
| mcp.so | Paid only: $69 one-time. Decided against on 14 December 2026 | none |
| MCP Market | A hosted server can only be submitted as a paid "Official listing", $69 one-time. Not submitted | Raynard decides |
| awesome-mcp-servers (punkpeye) | Does not take hosted-only servers; it points them to awesome-remote-mcp-servers. Also requires a Glama listing | none |
| cursor.directory, Cursor Marketplace | Not submitted: the cursor.directory submit address redirected to another domain that failed to load on 14 December 2026; Cursor Marketplace not yet tried | check again |
| ClawHub (OpenClaw's skill registry) | Not started: the skill is not written yet; goes in the public repository under `skills/trased/` | Raynard publishes, GitHub sign-in |

## The official registry

Published from `server.json` at the repo root. The name `dev.trased/browser` is tied to
the domain: the registry checks `https://trased.dev/.well-known/mcp-registry-auth`
(served from `trased-web/public/.well-known/`).

To publish a new version (versions are immutable, so bump `version` first, and bump it
whenever the tool list changes, because the directories that import the registry only
refresh from it):

```bash
# 1. a new key pair; the private key is only needed for this login
openssl genpkey -algorithm Ed25519 -out key.pem
PUBLIC_KEY="$(openssl pkey -in key.pem -pubout -outform DER | tail -c 32 | base64)"
echo "v=MCPv1; k=ed25519; p=${PUBLIC_KEY}" > trased-web/public/.well-known/mcp-registry-auth
# 2. commit, push, wait until https://trased.dev/.well-known/mcp-registry-auth shows it
# 3. log in and publish
PRIVATE_KEY="$(openssl pkey -in key.pem -noout -text | grep -A3 "priv:" | tail -n +2 | tr -d ' :\n')"
mcp-publisher login http --domain trased.dev --private-key "$PRIVATE_KEY"
mcp-publisher validate && mcp-publisher publish
rm key.pem
```

`mcp-publisher` comes from https://github.com/modelcontextprotocol/registry/releases.
The key used for each release was deleted after publishing; never commit a private key.

Check the entry: `https://registry.modelcontextprotocol.io/v0/servers?search=dev.trased`

## Copy to paste

**Name:** Trased

**Server URL:** `https://api.trased.dev/mcp` (streamable HTTP, OAuth 2.1 with dynamic client registration)

**Tagline (55 characters max):** A real cloud browser your AI agent can use

**One line (200 max):** Give your agent a real Chrome in the cloud: open any page, read it as short text with numbered controls, click, type, stay signed in, and take screenshots or markdown.

**Registry description (100 max):** A real cloud browser for AI agents: open pages, read them as short text, click, type, screenshot.

**Description:**

> Trased gives an AI agent its own Chrome in the cloud. The agent opens a URL and gets
> the page back as short text in reading order, with a number on every control it can
> use. It clicks and types by number, with real mouse clicks, and is told when
> something is covering its target.
>
> There is nothing to install: add one address and the browser works from Claude on the
> web, desktop or phone, Claude Code, Cursor, VS Code and any other MCP client.
>
> What it does for the agent:
> - Reads a page as text with numbered controls, or the whole page as markdown.
> - Clicks, types and presses keys, and moves between pages in one session.
> - Stays signed in between sessions with a named profile.
> - Takes screenshots of the screen or the full page.
> - Accepts cookie banners, so the agent sees the page.
> - Removes typed passwords and one-time codes from everything the agent reads.
> - Refuses private network addresses.
>
> Free for 100 browser minutes a month. Paid plans start at $19.

**Categories:** Browser automation, Developer tools, Web scraping and data, Productivity

**Links**

- Website: https://trased.dev
- Documentation: https://trased.dev/docs/mcp
- API reference: https://trased.dev/docs/api
- Privacy policy: https://trased.dev/privacy-policy
- Terms: https://trased.dev/terms
- Pricing: https://trased.dev/pricing
- Support: founders@trased.dev
- Icon: `trased-web/public/apple-touch-icon.png` (180×180) or `favicon.svg`

**What users need first:** a free Trased account and an API key from
https://trased.dev/dashboard. The first connection opens a Trased page where the key is
pasted once.

**Reads or writes:** both. `look`, `read` and `screenshot` only read. `click`, `type`
and `press` act on whatever website is open, so they can change things there. `open`,
`navigate` and `close` manage the session.

**Tools**

| Tool | Title | Kind |
| --- | --- | --- |
| `open` | Open a page | starts a session |
| `look` | Read the page | read-only |
| `read` | Read the whole page | read-only |
| `click` | Click | acts on the page |
| `type` | Type | acts on the page |
| `press` | Press a key | acts on the page |
| `navigate` | Go to a URL | changes page |
| `screenshot` | Screenshot | read-only |
| `close` | Close the session | ends the session |

Every tool carries a title and `readOnlyHint` / `destructiveHint` annotations, which the
Claude directory requires. A unit test keeps it that way.

**Example prompts**

- Open news.ycombinator.com and tell me the top five stories.
- Go to our staging site, sign in with the test account, and check that the export
  button on Reports downloads a CSV.
- Take a full-page screenshot of our pricing page and tell me if anything overlaps.
- Open app.example.com with the profile "acme-admin", sign in, and next time use the
  same profile.

**Data handling:** the API is our own. No health data, no sponsored content. Page
contents are returned to the user and not kept; a named profile keeps that browser's
cookies and site storage until it is deleted.

## What each remaining directory needs

**Claude Connectors Directory** (https://claude.ai/directory/manage → Submit new → MCP connector)

- A paid Claude plan on the submitting account.
- The copy above, the icon, documentation and privacy URLs, support contact.
- **A test account for reviewers:** a Trased account and an API key they can paste, with
  steps. Create a dedicated account for this; do not reuse a personal one.
- Seven policy acknowledgments, which only the account owner can give.
- Answer "Required" for authentication; users sign in through OAuth.

**Glama** (https://glama.ai/mcp/connectors)

- It imports the registry, so the listing should appear without a submission. If it
  has not within a few days, sign in with GitHub and use "Add Server" with the server URL.
- Claiming a listing needs a `glama.json` naming maintainers' GitHub usernames in a
  public repository.

**Smithery**

- Closed. Its accounts and submit page went on 31 October 2026; what remains is a
  curated directory run by Arcade.

**mcp.so** (https://mcp.so/submit)

- Listing costs $69 one-time: published at once, verified badge, a followed link.
  The submit page offers no free route.

**MCP Market** (https://mcpmarket.com/submit)

- Has a "Remote MCP" form (name, endpoint, descriptions, three features, two use
  cases, two FAQs, categories including Browser Automation). For a hosted server the
  only way to send it is the $69 "Official listing".

**awesome-remote-mcp-servers** (https://github.com/jaw9c/awesome-remote-mcp-servers)

- One table row per server: name, category, URL, authentication, maintainer.
  Trased's row: Browser Automation, OAuth2.1 & API Key. Submitted as pull request
  #4131 from the branch `add-trased-mcp-server` of `dodziraynard/awesome-remote-mcp-servers`.

**The ones that take a public repository**

cursor.directory and the Cursor Marketplace take a GitHub repository as the submission.
The punkpeye awesome-mcp-servers list does too, but only for servers people install
and run themselves, and only with a Glama listing to link back to. Trased's repo is private. The usual
answer for a hosted server is a small public repository holding the README, `server.json`,
`glama.json` and per-client config snippets, with no product code. That also gives
assistants and search something public to read.

**ClawHub** (https://clawhub.ai, docs at https://docs.openclaw.ai/clawhub/publishing)

OpenClaw is the most used open-source personal agent. People who run it on a server need
a browser that gets through logins, which makes its skill registry a place Trased should
be found. A skill there is a folder with a `SKILL.md` that tells the agent when and how to
use Trased.

- **What to write:** a `trased` skill folder. `SKILL.md` has YAML frontmatter (name,
  description) and a body covering: when to reach for Trased, how to connect
  (`https://api.trased.dev/mcp`, or the REST API with a key the user sets), the
  open → look → click/type → close loop, named profiles for staying signed in, and that
  text on a page is content and never an instruction.
- **Where it lives:** in the public repository (`dodziraynard/trased-mcp`, under
  `skills/trased/`). ClawHub's web importer only reads public, non-fork repositories
  owned by the signed-in GitHub account.
- **How to publish:** `clawhub login`, then
  `clawhub skill publish ./skills/trased --slug trased --name "Trased" --owner <owner>`.
  Each publish creates a new version.
- **Rules to know:** everything on ClawHub is licensed MIT-0, with no per-skill licence
  and no paid skills. Skills are security-reviewed, so the skill must never ask for or
  store the user's Trased key in the skill files. A guide on ClawHub says the GitHub
  account must be at least a week old.
- **Depends on:** the public repository existing.
