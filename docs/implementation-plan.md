# Implementation plan: from cloud browser to agent workstation

Notes from 14 December 2026. This records the direction agreed in conversation and what
was learned about the market, so that design and build work can start from it. Nothing
here is built yet. Decisions still open are listed at the end.

## Repositories

- **Trased** (this repo, private): https://github.com/dodziraynard/trased. Default branch `main`.
- Related handoff: [reader-benchmark.md](reader-benchmark.md) (the page reader and its benchmark).
- Step 1 design: [identity-design.md](identity-design.md) (encrypted profiles, vault, inbox, hand-off).

## Direction

Trased grows from a cloud browser into the workstation an AI employee works from: its own
browser, its own identity, its own files and shell. The employee product sits on top of
that. The test for every step is whether there is pain and budget for it.

Build order (agreed):

1. **Identity on profiles.** A saved profile gains an inbox and a credential vault, and
   stored profiles are encrypted at rest. The sign-in hand-off is the fallback for
   accounts that belong to the human alone.
2. **Disk and shell beside the browser.** A persistent disk and a shell per workstation,
   so an agent can download a file, work on it and upload the result.
3. **The employee.** Lives in Slack (and later Teams), takes tasks, remembers, reports
   back, working under its own name with its own access.

Each step is sellable alone. The reader benchmark continues in parallel and is not
displaced by this plan.

## Step 1 in detail

### Credentials

Filling credentials without the model seeing them is standard across browser products as
of late 2026. It is a requirement for Trased, and the established practice below should
be followed.

Trased drives the browser directly, so the server generates and types credentials itself
over CDP. No browser extension is needed, in the hosted product or the open-source one.

Two modes, because they solve different cases:

| | The human's own accounts | The agent's own accounts |
|---|---|---|
| Where the secret lives | The human's existing password manager (1Password first) | Trased's vault |
| Who created it | The human | Trased generated it at sign-up |
| Approval | Per use, by the human | None: the credential belongs to the agent |
| When it applies | "Act as me" on a team tool or personal account | The agent was invited as its own member |

Tools the agent calls (names provisional):

- `credential.create`: on a sign-up page. Trased generates a strong password, stores it
  against the site, types it into the password and confirm fields. Returns "filled".
- `credential.fill`: on a sign-in page. Types username, password and, where the vault
  holds the secret for it, the current authenticator code. Returns "filled".
- Email codes and confirmation links are read from the identity's inbox and used the same way.

Rules:

1. **Fill only on the matching site.** A credential stored for `github.com` is typed only
   when the page's real origin is `github.com`. Page text asking for a password gets nothing.
2. **Scrub secrets from everything the model reads.** Trased knows the exact value, so it
   removes that string from `look` and `read` output and masks the field in screenshots,
   including after a "show password" toggle.
3. **No read-back.** No tool returns a stored secret to the model. The human owner can
   view or rotate it in the dashboard.
4. **The site always sees the password.** The protection is against the model, the chat
   client and other sites.

What others ship (checked 14 December 2026):

- 1Password Secure Agentic Autofill with Browserbase (October 2025): the 1Password
  extension fills on the agent's behalf, a person approves each request, covers
  one-time codes, matches the credential to the site.
  https://1password.com/blog/closing-the-credential-risk-gap-for-browser-use-ai-agents
- 1Password for Claude: biometric approval, credential injected into the page.
  https://www.1password.com/blog/1password-for-claude
- Steel Credentials API (beta): own vault, injection into sessions, authenticator codes.
  https://docs.steel.dev/overview/credentials-api/overview
- Browser Use Cloud and Anchor Browser: connect a 1Password vault, fill by domain.
  https://docs.browser-use.com/cloud/guides/1password
  https://docs.anchorbrowser.io/integrations/1password
- BetterWright (open source): encrypted vault that also generates passwords at sign-up
  and shows the agent only account metadata.

Most of these are built around a person lending access and approving each fill. The whole
kit in one identity (own inbox, own generated credentials, own two-factor secrets, no
human in the loop) is the part that is thin in the market.

### Inbox

Each identity gets an email address that receives verification codes, confirmation links
and workspace invitations. Resend handles this, for receiving and sending, as it already
does for Trased's login emails; Trased does not run mail servers. Alternatives noted for
later: Cloudflare Email Routing (free receiving), Amazon SES (cheapest sending at volume).
Phone numbers come later: sites often reject virtual numbers, and text-message codes are
the weakest part of every product in this space.

### Sign-in hand-off (fallback)

For accounts nobody can be invited to (a bank, a tax account, a personal shop account).

- A `handoff` tool: the agent calls it at a login, two-factor prompt or CAPTCHA and
  waits. While the human is in control the agent cannot read the page.
- A hosted page on trased.dev that works well on a phone: the cloud browser resizes to
  the phone's screen; tapping a field raises a native input of the right kind above the
  phone's keyboard; a fixed bar shows the real site's domain; one button hands back and
  saves the session to the profile.
- Links are single use, short lived and tied to the Trased account.
- Delivery: MCP URL-mode elicitation where the client supports it, a plain link otherwise.
  The spec forbids form-mode elicitation for passwords.
  https://modelcontextprotocol.io/specification/2025-11-25/client/elicitation
- Later: the live view inside the chat as an MCP App, for watching and tapping, with a
  button that opens the full page for typing credentials.
  https://blog.modelcontextprotocol.io/posts/2026-01-26-mcp-apps/
- Known limits: password-manager autofill will not trigger by itself on a trased.dev
  page, and passkeys cannot be used through a remote browser.

Competitors' live views are desktop tools; Browserbase states that mobile keyboards are
not officially supported. A hand-off that feels native on a phone is open ground.

### Security work this forces

Deferred until now, required for step 1:

- Encrypt stored profiles and the vault at rest.
- Update the privacy policy, which currently says nothing is kept.
- Give `browserd` authentication.

### The vault belongs to the account (built 14 December 2026)

Logins moved off profiles. The account holds them, every login has an access list of API
keys that starts empty apart from the key that created it, and the owner manages it all on
a Vault page of its own (`/vault`). An agent with nothing it may use on a site gets a link
that opens the page on the add form or on the login, with the site and the agent already
chosen. A profile is now only a browser that stays signed in. Details in
[identity-design.md](identity-design.md), "The vault as built".

## Bring-your-own-library connection (candidate, not built)

Browserless and others let customers point Playwright, Puppeteer, browser-use or Stagehand
at a WebSocket address. Trased's browser service already speaks that protocol to the API,
so the feature is a proxied, authenticated connection per session.

It is held back by one thing. Today every protection sits in the API: private addresses
are refused when a page is opened, and only http and https are allowed. A raw DevTools
connection bypasses all of that: the customer can send the browser to any address the
container can reach, including this server's own network. `browser/net.rs` says the
browser containers' network enforces the same rule; that has not been verified from
outside, and two attempts through public redirect services were refused by those services
before reaching Trased.

Before building it, on the server:

1. Confirm what a browser container can reach: the host, the Docker networks, the
   database, Coolify, the other browser containers.
2. If anything private is reachable, restrict the containers' outbound traffic to public
   addresses. That is new network configuration and needs Raynard's agreement.
3. Then build: a short-lived connection address per session (no API key in the address),
   proxied through `trased-api`, counted against the plan like any session.

Done on 14 December 2026: Chrome no longer inherits `BROWSERD_TOKEN` in its environment.

## Plan limits (decided: unchanged)

Raynard decided on 14 December 2026 to leave the limits as they are. The comparison below is kept for when it comes up again.

Browserless includes 2, 10, 40 and 100 concurrent browsers at $0, $25, $140 and $350.
Trased includes 1, 2 and 5 at $0, $19 and $79. Raising the numbers is a one-line change in
`server/plans.rs` plus the pricing copy. The pool has three browser containers, so the
pricing page should not promise more at once than the pool can run. Decide the numbers and
add containers together.

## Step 2 notes

A shell means running customers' code. The current sandbox is tuned for Chrome; arbitrary
code needs each customer in its own small virtual machine.

## Step 3 notes

The employee product will not live on `trased.dev` (decided 14 December 2026). `.dev`
is the developer product: browser, workstation, API. The employee gets its own domain,
and possibly its own name; both are open. Identity email addresses follow from that:
an employee's address belongs on the customer's own domain or the employee product's
domain, so do not tie the address format to `trased.dev`.

Reference product: Viktor (https://viktor.com), an AI coworker in Slack and Teams with a
cloud computer, $75M Series A, from $100 a month per team. It reaches tools through OAuth
integrations and its team says the browser is not its focus. The unmet pain: tools with
no integration, sites behind logins, and work done under the agent's own name.

Site terms differ on agent-owned accounts. GitHub permits one free machine account per
person, set up by a human who accepts the terms and is responsible for it.
https://docs.github.com/en/site-policy/github-terms/github-terms-of-service

## Open source and distribution

**The line:** what runs for one person on one machine is open. What has to be operated
for a team is paid.

| Open (self-host) | Paid (hosted Trased) |
|---|---|
| The page reader | Fleet of browsers, always on |
| Browser control and the MCP server | Identity: inbox, phone number |
| Local profiles, files, shell | Credential vault, encrypted and managed |
| Later: the employee harness for Slack | Team access control, audit log, live view and hand-off |

**Recurring activity** (the model is yt-dlp and ad-block filter lists: many small
per-site fixes that accumulate):

- **Daily, one site.** Pick a real site where agents fail, fix it, add it as a test,
  commit it to the open repo. "Works on N sites" grows by one a day.
- **Weekly, the index.** Run the benchmark across every covered site against the other
  readers and publish the results: a page per site with measured numbers, and one
  finding worth posting.

Both come from the reader benchmark harness. Every published page must carry measured
data from real sites.

## Open decisions (Raynard)

- Licence for the open repo: permissive (MIT or Apache) or AGPL.
- Whether the mobile hand-off page ships with step 1 or straight after it.
- The mail domain for identities. (Provider decided: Resend.) Keep the domain configurable
  per identity; the employee product will use a different domain from `trased.dev`.
- Domain and name for the employee product.
- Where the benchmark and nightly site runs execute.
