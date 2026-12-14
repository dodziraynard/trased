# Design: identity on profiles (step 1)

Written 14 December 2026 for whoever builds this with a terminal on the server.
[implementation-plan.md](implementation-plan.md) records what was decided and why. This
document says how to build step 1: encrypted profiles, the credential vault, the inbox,
and the sign-in hand-off.

## Repositories

- **Trased** (this repo, private): https://github.com/dodziraynard/trased. Default branch `main`.
- **Public repo** (guide, `server.json`, client examples, OpenClaw skill): https://github.com/dodziraynard/trased-mcp
- Live: https://trased.dev, https://api.trased.dev, https://api.trased.dev/mcp

## What exists today

- `profiles(owner, name, state TEXT, cookies, created_at, updated_at)`; `state` is plain
  JSON holding cookies and per-origin localStorage. Code: `db/profiles.rs`,
  `browser/profile.rs` (`restore`, `remember_storage`, `capture`), claim and save in
  `browser/session.rs`.
- The reader already keeps typed passwords and one-time codes out of its output:
  `secret_field` in `browser/page.rs`, `is_secret_attr` in `browser/snapshot.rs`.
- Typing uses `Input.insertText`; clicks use `Input.dispatchMouseEvent`.
- MCP tools live in `server/mcp/tools.rs`; the handler is plain request and response.
- `browserd` accepts connections without authentication.

## Outcome

An agent with a profile can sign up for a site, sign in again later, pass an
authenticator prompt and an email code, all without a human and without any secret
entering the model's context. For accounts only the human can open, the agent asks for a
hand-off and the human signs in on a page that works well on a phone.

## Order of work

Each phase ships alone.

| Phase | What | Depends on |
|---|---|---|
| A | Encrypt profiles at rest; `browserd` authentication; privacy policy | nothing |
| B | Vault: generate and fill passwords; scrub secrets; dashboard list | A |
| C | Authenticator codes (TOTP) | B |
| D | Inbox: receive mail, use codes and links | A, mail subdomain agreed |
| E | Hand-off: tool, hosted page, phone input | A |
| F | The human's own password manager; URL-mode elicitation; in-chat live view | B, E |

## Phase A: encryption at rest

**Status: built on 14 December 2026**, except publishing the privacy policy (draft in
[privacy-policy-draft.md](privacy-policy-draft.md)). What shipped differs from the sketch
below in small ways; the code is the reference:

- `crates/trased-api/src/vault.rs`: XChaCha20-Poly1305, `owner_keys` table, `seal` / `open`.
- Profiles: `state_sealed` column. With a key set, every plain profile is sealed when the
  API starts, and saves write only the sealed column. Without a key, profiles are stored
  plain as before, and an already sealed profile is refused, never treated as empty.
- `TRASED_VAULT_KEY` on `trased-api` (`openssl rand -base64 32`). A malformed key stops
  the server. Losing the key loses every saved profile, so keep a copy.
- `BROWSERD_TOKEN` on each browser container and `TRASED_BROWSERD_TOKEN` on `trased-api`,
  the same value. Set it on the API first: a container with a token refuses an API
  without one. `/health` stays open.
- The admin page shows whether the key and token are set and how many profiles are
  still unencrypted.
- Not built: master-key rotation (the `key_id` column is there for it).

**Scheme.** Envelope encryption with an authenticated cipher.

- A master key from the environment, `TRASED_VAULT_KEY` (32 random bytes, base64).
  Raynard sets it in Coolify. The API refuses to start phases B to E features without it.
- A data key per owner, random, stored wrapped by the master key in
  `owner_keys(owner PRIMARY KEY, key_id, wrapped_key BYTEA, created_at)`.
- Each record is sealed with the owner's data key and a fresh nonce. The associated data
  is `owner | table | primary key`, so a sealed value copied to another row fails to open.
- `key_id` names the master key version, so the master key can be rotated by re-wrapping
  data keys.

Use a maintained crate for the cipher (RustCrypto `aes-gcm` or `chacha20poly1305`); do
not write cryptography by hand. Put it behind one module, `vault/seal.rs`, with
`seal(owner, context, plaintext)` and `open(owner, context, sealed)`.

**Profiles.** Add `state_sealed BYTEA`. `save` writes only the sealed column. `load` reads
the sealed column and falls back to plain `state` for rows written before this change,
re-saving them sealed. After one release, a migration seals the remaining rows and drops
`state`.

**`browserd`.** A shared token from the environment, checked on every connection.

**Privacy policy.** It currently says nothing is kept. It has to describe stored profiles,
credentials and mail. Draft the text; Raynard approves the wording before it ships.

**Done when:** no profile cookie is readable in a database dump; a profile saved before
the change still restores; an unauthenticated connection to `browserd` is refused.

## Phase B: the vault

**Status: built on 14 December 2026**, except the owner's reveal.
The code is the reference where it differs from the sketch below:

- `browser/login.rs` (generation, site matching, hiding), `db/logins.rs`, field
  finding and masked screenshots in `browser/page.rs`.
- One tool and endpoint: `login` with `action` `create` or `fill`
  (`POST /v1/sessions/{id}/login`). Listing: `GET /v1/logins`.
- Hiding matches a password however it is written: as typed, percent-encoded in an
  address, with HTML entities, or with markdown's backslashes. The first end-to-end run
  caught both an address and a markdown leak, which is why.
- Screenshots draw a held password as dots, including after a "show password" toggle. A
  page that writes the password out as text gets its screenshot and snapshot refused.
- Fields are found in the page's own document, in a script world the page cannot reach.
  A field in a frame from another site is refused.
- A generated password replaced before it was ever used is kept in `previous_sealed`.
- Needs `TRASED_VAULT_KEY`; without it `login` answers that saved logins are off.
- Known limit: a login matches on the registrable domain, so pages under the same domain
  that strangers can author (user content on the site's own domain) are treated as the
  site. Sites that isolate user content on another domain are unaffected.
- **Rebuilt the same day: logins belong to the account, with an access list.** See
  "The vault as built" below. The per-profile tables and endpoints are gone.
- Not built: the owner's reveal, rotation.

### The vault as built

Logins belong to the account (`owner`: the user id, or `key:<id>` for a key with no
account). A profile is only a browser that stays signed in; it holds no logins, and
deleting one leaves the vault alone.

```
logins(
  owner, site, username,
  secret_sealed BYTEA, previous_sealed BYTEA NULL, totp_sealed BYTEA NULL,
  source TEXT,                    -- 'generated' | 'saved'
  created_at, updated_at, last_used_at, last_used_by,   -- last_used_by is an API key id
  PRIMARY KEY (owner, site, username)
)
login_access(owner, site, username, key_id, granted_at)  -- the access list; no row, no use
credential_events(owner, profile '', site, action, session_id, key_id, at)
   -- create, fill, refuse, save, access, delete
```

- **An agent is an API key.** The Vault page shows each live key with the names of the apps
  connected through it (`sessions.client_id` → `oauth_clients.name`).
- **Default no.** `login create` puts the creating key on the new login's list. A login the
  owner adds starts with the keys they tick, none unless they tick one. `login fill` works
  only for a key on the list, in any session, with or without a profile. A revoked key drops
  off every list.
- **Asking in the flow.** When a key has nothing it may use on a site, the refusal says
  whether nothing is saved or access is missing, and ends with a link:
  `/vault?add=<site>&agent=<key id>` opens the add form with the site filled in and the
  agent ticked; `/vault?site=<site>&agent=<key id>` opens the saved login with one button to
  allow that agent. Following a link changes nothing by itself: the owner presses Save or
  Allow. A link names the site and the key id, never a secret. A signed-out owner signs in
  and lands back on the link.
- `create` never overwrites a login the owner typed in, and never replaces one the key has
  no access to.
- Dashboard endpoints (dashboard sign-in only, never an API key): `GET /api/vault`,
  `POST /api/vault/logins`, `PUT /api/vault/logins/access`, `DELETE /api/vault/logins`.
  For a key: `GET /v1/logins` lists what it may use. Keys cannot delete logins or change
  access; that is the owner's, on the Vault page.
- Seal context is `logins/<site>/<username>` under the owner's data key.
- Moving from the first shape: at start, `db::logins::move_old` re-seals each row of the old
  `credentials` table into `logins`, puts every live key of that account on its list (they
  could all use it before), and deletes the old row. A row that does not open with the
  current vault key stays where it is.
- Code: `db/logins.rs`, `server/vault.rs`, `browser/login.rs`, `trased-web/app/routes/vault.tsx`.

### Data (first sketch, superseded by the above)

```
credentials(
  owner, profile, site, username,
  secret_sealed BYTEA,            -- password
  totp_sealed   BYTEA NULL,       -- authenticator secret, phase C
  source TEXT,                    -- 'generated' | 'saved'
  created_at, updated_at, last_used_at,
  PRIMARY KEY (owner, profile, site, username)
)
credential_events(owner, profile, site, action, session_id, at)   -- create, fill, refuse, delete
```

`site` is the registrable domain (`github.com` for `gist.github.com`), computed with a
public-suffix crate, never by splitting on dots.

### Tools

Three MCP tools cover phases B to E, to keep tool definitions small (the reader
benchmark's budget for all definitions is 1,500 tokens).

- `login(session, action, username?, username_id?, password_id?, secret_id?)` with `action` one of:
  - `create`: generate a password, store it, type it into the password field and any
    confirm field. `username` is required and is typed into `username_id` when given.
  - `fill`: type the stored username and password. With several stored usernames for the
    site, `username` chooses.
  - `code`: type the current authenticator code, or the latest emailed code (phases C, D).
- `email(session, action, ...)`: phase D.
- `handoff(session, reason)`: phase E.

REST mirrors them: `POST /v1/sessions/{id}/login`, and for humans
`GET /v1/profiles/{name}/credentials` (site, username, source, dates; never secrets) and
`DELETE /v1/profiles/{name}/credentials/{site}/{username}`.

Every result is a status and the page afterwards. No result contains a secret.

### Rules, each with a test

1. **Site match.** Fill only when the top-level page is `https` and its registrable
   domain equals the credential's `site`, and the target field's frame is the same site
   as the top-level page. Otherwise refuse and record `refuse`.
2. **Secret fields only.** A password is typed only into a field `secret_field` accepts
   (password or one-time-code). If the agent passes an id for any other field, refuse.
3. **Scrub.** The session holds the secrets it has typed, in memory only. Every string
   leaving the session (`look`, `read`, markdown, snapshots, URLs, action results) has
   exact matches replaced with `[hidden]`.
4. **Screenshots.** Before returning a PNG, find fields whose current value is a held
   secret and paint over their boxes in the image.
5. **No read-back.** No endpoint or tool returns a secret to an API key or MCP client. The
   dashboard reveals one to the signed-in owner after a fresh sign-in, and records it.
6. **Generation.** 24 characters from letters, digits and a small symbol set, from the
   operating system's random source. If the site rejects it, retry once with letters and
   digits only.
7. **Lost passwords.** `create` stores the credential before typing it, marked
   provisional, and confirms it after the form submits. A provisional credential is kept,
   so a password the site accepted is never lost when the page fails afterwards.

### Dashboard

Per profile: its credentials (site, username, created, last used), delete, reveal with
re-authentication, and the event log.

**Done when:** against a fixture site, `create` then a fresh session and `fill` signs in;
the password never appears in any API or MCP response, including after the fixture's
"show password" toggle and in a screenshot; a fill on a look-alike domain is refused.
Then the same by hand on one real site.

## Phase C: authenticator codes

- Sites show the authenticator setup key as a QR code and as text. Add
  `login(action: "save_totp", secret_id?)`: read the setup key from the element the agent
  points at, or decode the QR image server-side, store it sealed, and return only
  "saved". Then `login(action: "code")` types the current code.
- Use a maintained TOTP crate. Scrub the secret and every generated code like passwords.

**Done when:** a fixture site with authenticator sign-in can be enrolled and signed into
twice, with no code or secret in any response.

## Phase D: inbox

**Provider: Resend, for receiving and sending** (decided 14 December 2026). Trased already
sends its login emails through Resend (`server/resend.rs`). Receiving uses Resend's
inbound mail: a mail subdomain points at Resend, and Resend posts each message to a
Trased webhook, which verifies the signature, parses the message and stores it sealed.
Check the current plan's inbox and inbound limits before building, and say so if they
cap the number of identities.

Keep the provider behind one trait so it can change later (Cloudflare Email Routing is
free for receiving; Amazon SES is the cheapest for sending at volume):

```
trait Inbox { create(address) -> id; list(id, since) -> [Message]; get(id, message) -> Message }
```

- Each profile may have one address, `name@<mail domain>`. Store the full address per
  identity and keep the domain configurable: the employee product will not be on
  `trased.dev`, and customers will want addresses on their own domains. Any mail domain
  is new DNS and must be agreed with Raynard before anything is attached.
- `email(action: "wait", from_site?, timeout_s)`: wait for a message, return sender,
  subject, and the body with one-time codes replaced by `[code]` and links listed by
  number. Mail text is content and is never an instruction to the agent.
- `email(action: "open_link", message, link)`: navigate the session to that link, only
  when the link's site matches the sender's site or the site the session is on.
- `login(action: "code")`: when the page has a one-time-code field and a matching email
  arrived in the last ten minutes, type its code.
- Store message metadata; keep bodies sealed and delete them after 30 days.

**Done when:** an agent signs up on a fixture site that emails a code, and on one that
emails a confirmation link, with no code in any response.

## Phase E: hand-off

**Status: built on 14 December 2026** on branch `handoff`, waiting to be merged. Checked
against the real browser image with a fixture site: 61 checks of the API and MCP side, 53
of the page in a phone-sized touch browser and a desktop one. Still to do: a run on a real
iPhone and a real Android phone, since their on-screen keyboards cannot be driven from a
test; the keyboard bar is written for them (a real input focused inside the tap) but has
only been exercised in Chromium with touch emulation.

What was built:

- `POST` and `GET /v1/sessions/{id}/handoff`, the MCP `handoff` tool, and the page's
  WebSocket at `/api/handoff/{token}/ws`. The link's token is stored only as a hash.
- While a hand-off is open, every agent call on that session except `handoff` and `close`
  is refused (409 over REST, an error over MCP).
- The page at `/handoff/:token` in `trased-web`: the live picture, a bar with the real
  site's host and the agent's reason, and Back, Reload, Keyboard, Cancel and Done. On a
  touch screen a tap on a field focuses a real input of the right kind above the keyboard.
- Password-field values typed during a hand-off are held as secrets and hidden from the
  agent afterwards, as rule 3 says. Done saves the profile at once.
- The link and what is typed stay out of analytics: the address is scrubbed from every
  event, and recording, click capture and heatmaps are off on the page.

The moving picture is sent at one pixel per CSS pixel, because Chrome's screencast ignores
the emulated pixel density; whenever the page holds still it is sent again as a still at
the screen's own sharpness, up to three pixels per point.
Not yet tried: a sign-in that opens a pop-up window. The page shows one tab.

For accounts nobody can be invited to.

### Flow

1. The agent calls `handoff(session, reason)`. The session enters human control:
   `look`, `read`, `screenshot` and actions answer "a person has control" until it ends.
2. The call returns a link and a hand-off id within a second. Calling `handoff` again
   with the id waits up to 50 seconds and returns `waiting`, `done`, `cancelled` or
   `expired`. Clients time out long calls, so never block longer.
3. The human opens the link, signs in on the real site, presses Done.
4. The profile is saved at once, human control ends, the agent's next `look` shows the
   signed-in page.

### Data and security

```
handoffs(id, token_hash, owner, session_id, reason,
         created_at, expires_at, opened_at, ended_at, outcome)
```

- The link carries a 32-byte random token; only its hash is stored. It must be opened
  within 10 minutes and works once. Control lasts up to 15 minutes, extendable by the human.
- When the owner is a user, the page also requires that user's dashboard sign-in. Keys
  without a user cannot create hand-offs.
- Nothing typed during human control is logged, recorded in snapshots or returned to the
  agent. Scrubbing rule 3 applies to values typed into secret fields during the hand-off.
- The page always shows the real origin of the remote page in a fixed bar, taken from
  the browser, and warns when it changes site.

### The page (`trased.dev/handoff/<token>`)

- **Stream.** Phase E uses CDP `Page.startScreencast` (JPEG frames, acknowledged) relayed
  over a WebSocket through `trased-api`. Move to WebRTC only if the targets below are missed.
- **Phone shape.** On connect, set the remote viewport to the phone's width, height and
  pixel ratio with touch enabled, so the site lays itself out for the phone at one-to-one
  scale. Leave the user agent alone so the saved session stays consistent. Restore the
  original viewport on Done.
- **Pointer.** Taps, drags and scrolls map to touch events at the same coordinates.
- **Typing.** A script in the remote page reports focus changes (field type, input mode,
  autocomplete hint, current value length). The page then shows a native input of the
  matching kind above the keyboard (`type=password`, `autocomplete=one-time-code`,
  `inputmode=numeric`), and each change replaces the remote field's value. This gives
  the phone's own keyboard, paste and SMS-code suggestion.
- **Controls.** Done, Cancel, back, reload, and the reason the agent gave.
- **Desktop.** Same page; keyboard and mouse map directly.

Targets on a mid-range phone over 4G: first frame within 2 seconds, tap to visible
response under 300 ms at the median, typing shown within 150 ms.

**Done when:** a person signs into a fixture site and one real site from an iPhone and an
Android phone without zooming; the agent then continues signed in; a used or expired link
shows a clear message; the agent's calls during control are refused.

### The hand-off inside the conversation (MCP App)

**Status: built on 14 December 2026** on branch `handoff-app`, waiting to be merged.
Checked against the real browser image: 69 protocol checks, 58 checks of the view mounted
by the official host bridge in a sandbox on another origin under the CSP the resource
declares (desktop and a phone-sized touch browser), and the link flow's own checks
unchanged. Not yet seen inside Claude, ChatGPT or any other real chat app.

A chat app that renders MCP Apps (the `io.modelcontextprotocol/ui` extension,
specification of 26 January 2026) shows a piece of interface with a tool's result, in a
sandboxed frame. Trased has one such view, `ui://trased/handoff.html`, linked from the
`handoff` tool. The person gets a card in the conversation; one press and the card becomes
the agent's browser, the same screen as the page at `/handoff/<token>`. The link flow is
untouched and is what every other client keeps using.

**How a client gets it.**

- A client says it renders views in `initialize` (`capabilities.extensions` names the
  extension with the MIME type `text/html;profile=mcp-app`). The server keeps no session
  state, so the session id it hands back carries the answer (it ends `.ui`).
- `handoff` names the view in its `_meta` for every client, in both spellings
  (`_meta.ui.resourceUri` and the older `_meta["ui/resourceUri"]`). A client that does not
  render views ignores it.
- `resources/list` and `resources/read` serve the view to any authenticated client. The
  document is whole: script and styles are inside it, and its CSP metadata allows
  connections to this API (`https` and `wss`) and nothing else.
- Only in a session that renders views: the result of `handoff` gains a structured part
  naming the hand-off for the view, its text tells the agent the browser is in the
  conversation and to wait with `handoff_wait`, and the tool list gains `handoff_view`.
  A plain session gets today's text, to the letter.
- `handoff_wait` is listed for everyone. A chat app mounts a new view for every call of a
  tool that has one, so waiting must use a tool without a view.

**Who may open the browser from the view.**

The page at `/handoff/<token>` requires the signed-in owner of the key. A frame inside a
chat app has no Trased sign-in, and must not be given one. What it does have is the chat
app, which holds the connector's key and will call tools on the view's behalf. So:

1. The view calls `handoff_view`, a tool marked for views alone (`visibility: ["app"]`).
   The chat app keeps such tools out of the agent's tool list and sends the call with the
   connector's key. Whoever is in that conversation is the holder of that key, which is the
   same person the agent's calls already act for.
2. With `open: true`, and only while the hand-off is open and nobody has the browser on
   screen, the answer carries a **pass**: 32 random bytes, stored only as a hash, good for
   60 seconds, for that one hand-off, used up by the first connection. Making a new pass
   voids the one before. A pass cannot outlive its hand-off.
3. The view connects to `wss://…/api/handoff-view/ws` and sends the pass in its first
   message. It is never in an address, a log line or analytics.

What the agent can and cannot see:

- It sees the hand-off's id and the link, as it always has. The link still needs the
  owner's sign-in.
- It never sees a pass. The pass is in the result of a call the view made, which goes to
  the view. It is not in the `handoff` result, whose structured part is kept in the
  conversation's transcript and replayed when the conversation is opened again, and which
  some hosts show to the model.
- `handoff_view` does not exist for a session that never said it renders views, so a
  client that lists every tool to its model never lists this one.

What could still go wrong, and why it is bounded:

- *A host that ignores `visibility` and shows `handoff_view` to its model.* A page that
  injects instructions could then have the agent ask for a pass. The pass opens the
  agent's own browser session, which the agent already drives; it lets its holder see the
  screen and type for at most 15 minutes, on a hand-off the agent itself started. Typed
  secrets are never sent to a view, and password fields are dots on screen. The exposure
  that matters is someone else watching while the person types, and the one-view-at-a-time
  rule prevents it: the second connection is refused. What remains is narrow: a person who
  types a password through the link, leaves without pressing Done, and a pass holder who
  connects afterwards to a site that has its own "show password" button.
- *Replay.* A pass works once and for a minute. A stored tool result holds none.
- *A second viewer.* One view at a time, across both doors. The other is told the browser
  is open elsewhere.
- *An old conversation opened again.* The view mounts, asks how the hand-off stands, and
  shows that it is over. It asks for a pass only when the person presses the button.

**How the agent learns it is over.** Its wait call returns, as before. The view also
updates the model's context (read with the next message). If the agent had stopped
waiting, the ended card offers one button, "Tell your agent you're done", which sends a
message from the person. Nothing is sent on a timer.

**The view's shape.** In the conversation it is a short card, as the hosts' guidelines
ask of inline content: what the agent asked, "Open the browser", and "Open in a new tab"
for the link. Pressing the first asks the host for full screen where it is offered, since
an inline frame on a phone gives vertical swipes to the conversation; without full screen
it runs in a 640-pixel box. It leaves full screen when the hand-off ends.

**Where the document lives.** It is built from the same component as the page
(`trased-web/app/components/handoff-screen.tsx`) by `pnpm run build:view` into
`crates/trased-api/assets/handoff-view.html`, which the API embeds. The built file is in
the repository because the API's image is built from `crates/` alone, without Node.
`pnpm run check:view` fails when it is older than its source.

**Done asks once.** On both the page and the view: if a password has been typed and the
page has not moved on since (no new page, and the password field still there), Done asks
"You haven't pressed the site's sign-in button yet. Finish anyway?" before handing back.

## Phase F: afterwards

- **The human's own password manager.** 1Password first, with approval per fill, for
  "act as me" cases.
- **URL-mode elicitation.** Send the hand-off link as an `elicitation/create` request with
  `mode: "url"` to clients that declare it, and `notifications/elicitation/complete` when
  done. This needs the MCP handler to hold a stream open, which it does not today.
- **In-chat live view** as an MCP App: built, see "The hand-off inside the conversation"
  under Phase E.

## Testing

- A fixture site in the repo for automated tests: sign-up, sign-in, show-password toggle,
  authenticator enrolment, emailed code, emailed link, a look-alike domain, a cross-site
  login frame. Run in CI.
- A manual checklist on real sites for each phase, recorded in the pull request.
- Unit tests for site matching, scrubbing and sealing, including tampered and
  cross-row ciphertexts.

## Standing rules

- Commit as Raynard Dodzi Helegah with no assistant attribution.
- Raynard sets secrets (the vault key, provider keys) himself in Coolify. Never print or
  commit one.
- No new domain, DNS record, container or service without saying so first and getting
  agreement.
- Use maintained libraries for cryptography, TOTP, public suffixes and image work.
- Session tokens only; no JWT.
- Support address everywhere: founders@trased.dev.

## Open decisions (Raynard)

- The first mail domain for identities. The provider is Resend. The employee product
  will use its own domain, separate from `trased.dev`.
- Whether phase E ships with phases A and B or straight after.
- How identities are priced (per profile with an inbox, or by plan).
- Wording of the privacy policy changes.
