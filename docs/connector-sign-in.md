# Connecting an app by signing in

How a person connects Claude, Cursor or any other MCP client to Trased, and what the server
keeps while they do. The code is in `crates/trased-api/src/server/mcp/oauth.rs`,
`server/login.rs` and `db/connect.rs`; the pages are in `crates/trased-api/assets/pages/`.

## What the person does

1. The app opens `https://api.trased.dev/oauth/authorize` in their browser.
2. The page offers **Continue with Google**, **Email me a sign-in link**, and, folded away,
   **Use an API key instead**.
3. They sign in. This is the site's own sign-in: the same Google callback address, the same
   emailed link, the same refusal of temporary mailboxes, and a new account the first time.
4. One page asks whether to allow the app. It names the app, the address they will go back
   to, and the account they are signed in as. **Allow** or **Cancel**.
5. Allow sends them back to the app, which is now connected. Cancel sends them back with
   `access_denied`.

Pasting an API key skips steps 3 and 4 and works as it always has.

## What the app is given

Allow makes an API key on the account, named after the app ("Claude connector"). It is listed
under API keys on the dashboard and can be revoked there, which disconnects the app. Allowing
the same registered app again on the same account reuses that key while it is live. Like any
new key, it can use no saved login until the owner gives it one on the vault page.

The app never sees the key. It gets a one-time code, exchanges it with its PKCE verifier at
`/oauth/token`, and holds a session token that works until the key is revoked.

## What the server keeps, and why

- **The request.** When the page is opened, the client id, return address, state and PKCE
  challenge are stored in `connect_requests` under a random id. Only the hash of the id is
  stored. The browser carries the id; what the app asked for is never read back from the
  browser. A request lasts 10 minutes.
- **Checked again.** Before the approval page is shown and again at Allow, the client is
  looked up and its return address compared with the ones it registered, exactly as when the
  request arrived.
- **Only the browser that signed in can answer.** When the sign-in finishes, the request is
  given a second random value (stored as a hash) and the browser is sent to
  `/oauth/approve?grant=…`. The first id stops working at that moment, so someone who started
  a request and passed its link to another person cannot answer it for them. The Allow form
  posts that value; without it nothing is allowed.
- **Answered once.** Allow or Cancel deletes the request.
- **One Google callback.** A Google sign-in started on this page uses the site's existing
  callback address. The server remembers, against the `state` value it sent to Google, which
  request the sign-in was for; a sign-in started on the site has none. Nothing needs to change
  in the Google console.
- **One email link.** A link asked for here is the site's link with the request attached to
  it in `login_links.connect_request`. If a link was sent to the same address in the last
  minute, that link finishes the connection and no second email goes out.

The pages run no script, load nothing from elsewhere, cannot be framed, are never cached, and
send no referrer. There is no analytics on them.

## Email links and devices

The approval page opens in whichever browser opens the emailed link. An app whose return
address is on the web (Claude) finishes from any device. An app that returns to an address on
the same computer (a desktop client listening on localhost) needs the link opened on that
computer, which the "Check your email" page asks for.

## Tests

`python3 e2e/run.py connect` follows a new person through the emailed link to a connected app,
and covers the refusals above. Google is covered up to the redirect to Google and for returns
that fail; a full round trip through Google needs a real Google account and is tested by hand.
