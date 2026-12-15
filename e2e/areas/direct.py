"""A direct connection to a session's browser, for code written against Playwright or any
other DevTools client.

These checks cover who may connect, that the customer's own library drives the same page the
session's calls see, that the vault types nothing into a browser someone else's code can read,
that a browser driven this way still cannot reach private or local addresses whatever its
driver sends, and that the connection ends with the session and comes back after a restart.
"""
import json, os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *
from playwright.sync_api import sync_playwright
from websockets.sync.client import connect as ws_connect
from websockets.exceptions import InvalidStatus, ConnectionClosed

TOKEN = "browserd-token-" + "7q" * 12
IDLE = 12
ensure_services(); build(); container(1, token=TOKEN); site = Site()
a = Api(fresh_db("trased_e2e_direct")).start(TRASED_BROWSERD_TOKEN=TOKEN, TRASED_IDLE_SECONDS=str(IDLE))
T = a.signin("owner@acme.test"); KEY, _ = a.user_key(T)
T2 = a.signin("other@acme.test"); KEY2, _ = a.user_key(T2)
pw = sync_playwright().start()


def refusal(url, headers=None):
    """The HTTP status a connection attempt is turned away with, or 101 if it was let in."""
    try:
        ws_connect(url, additional_headers=headers or {}, proxy=None, open_timeout=10).close(); return 101
    except InvalidStatus as e:
        return e.response.status_code


def farewell(ws, secs=12):
    """How a connection that sends nothing is closed from the other end: (code, reason), or None if it stays open."""
    t = time.time()
    while time.time() - t < secs:
        try:
            ws.recv(timeout=secs)
        except ConnectionClosed as e:
            return (e.rcvd.code, e.rcvd.reason) if e.rcvd else (1006, "")
        except TimeoutError:
            return None
    return None


def pages(browser):
    return [p for c in browser.contexts for p in c.pages]


def blocked(page, url, timeout=20000):
    """Whether the page could not load `url`. A page that loads is returned as its text, for the failure's detail.

    Playwright reports a failed navigation before Chrome has shown its error page for it, and a
    navigation started in that gap is cut short when the error page arrives. So wait for it, and start
    each try from a blank page: after a run of refusals the page is already on an error page, and
    waiting for "an error page" would then return before the new one has come."""
    for _ in range(3):
        try:
            page.goto("about:blank", timeout=5000)
            break
        except Exception:
            page.wait_for_timeout(300)
    try:
        page.goto(url, timeout=timeout)
    except Exception:
        try:
            page.wait_for_url("chrome-error://**", timeout=3000)
        except Exception:
            pass
        return True
    return page.content()[:200]


# ---- who may connect

s = S(a, KEY, site.url + "/login"); URL = s.v.get("cdp_url", ""); PLAIN = f"{a.WS}/v1/sessions/{s.id}/cdp"
check("a new session says where to connect", URL.startswith(PLAIN + "?token=") and len(URL) > len(PLAIN) + 30, s.v)
check("the address is not written down as it is", a.psql(f"select count(*) from live_sessions where connect_hash is not null and position(connect_hash in '{URL}') = 0") == "1")
check("no key and no secret is refused", refusal(PLAIN) == 401)
check("a wrong key is refused", refusal(PLAIN, {"Authorization": "Bearer trsd_" + "x" * 40}) == 401)
check("a wrong secret is refused", refusal(PLAIN + "?token=cdp_" + "x" * 32) == 401)
check("another account's key does not find the session", refusal(PLAIN, {"Authorization": "Bearer " + KEY2}) == 404)
code, body = a.http("GET", f"/v1/sessions/{s.id}/cdp", tok=KEY)
check("the address answers a plain request by saying it is a WebSocket", code == 426, (code, body))
check("none of those attempts counted as driving the session", a.psql(f"select direct_at is null from live_sessions where id='{s.id}'") == "t")

# ---- a library drives the page the session is on

b = pw.chromium.connect_over_cdp(URL)
open_pages = pages(b)
check("Playwright connects with the address alone and finds one page, the session's", len(open_pages) == 1 and open_pages[0].url == site.url + "/login", [p.url for p in open_pages])
page = open_pages[0]
page.fill("input[name=email]", "typed-by-playwright@acme.test")
check("it reads and evaluates in the page", page.title() == "Sign in" and page.evaluate("document.querySelector('input[name=email]').value") == "typed-by-playwright@acme.test")
check("it takes a screenshot", page.screenshot()[:4] == b"\x89PNG")
t = s.text()
check("the session's own look still works while it is connected, on the same page", values(t).get("Email") == "typed-by-playwright@acme.test", t)
page.goto(site.url + "/signup"); page.fill("input[name=email]", "pat@acme.test"); page.fill("input[name=password]", "Typed-By-Their-Own-Code-1!"); page.fill("input[name=confirm]", "Typed-By-Their-Own-Code-1!")
page.click("button")
check("it navigates, types and clicks: the site took the sign-up", "Account created for pat@acme.test" in page.content(), page.content()[:200])
check("and the session's own calls see where that left the page", "Account created for pat@acme.test" in s.text())
answered = []
page.on("dialog", lambda d: (answered.append(d.message), d.dismiss()))
confirmed = page.evaluate("confirm('Leave?')")
check("a message box is left to the connected code to answer", answered == ["Leave?"] and confirmed is False, (answered, confirmed))
b.close()

b = pw.chromium.connect_over_cdp(PLAIN, headers={"Authorization": "Bearer " + KEY})
check("it connects with the API key as a header too, to the same page", [p.url for p in pages(b)] == [site.url + "/signup"], [p.url for p in pages(b)])
b.close()

# ---- the vault and a directly driven browser

s.nav(site.url + "/signup"); r = s.login(action="create", username="dana@acme.test")
check("the vault types nothing into a session that has been driven directly", r.get("ok") is False and "direct" in r.get("error", ""), r)
text, err = a.tool("login", {"session_id": s.id, "action": "create", "username": "dana@acme.test"}, KEY)
check("the same through MCP", err and "direct" in text, text)
check("no password was typed", values(s.text()).get("Password") in (None, ""), values(s.text()))
code, h = a.http("POST", f"/v1/sessions/{s.id}/handoff", {"reason": "sign in"}, KEY)
check("a hand-off still starts on such a session", code in (200, 201) and "url" in json.dumps(h), (code, h))
a.http("DELETE", f"/v1/sessions/{s.id}", tok=KEY)

s = S(a, KEY, site.url + "/signup"); r = s.login(action="create", username="erin@acme.test")
check("a session nobody connected to directly uses the vault as before", r.get("ok") is True, r)
s.close()

# ---- private and local addresses stay out of reach, whatever the driver sends

s = S(a, KEY, site.url + "/"); URL = s.v["cdp_url"]
b = pw.chromium.connect_over_cdp(URL); page = pages(b)[0]
check("the practice site, which this run allows, loads: the browser has a network", blocked(page, site.url + "/login") is not True)
API_FROM_BROWSER = f"http://{HOST_FROM_CONTAINER}:{a.port}/health"
for name, url in [("this machine's API, beside the practice site", API_FROM_BROWSER), ("the browser's own daemon", "http://127.0.0.1:7400/health"),
                  ("the daemon by another spelling", "http://localhost:7400/health"), ("the browser's own DevTools port", "http://127.0.0.1:9222/json/version"),
                  ("a link-local metadata address", "http://169.254.169.254/latest/meta-data/"), ("an address on a private network", "http://10.0.0.1/"),
                  ("loopback over IPv6", "http://[::1]:7400/health"), ("a private address written as IPv4-in-IPv6", f"http://[::ffff:{HOST_FROM_CONTAINER}]:{a.port}/health")]:
    check(f"a directly driven page cannot open {name}", blocked(page, url) is True, blocked(page, url))
# Refusals stay one request each: a run of them leaves the browser's way out working for the next page.
for _ in range(3):
    for url in (API_FROM_BROWSER, "http://127.0.0.1:7400/health", "http://10.0.0.1/", "http://nowhere.invalid/"):
        blocked(page, url)
check("after many refused requests in a row, the allowed site still loads", blocked(page, site.url + "/login") is not True and page.title() == "Sign in", page.url)
page.goto(site.url + "/")
got = page.evaluate("""async (u) => { try { const r = await fetch(u, {mode: 'no-cors'}); return 'reached ' + r.type } catch (e) { return 'failed' } }""", API_FROM_BROWSER)
check("nor fetch it from a page's script", got == "failed", got)
got = page.evaluate("""(u) => new Promise(done => { const w = new WebSocket(u); w.onopen = () => done('opened'); w.onerror = () => done('failed'); setTimeout(() => done('timeout'), 8000) })""", "ws://127.0.0.1:7400/cdp")
check("nor open a socket to the daemon", got == "failed", got)
# A browser context that asks for a proxy of its own would go around the rule; it is given none.
ctx = b.new_context(proxy={"server": "direct://"}); p2 = ctx.new_page()
check("a context made with a proxy of its own is still held to the rule", blocked(p2, API_FROM_BROWSER) is True, blocked(p2, API_FROM_BROWSER))
check("and still reaches what is allowed", blocked(p2, site.url + "/login") is not True and p2.title() == "Sign in")
ctx.close()
raw = b.new_browser_cdp_session()
try:
    raw.send("Target.setRemoteLocations", {"locations": [{"host": HOST_FROM_CONTAINER, "port": a.port}]}); told = "accepted"
except Exception as e:
    told = str(e)
check("remote debugging targets on other hosts are refused", "not available" in told, told)
raw.send("Target.createBrowserContext", {"proxyServer": "direct://", "proxyBypassList": "*", "disposeOnDetach": True})
check("the connection carries on after a refused or changed message", raw.send("Browser.getVersion").get("product", "").startswith("Chrome") or "Headless" in raw.send("Browser.getVersion").get("product", ""))
seen = ""
for path in ("file:///proc/1/environ", "file:///proc/self/environ", "view-source:file:///proc/1/environ"):
    try:
        page.goto(path, timeout=8000); seen += page.evaluate("document.documentElement.innerText || ''")
    except Exception:
        pass
print("NOTE what file:// pages showed:", len(seen), "characters;", "BROWSERD" in seen, flush=True)
check("the daemon's token cannot be read through the connection", TOKEN not in seen, "the token is readable from a file:// page")
b.close(); s.close()

# ---- being connected is being in use; a closed session closes the connection

s = S(a, KEY, site.url + "/login"); URL = s.v["cdp_url"]
b = pw.chromium.connect_over_cdp(URL); page = pages(b)[0]; page.fill("input[name=email]", "still-here@acme.test")
time.sleep(IDLE + 8)
check("a session with code connected is not closed for idleness", a.psql(f"select count(*) from live_sessions where id='{s.id}'") == "1" and page.evaluate("1+1") == 2)
quiet = ws_connect(URL, proxy=None, max_size=None)
t0 = time.time(); s.close(); bye = farewell(quiet)
check("closing the session closes the connection cleanly", bye is not None and bye[0] == 1000 and time.time() - t0 < 10, bye)
check("and its address stops working", refusal(URL) in (401, 404), refusal(URL))
length = float(a.psql(f"select extract(epoch from (ended_at-started_at)) from browser_sessions where id='{s.id}'") or 0)
check("the time it was connected is counted", length >= IDLE + 8, length)
code, me = a.http("GET", "/api/auth/me", tok=T)
check("and shows in the account's usage", code == 200 and me["usage"]["minutes_used"] > 0, me.get("usage"))

s = S(a, KEY, site.url + "/"); URL = s.v["cdp_url"]
b = pw.chromium.connect_over_cdp(URL); b.close()
until(lambda: a.psql(f"select count(*) from live_sessions where id='{s.id}'") == "0", IDLE + 15, 0.5)
check("once nothing is connected, an unused session is closed for idleness as before", a.psql(f"select count(*) from live_sessions where id='{s.id}'") == "0")

# ---- a restart drops the connection and keeps the page

s = S(a, KEY, site.url + "/login"); URL = s.v["cdp_url"]
b = pw.chromium.connect_over_cdp(URL); page = pages(b)[0]; page.fill("input[name=email]", "before-restart@acme.test")
quiet = ws_connect(URL, proxy=None, max_size=None)
a.term(wait=False); bye = farewell(quiet); a.p.wait(40); a.start(TRASED_BROWSERD_TOKEN=TOKEN, TRASED_IDLE_SECONDS=str(IDLE))
check("a restart of the server closes the connection, saying to connect again", bye is not None and bye[0] in (1012, 1006), bye)
b2 = pw.chromium.connect_over_cdp(URL); p = pages(b2)
check("connecting again to the same address finds the same page as it was left", len(p) == 1 and p[0].url == site.url + "/login" and p[0].evaluate("document.querySelector('input[name=email]').value") == "before-restart@acme.test", [x.url for x in p])
r = s.login(action="fill")
check("and the session is still one the vault leaves alone", r.get("ok") is False and "direct" in r.get("error", ""), r)
b2.close(); s.close()

# ---- only a browser behind the rule takes direct connections

a.stop()
if LAUNCHER:
    # These need a browser started with a host name of the test's and one with the rule switched off. The launcher
    # starts every browser alike, behind the rule, and takes neither setting from anyone, so there is nothing to compare.
    print("NOTE launcher mode: the checks on a browser without the rule do not apply; every launched browser has it", flush=True)
    pw.stop()
    check("nothing the server answered carried the daemon's token", not a.leaks(TOKEN), a.leaks(TOKEN)[:3])
    finish()
# As production runs: private addresses are refused at the door too, so the practice site is given a public name here.
NAME = "example.com"; named = f"http://{NAME}:{site.port}"
container(1, token=TOKEN, allow=[f"{NAME}:{site.port}"], hosts=[f"{NAME}:{HOST_FROM_CONTAINER}"])
prod = Api(a.db, log="api-prod.log").start(TRASED_BROWSERD_TOKEN=TOKEN, TRASED_ALLOW_PRIVATE="off")
code, v = prod.http("POST", "/v1/sessions", {"url": named + "/login"}, KEY)
check("with private addresses refused at the door, a session behind the rule still says where to connect", code == 201 and v.get("cdp_url"), (code, v))
if code == 201:
    b = pw.chromium.connect_over_cdp(v["cdp_url"]); page = pages(b)[0]
    check("and Playwright drives it", page.title() == "Sign in", page.title())
    check("and it is held to the rule", blocked(page, f"http://{HOST_FROM_CONTAINER}:{prod.port}/health") is True)
    b.close(); prod.http("DELETE", f"/v1/sessions/{v['id']}", tok=KEY)
container(1, token=TOKEN, egress="open", hosts=[f"{NAME}:{HOST_FROM_CONTAINER}"])
code, v = prod.http("POST", "/v1/sessions", {"url": named + "/login"}, KEY)
check("a session on a browser without the rule opens as it always did", code == 201 and v.get("title") == "Sign in", (code, v))
check("and offers no address to connect to", code == 201 and "cdp_url" not in v, v)
if code == 201:
    check("and turns a direct connection away", refusal(f"{prod.WS}/v1/sessions/{v['id']}/cdp", {"Authorization": "Bearer " + KEY}) == 409)
    check("so the vault is not shut out of it", prod.psql(f"select direct_at is null from live_sessions where id='{v['id']}'") == "t")
    prod.http("DELETE", f"/v1/sessions/{v['id']}", tok=KEY)
prod.stop()
pw.stop()
check("nothing the server answered carried the daemon's token", not a.leaks(TOKEN), a.leaks(TOKEN)[:3])
finish()
