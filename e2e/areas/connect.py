"""Connecting an app (Claude, Cursor) by signing in on the connector's page.

Someone who arrives from an app has no account and no key. These checks follow them through
the emailed link to the approval page and back to the app, and cover what must hold on the
way: the app's request is kept by the server and checked again, only the browser that signed
in can answer it, it can be answered once, and the key the app is given belongs to the account.

A page's wording is left alone. A check is about what happened.
"""
import base64, hashlib, html, json, os, re, secrets, sys, urllib.error, urllib.parse, urllib.request
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *
import trased

ensure_services(); build()
a = Api(fresh_db("trased_e2e_connect")).start()
db = a.psql
CB = "https://app.test/callback"


def go(method, path, form=None):
    """One request as a browser makes it, redirects not followed. Returns (status, location, body)."""
    data = urllib.parse.urlencode(form).encode() if form is not None else None
    r = urllib.request.Request(a.B + path, method=method, data=data, headers={"Content-Type": "application/x-www-form-urlencoded"} if data is not None else {})
    try:
        x = trased._no_redirect.open(r, timeout=30); code, hd, body = x.status, x.headers, x.read().decode()
    except urllib.error.HTTPError as e:
        code, hd, body = e.code, e.headers, e.read().decode()
    a.hd = dict(hd); a.seen.append(body.encode())
    return code, hd.get("Location", ""), body


def register(name="Acme Agent", uris=(CB,)):
    return a.http("POST", "/oauth/register", {"client_name": name, "redirect_uris": list(uris)})[1]["client_id"]


def pkce():
    v = secrets.token_urlsafe(40); return v, base64.urlsafe_b64encode(hashlib.sha256(v.encode()).digest()).rstrip(b"=").decode()


def authorize(client, challenge, state="st-1", redirect=CB):
    q = urllib.parse.urlencode({"response_type": "code", "client_id": client, "redirect_uri": redirect, "code_challenge": challenge, "code_challenge_method": "S256", "state": state})
    return go("GET", "/oauth/authorize?" + q)


field = lambda page, name: (re.search(rf'name="{name}" value="([^"]*)"', page) or [None, None])[1]
links = lambda: re.findall(r"verify\?token=([A-Za-z0-9]+)", open(a.log).read())
query = lambda url: dict(urllib.parse.parse_qsl(urllib.parse.urlsplit(url).query))
count = lambda q: int(db(q))


def ask_link(request, email):
    """Asks for the link on the connector's page. Returns (status, page, the new link or None)."""
    db("delete from login_links"); n = len(links())
    code, _, page = go("POST", "/oauth/connect/email", {"request": request, "email": email})
    until(lambda: len(links()) > n, 3)
    return code, page, (links()[-1] if len(links()) > n else None)


def to_approval(client, email, state="st-1"):
    """Opens the connector's page, signs in by link, and returns (the approval page's secret, verifier)."""
    verifier, challenge = pkce(); _, _, page = authorize(client, challenge, state)
    _, _, link = ask_link(field(page, "request"), email)
    _, loc, _ = go("GET", "/api/auth/email/verify?token=" + link)
    return query(loc).get("grant"), verifier


def exchange(code, verifier, client):
    r = urllib.request.Request(a.B + "/oauth/token", method="POST", data=urllib.parse.urlencode({"grant_type": "authorization_code", "code": code, "redirect_uri": CB, "code_verifier": verifier, "client_id": client}).encode())
    try: return json.loads(trased.plain.open(r, timeout=30).read())
    except urllib.error.HTTPError as e: return json.loads(e.read() or b"{}")


# ---- the page an app sends a new person to
client = register('<b>Acme</b> "Agent"')
verifier, challenge = pkce()
code, loc, page = authorize(client, challenge)
request = field(page, "request")
check("the connector's page opens for a registered app", code == 200 and request, (code, page[:200]))
check("the page offers an emailed link and, as the other way in, an API key", 'action="/oauth/connect/email"' in page and 'name="api_key"' in page and 'type="email"' in page)
check("the app's name is shown as text, never as markup", "<b>Acme</b>" not in page and "&lt;b&gt;Acme" in page)
csp = a.header("content-security-policy")
check("the page can't be framed, kept, or made to load anything from elsewhere", "frame-ancestors 'none'" in csp and "default-src 'none'" in csp and "no-store" in a.header("cache-control") and a.header("x-frame-options") == "DENY", a.hd)
check("the page runs no script", "<script" not in page.lower())
check("what the app asked for is kept by the server, and its id is stored only as a hash", count("select count(*) from connect_requests") >= 1 and count(f"select count(*) from connect_requests where id_hash = '{request}'") == 0)
check("Google is not offered where it is not set up, and starting it is refused", "/oauth/connect/google" not in page and go("GET", "/oauth/connect/google?request=" + request)[0] == 503)
code, loc, _ = authorize(client, challenge, redirect="https://evil.example/cb")
check("an app asking to be sent back to an address it never registered is refused, and nothing is sent there", code == 400 and not loc, (code, loc))

# ---- asking for the link
code, page2, link = ask_link(request, "someone@mailinator.com")
check("a temporary mailbox is refused on the connector's page, with a reason, and no link is sent", code == 200 and 'role="alert"' in page2 and link is None and field(page2, "request") == request)
code, page2, link = ask_link(request, "not an address")
check("a mistyped address is refused with a reason", code == 200 and 'role="alert"' in page2 and link is None)
code, page2, link = ask_link("no-such-request", "new@acme.test")
check("a link can't be asked for against a request the server never kept", code == 400 and link is None)
code, sent, link = ask_link(request, "  New@Acme.test ")
check("a new person asks for a sign-in link and is told where it went", code == 200 and link and "new@acme.test" in sent, (code, link))
check("no account exists until the link is opened", count("select count(*) from users") == 0)

# ---- opening the link
code, loc, _ = go("GET", "/api/auth/email/verify?token=" + link)
grant = query(loc).get("grant")
check("the link lands on the approval page of the API, not on the dashboard", code in (302, 303) and loc.startswith(a.B + "/oauth/approve?") and grant and "token=" not in loc.replace("grant=", ""), loc)
check("opening the link made the account", count("select count(*) from users where email = 'new@acme.test'") == 1)
check("the link works once", go("GET", "/api/auth/email/verify?token=" + link)[1].startswith(a.site_url + "/login"))
check("once someone has signed in for a request, its first id opens nothing more", go("POST", "/oauth/connect/email", {"request": request, "email": "other@acme.test"})[0] == 400 and go("GET", "/oauth/connect/retry?request=" + request)[0] == 400)
check("the approval page's secret is stored only as a hash", count(f"select count(*) from connect_requests where grant_hash = '{grant}'") == 0)

# ---- the approval page
code, _, approve = go("GET", "/oauth/approve?grant=" + grant)
check("the approval page says who is signed in and which app is asking", code == 200 and "new@acme.test" in approve and "&lt;b&gt;Acme" in approve and "<b>Acme</b>" not in approve and "app.test" in approve)
check("the approval page keeps its address from the next site", a.header("referrer-policy") == "no-referrer" and "no-store" in a.header("cache-control"))
for what, form in (("nothing", {"decision": "allow"}), ("a made-up value", {"decision": "allow", "grant": "x" * 48}), ("the request's first id", {"decision": "allow", "grant": request})):
    code, loc, _ = go("POST", "/oauth/approve", form)
    check(f"Allow sent with {what} in place of the page's secret is refused", code == 400 and not loc, (code, loc))
check("the approval page can't be opened with the request's first id", go("GET", "/oauth/approve?grant=" + request)[0] == 400)
check("nothing is given to the app before Allow", count("select count(*) from api_keys") == 0)
check("an answer that is neither Allow nor Cancel is refused and the request still stands", go("POST", "/oauth/approve", {"grant": grant, "decision": "maybe"})[0] == 400 and go("GET", "/oauth/approve?grant=" + grant)[0] == 200)

# ---- Allow, and back to the app
code, loc, _ = go("POST", "/oauth/approve", {"grant": grant, "decision": "allow"})
back = query(loc)
check("Allow sends the person back to the app with a one-time code and the app's own state", code in (302, 303) and loc.startswith(CB + "?") and back.get("code") and back.get("state") == "st-1", loc)
check("a request is answered once", go("POST", "/oauth/approve", {"grant": grant, "decision": "allow"})[0] == 400 and go("GET", "/oauth/approve?grant=" + grant)[0] == 400)
tok = exchange(back["code"], verifier, client).get("access_token", "")
check("the app exchanges the code, with its verifier, for a session token", tok.startswith("trss_"), tok[:8])
check("the code works once", "error" in exchange(back["code"], verifier, client))
# The tool list is public, so it proves nothing about the token: connecting (initialize) and ping need one.
answers = lambda t: a.mcp("ping", None, t, raw=True)[0]
start = a.mcp("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "e2e", "version": "0"}}, tok, raw=True)
listed = a.mcp("tools/list", None, tok)
check("the app connects with that token and is given the tools", start[0] == 200 and start[1].get("result", {}).get("serverInfo") and answers(tok) == 200 and bool(listed.get("result", {}).get("tools")), str(start)[:200])
check("without a token the same calls are refused", answers(None) == 401 and answers("trss_" + "0" * 64) == 401)

# ---- the key belongs to the account
T = a.signin("new@acme.test")
mykeys = lambda: a.http("GET", "/api/keys", tok=T)[1]["keys"]
keys = mykeys()
check("the app's key is on the account's API keys page, named after the app", len(keys) == 1 and "Acme" in keys[0]["name"], keys)
agents = a.http("GET", "/api/vault", tok=T)[1].get("agents", [])
check("the vault page lists the app's key as an agent, so the owner can give it logins", [g["id"] for g in agents] == [keys[0]["id"]], agents)

grant2, verifier2 = to_approval(client, "new@acme.test", "st-2")
_, loc, _ = go("POST", "/oauth/approve", {"grant": grant2, "decision": "allow"})
tok2 = exchange(query(loc)["code"], verifier2, client).get("access_token", "")
check("connecting the same app again reuses its key", answers(tok2) == 200 and count("select count(*) from api_keys where revoked_at is null") == 1)
other = register("Second App")
grant3, verifier3 = to_approval(other, "new@acme.test")
_, loc, _ = go("POST", "/oauth/approve", {"grant": grant3, "decision": "allow"})
check("a different app gets a key of its own", count("select count(*) from api_keys where revoked_at is null") == 2 and query(loc).get("code"))
grant4, _ = to_approval(client, "teammate@acme.test")
go("POST", "/oauth/approve", {"grant": grant4, "decision": "allow"})
check("the same app on another account gets that account's own key", count("select count(distinct user_id) from api_keys where connect_client_id is not null") == 2 and len(mykeys()) == 2)

gone = a.http("DELETE", "/api/keys/" + keys[0]["id"], tok=T)[0]; after = [answers(t) for t in (tok, tok2)]
check("revoking the key on the dashboard disconnects the app", gone in (200, 204) and after == [401, 401], (gone, after))
grant5, verifier5 = to_approval(client, "new@acme.test")
_, loc, _ = go("POST", "/oauth/approve", {"grant": grant5, "decision": "allow"})
tok5 = exchange(query(loc)["code"], verifier5, client).get("access_token", "")
check("after a revoke, allowing the app again gives it a new working key", answers(tok5) == 200 and answers(tok) == 401, (answers(tok5), answers(tok)))

# ---- Cancel
before = count("select count(*) from api_keys")
grant6, _ = to_approval(client, "new@acme.test", "st-cancel")
code, loc, _ = go("POST", "/oauth/approve", {"grant": grant6, "decision": "cancel"})
back = query(loc)
check("Cancel sends the person back to the app with access_denied and the app's state, and no code", loc.startswith(CB + "?") and back.get("error") == "access_denied" and back.get("state") == "st-cancel" and "code" not in back, loc)
check("Cancel gives the app nothing, and the request can't be allowed afterwards", count("select count(*) from api_keys") == before and go("POST", "/oauth/approve", {"grant": grant6, "decision": "allow"})[0] == 400)

# ---- a request that waited too long, or was changed underneath
_, _, page = authorize(client, pkce()[1]); r = field(page, "request")
db("update connect_requests set expires_at = now() - interval '1 second' where user_id is null")
code, _, link = ask_link(r, "new@acme.test")
check("a request left too long before sign-in can't be used", code == 400 and link is None)
grant7, _ = to_approval(client, "new@acme.test")
db("update connect_requests set expires_at = now() - interval '1 second'")
check("a request left too long on the approval page can't be allowed", go("GET", "/oauth/approve?grant=" + grant7)[0] == 400 and go("POST", "/oauth/approve", {"grant": grant7, "decision": "allow"})[0] == 400)
_, _, page = authorize(client, pkce()[1]); r = field(page, "request")
_, _, link = ask_link(r, "late@acme.test")
db("update connect_requests set expires_at = now() - interval '1 second'")
code, loc, _ = go("GET", "/api/auth/email/verify?token=" + link)
check("a link opened after its request timed out says so and connects nothing", loc.startswith(a.B + "/oauth/connect/expired") and go("GET", "/oauth/connect/expired")[0] == 200, loc)
before = count("select count(*) from api_keys")
grant8, _ = to_approval(client, "new@acme.test")
db("update connect_requests set redirect_uri = 'https://evil.example/cb' where grant_hash is not null")
code, loc, _ = go("POST", "/oauth/approve", {"grant": grant8, "decision": "allow"})
check("a kept request whose return address is not one the app registered is refused at Allow, and nothing goes there", code == 400 and not loc and count("select count(*) from api_keys") == before, (code, loc))
grant9, _ = to_approval(other, "new@acme.test")
db(f"delete from oauth_clients where id = '{other}'")
code, loc, _ = go("POST", "/oauth/approve", {"grant": grant9, "decision": "allow"})
check("a kept request for an app that is no longer registered is refused at Allow", code == 400 and not loc, (code, loc))

# ---- the other ways in still work
plainkey, _ = a.user_key(T, "pasted")
v10, c10 = pkce(); _, _, page = authorize(client, c10)
form = {"response_type": "code", "client_id": client, "redirect_uri": CB, "code_challenge": c10, "code_challenge_method": "S256", "state": "st-key", "request": field(page, "request")}
code, loc, again = go("POST", "/oauth/authorize", {**form, "api_key": "trsd_" + "0" * 48})
check("a wrong API key is refused on the page with a reason, with the key form left open", code == 200 and 'role="alert"' in again and re.search(r"<details[^>]*\bopen\b", again) and field(again, "request") == form["request"])
code, loc, _ = go("POST", "/oauth/authorize", {**form, "api_key": plainkey})
check("pasting an API key still connects the app", answers(exchange(query(loc).get("code", ""), v10, client).get("access_token", "")) == 200, loc)
check("signing in on the site still ends on the site with a session", a.http("GET", "/api/auth/me", tok=a.signin("site@acme.test"))[0] == 200)
db("delete from login_links")
a.http("POST", "/api/auth/email/request-link", {"email": "both@acme.test"}); n = len(links())
_, _, page = authorize(client, pkce()[1])
go("POST", "/oauth/connect/email", {"request": field(page, "request"), "email": "both@acme.test"})
_, loc, _ = go("GET", "/api/auth/email/verify?token=" + links()[-1])
check("a link already in the inbox finishes a connection asked for in the same minute, without a second email", len(links()) == n and loc.startswith(a.B + "/oauth/approve?"), loc)

# ---- Google, as far as it goes without Google
a.stop()
g = Api(a.db, log="api-google.log", GOOGLE_CLIENT_ID="test-client.apps.googleusercontent.com", GOOGLE_CLIENT_SECRET="test-secret"); a = g.start()
_, _, page = authorize(client, pkce()[1]); r = field(page, "request")
check("where Google is set up the page offers it first", "/oauth/connect/google?request=" + r in page and page.index("/oauth/connect/google") < page.index("/oauth/connect/email"))
code, loc, _ = go("GET", "/oauth/connect/google?request=" + r)
q = query(loc)
check("Continue with Google goes to Google with the site's existing return address", loc.startswith("https://accounts.google.com/") and q.get("redirect_uri") == a.B + "/api/auth/google/callback" and q.get("state") and r not in loc, loc)
check("Google can't be started against a request the server never kept", go("GET", "/oauth/connect/google?request=nope")[0] == 400)
code, loc, _ = go("GET", "/api/auth/google/callback?state=" + q["state"])
check("a Google sign-in that was declined returns to the connector's page, which still works", loc.startswith(a.B + "/oauth/connect/retry?") and go("GET", loc[len(a.B):])[0] == 200 and 'role="alert"' in go("GET", loc[len(a.B):])[2], loc)
check("a Google state value works once", go("GET", "/api/auth/google/callback?state=" + q["state"])[1].startswith(a.site_url + "/login"))
check("a Google return nobody started is sent to the site's sign-in and connects nothing", go("GET", "/api/auth/google/callback?state=made-up&code=x")[1].startswith(a.site_url + "/login"))
finish()
