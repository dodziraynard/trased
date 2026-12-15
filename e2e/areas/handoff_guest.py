"""The guest hand-off: a link for someone who has no Trased account.

A product hands its agent's browser to one of its own customers for a step only they can do.
These checks cover who gets in (the first browser to open the link, and nobody after it), every
way the link stops working, where the page may be framed, what the page that frames it is told,
that what the guest types never reaches the agent, and a restart of the server in the middle.
"""
import asyncio, json, os, re, subprocess, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *
import websockets
from playwright.sync_api import sync_playwright

ensure_services(); build(); container(1, grace=60); container(2, grace=60); site = Site()
a = Api(fresh_db("trased_e2e_handoff_guest"), browsers=2).start()
http = a.http3; psql = a.psql; SITE = site.url; WSB = a.WS; LOG = a.log
PW = "Guest-Typed-Pass-55!&k"; PW2 = "Framed-Typed-Pass-66#m"
PHONE = {"w": 390, "h": 700, "scale": 2, "touch": True}

async def viewer(token, hello, steps, results, door="g/"):
    """Connects as a browser holding the link would. `steps` is an async function given (ws, inbox)."""
    async with websockets.connect(f"{WSB}/api/handoff/{door}{token}/ws", proxy=None, max_size=None) as ws:
        await ws.send(json.dumps(hello))
        inbox = {"msgs": [], "frames": 0, "closed": False}
        async def pump():
            try:
                async for m in ws:
                    if isinstance(m, bytes): inbox["frames"] += 1
                    else: inbox["msgs"].append(json.loads(m))
            except Exception: pass
            inbox["closed"] = True
        task = asyncio.create_task(pump())
        try: await steps(ws, inbox)
        finally:
            results.update(inbox); task.cancel()
async def heard(inbox, pred, secs=8):
    t = time.time()
    while time.time() - t < secs:
        for m in inbox["msgs"]:
            if pred(m): return m
        await asyncio.sleep(0.05)
    return None
async def nothing(ws, inbox): await heard(inbox, lambda m: m.get("t") in ("error", "signin", "ready"), 5)
def first(r): return (r.get("msgs") or [{}])[0]
def token_of(h): return h["url"].rsplit("/", 1)[1]
def page(token):
    """The guest page as a plain request sees it: (status, headers, body)."""
    c, body = a.http("GET", f"/handoff/g/{token}"); return c, {k.lower(): v for k, v in a.hd.items()}, body
def ancestors(policy): return next((p.strip()[len("frame-ancestors"):].strip() for p in policy.split(";") if p.strip().startswith("frame-ancestors")), None)

T = a.signin("owner@acme.test"); KEY = a.user_key(T, "agent")[0]
KEY2 = a.user_key(a.signin("second@acme.test"), "agent")[0]   # an account on the free plan has one browser at a time
site.post("/signup", {"email": "guest@acme.test", "password": PW, "confirm": PW}); site.post("/signup", {"email": "framed@acme.test", "password": PW2, "confirm": PW2})
def session(path="/login", key=None, **more): return http("POST", "/v1/sessions", {"url": SITE + path, **more}, key or KEY)[2]["id"]
def ask(sid, **body): return http("POST", f"/v1/sessions/{sid}/handoff", body, KEY)
def look(sid): return http("GET", f"/v1/sessions/{sid}/look", tok=KEY)
def status(sid, hid): return http("GET", f"/v1/sessions/{sid}/handoff?id={hid}", tok=KEY)[2].get("status")

async def main():
    sid = session()
    # ---- asking for one
    s, _, v = ask(sid, reason="x", expires_in=60); check("a guest's settings without asking for a guest link are refused, and nothing is started", s == 400 and v.get("error") and look(sid)[0] == 200, (s, v))
    for bad in (["*"], ["https://*.example.com"], ["http://app.example.com"], ["https://app.example.com/path"]):
        s, _, v = ask(sid, **{"for": "guest", "embed_origins": bad}); check(f"a framing site of {bad[0]} is refused", s == 400 and v.get("error"), (s, v))
    s, _, v = ask(sid, **{"for": "guest", "expires_in": 1201}); check("a link that would wait longer than a session can live is refused", s == 400 and v.get("error"), (s, v))
    check("none of those started a hand-off", psql("select count(*) from handoffs") == "0" and look(sid)[0] == 200)

    s, _, h = ask(sid, **{"for": "guest", "reason": "Sign in to Acme", "label": "Northwind Assistant", "expires_in": 600})
    check("a guest link is made: served by the API, marked as a guest's, good for as long as asked", s == 201 and h["status"] == "waiting" and h["url"].startswith(a.B + "/handoff/g/") and h.get("for") == "guest" and h["open_within_seconds"] == 600 and h["embed_origins"] == [], h)
    hid = h["id"]; token = token_of(h)
    check("the link's token is stored only as a hash, and the record says it is a guest's", psql(f"select count(*) from handoffs where token_hash='{token}'") == "0" and psql("select guest, label from handoffs") == "t|Northwind Assistant")
    check("the agent is kept out while the link waits", look(sid)[0] == 409)

    # ---- the page, before anyone connects
    c, hd, body = page(token)
    check("the link answers with a page nothing keeps, indexes or names to other sites", c == 200 and hd.get("cache-control") == "no-store" and hd.get("referrer-policy") == "no-referrer" and "noindex" in hd.get("x-robots-tag", ""), hd)
    check("a link made without a framing site may be framed nowhere", ancestors(hd.get("content-security-policy", "")) == "'none'" and hd.get("x-frame-options") == "DENY", hd)
    check("the page carries no session id, key or account", sid not in body and KEY not in body and "owner@acme.test" not in body)
    c, hd, _ = page("0" * 64); check("a made-up link: 404, framed nowhere", c == 404 and ancestors(hd.get("content-security-policy", "")) == "'none'", (c, hd))
    check("looking at the page opened nothing", psql("select opened_at is null and viewer_hash is null from handoffs") == "t")

    # ---- the two doors do not open each other's links
    r = {}; await viewer(token, {"session": T}, nothing, r, door=""); check("the owner's door does not open a guest link, even for the owner", first(r).get("t") == "error", r["msgs"])
    r = {}; await viewer("0" * 64, {}, nothing, r); check("a made-up guest link is refused", first(r).get("t") == "error", r["msgs"])
    check("neither opened it", psql("select opened_at is null and viewer_hash is null from handoffs") == "t")

    # ---- the first browser gets in, with no account
    r = {}; second = {}; other = {}; got = {}
    async def guest(ws, inbox):
        p = await heard(inbox, lambda m: m.get("t") == "pass", 10); got["pass"] = (p or {}).get("pass")
        ready = await heard(inbox, lambda m: m.get("t") == "ready", 10)
        check("the first browser to open the link gets in without signing in, and is given a pass", bool(got["pass"]) and ready is not None, inbox["msgs"][:2])
        check("it is shown the reason, the maker's label and the page", ready and ready["reason"] == "Sign in to Acme" and ready["label"] == "Northwind Assistant" and ready["url"] == SITE + "/login", ready)
        check("the pass is stored only as a hash", psql(f"select count(*) from handoffs where viewer_hash='{got['pass']}'") == "0" and psql("select viewer_hash is not null and opened_at is not null from handoffs") == "t")
        await viewer(token, {}, nothing, second)                       # another browser, by the same link
        fields = await heard(inbox, lambda m: m.get("t") == "fields" and len(m["list"]) >= 2, 8)
        e, p = fields["list"][0], fields["list"][1]
        async def tap(f):
            x, y = f["x"] + f["w"] / 2, f["y"] + f["h"] / 2
            await ws.send(json.dumps({"t": "touch", "p": "start", "x": x, "y": y})); await ws.send(json.dumps({"t": "touch", "p": "end", "x": x, "y": y}))
        inbox["msgs"].clear(); await tap(e); await heard(inbox, lambda m: m.get("t") == "focus", 6)
        await ws.send(json.dumps({"t": "text", "v": "guest@acme.test"}))
        inbox["msgs"].clear(); await tap(p); await heard(inbox, lambda m: m.get("t") == "focus" and m.get("secret"), 6)
        await ws.send(json.dumps({"t": "text", "v": PW})); await asyncio.sleep(0.4); inbox["msgs"].clear()
        check("with the guest in, the agent is still kept out", look(sid)[0] == 409)
        await ws.send(json.dumps({"t": "key", "k": "Enter"}))
        await heard(inbox, lambda m: m.get("t") == "page", 8); await asyncio.sleep(0.8)
        check("nothing the guest's page was sent contains the password", PW not in json.dumps(inbox["msgs"]))
    await viewer(token, {"screen": PHONE}, guest, r)
    check("a second browser that comes by the same link is turned away, and told why", first(second).get("t") == "error" and first(second).get("message"), second.get("msgs"))
    check("the site got exactly what the guest typed", site.debug()["last"]["attempts"][-1] == PW, site.debug()["last"])
    await asyncio.sleep(0.5)
    r = {}; await viewer(token, {}, nothing, r); check("after the first browser drops, a browser with no pass is still turned away", first(r).get("t") == "error", r["msgs"])
    r = {}; await viewer(token, {"pass": "f" * 64}, nothing, r); check("a made-up pass is turned away", first(r).get("t") == "error", r["msgs"])
    check("the hand-off is still open for the browser it belongs to", status(sid, hid) == "waiting" and look(sid)[0] == 409)

    # ---- that browser comes back, through a restart of the server
    took = a.term(); a.start()
    r = {}
    async def back(ws, inbox):
        ready = await heard(inbox, lambda m: m.get("t") in ("ready", "error"), 30)
        check("after the server restarts, the same browser gets back in with its pass", ready and ready.get("t") == "ready" and ready["label"] == "Northwind Assistant", inbox["msgs"][:2])
        check("and is not given a second pass", not any(m.get("t") == "pass" for m in inbox["msgs"]), inbox["msgs"][:2])
        await viewer(token, {}, nothing, other)
        await ws.send(json.dumps({"t": "done"}))
        end = await heard(inbox, lambda m: m.get("t") == "ended", 15); check("Done ends it", end == {"t": "ended", "outcome": "done"}, end)
    await viewer(token, {"pass": got["pass"], "screen": PHONE}, back, r)
    check("a stranger is still turned away after the restart", first(other).get("t") == "error", other.get("msgs"))
    check("the agent is told it is done", status(sid, hid) == "done")
    s, _, v = look(sid); check("the agent has the session back, on the signed-in page", s == 200 and "Signed in as guest@acme.test" in v.get("text", ""), v)
    http("POST", f"/v1/sessions/{sid}/navigate", {"url": SITE + "/reveal"}, KEY)
    check("a page that prints the password the guest typed: hidden from the agent", "Your password is [hidden]" in look(sid)[2].get("text", ""), look(sid)[2])
    r = {}; await viewer(token, {"pass": got["pass"]}, nothing, r); check("once Done is pressed the link is dead, even for the browser that had it", first(r).get("t") == "error", r["msgs"])
    c, hd, _ = page(token); check("and its page says so before connecting", c == 410, c)
    check("the record says opened and done", psql(f"select opened_at is not null, outcome from handoffs where id='{hid}'") == "t|done")

    # ---- taken back early
    s, _, h = ask(sid, **{"for": "guest"}); hid = h["id"]; token = token_of(h)
    check("a guest link lasts fifteen minutes unless told otherwise", h["open_within_seconds"] == 900, h)
    s, _, v = http("DELETE", f"/v1/sessions/{sid}/handoff?id=someone-elses", tok=KEY); check("ending a hand-off by the wrong id ends nothing", s == 404 and look(sid)[0] == 409, (s, v))
    r = {}
    async def interrupted(ws, inbox):
        await heard(inbox, lambda m: m.get("t") == "ready", 10)
        s, _, v = http("DELETE", f"/v1/sessions/{sid}/handoff", tok=KEY); check("the maker can take a link back", s == 200 and v == {"id": hid, "status": "withdrawn"}, (s, v))
        end = await heard(inbox, lambda m: m.get("t") == "ended", 10); check("a guest who was in is told it ended", end == {"t": "ended", "outcome": "withdrawn"}, end)
    await viewer(token, {}, interrupted, r)
    check("the agent has the session back at once, and is told why", look(sid)[0] == 200 and status(sid, hid) == "withdrawn")
    r = {}; await viewer(token, {}, nothing, r); check("the link that was taken back no longer opens", first(r).get("t") == "error", r["msgs"])
    check("there is nothing left to take back", http("DELETE", f"/v1/sessions/{sid}/handoff", tok=KEY)[0] == 404)
    s, _, h = ask(sid); check("the ordinary hand-off is unchanged: a link on the site, for the owner", s == 201 and h["url"].startswith(a.site_url + "/handoff/") and "for" not in h, h)
    r = {}; await viewer(token_of(h), {}, nothing, r, door=""); check("and it still asks a stranger to sign in", first(r) == {"t": "signin"}, r["msgs"])
    r = {}; await viewer(token_of(h), {}, nothing, r); check("and the guest door does not open it", first(r).get("t") == "error", r["msgs"])
    check("the owner's link can be taken back too", http("DELETE", f"/v1/sessions/{sid}/handoff", tok=KEY)[0] == 200)

    # ---- the session closes under it
    s, _, h = ask(sid, **{"for": "guest"}); hid = h["id"]; token = token_of(h)
    http("DELETE", f"/v1/sessions/{sid}", tok=KEY)
    r = {}; await viewer(token, {}, nothing, r); check("closing the session kills the link", first(r).get("t") == "error" and psql(f"select outcome from handoffs where id='{hid}'") == "session closed", r["msgs"])

    # ---- the MCP tool
    sid = session()
    t, err = a.tool("handoff", {"session_id": sid, "for": "guest", "label": "Northwind", "embed_origins": ["https://app.northwind.example"]}, KEY)
    m = re.search(r"handoff_id: (\S+)\nlink: (\S+)", t); check("the MCP tool makes a guest link too", m and not err and m.group(2).startswith(a.B + "/handoff/g/"), t)
    c, hd, _ = page(m.group(2).rsplit("/", 1)[1]); check("a link made for one site may be framed by that site alone", ancestors(hd.get("content-security-policy", "")) == "https://app.northwind.example" and "x-frame-options" not in hd, hd)
    t, err = a.tool("handoff", {"session_id": sid, "embed_origins": ["https://app.northwind.example"]}, KEY); check("the MCP tool refuses a guest's settings on an ordinary hand-off", err, t)
    http("DELETE", f"/v1/sessions/{sid}", tok=KEY)

    # ---- time
    a.restart(TRASED_IDLE_SECONDS="4")
    sid = session(); s, _, h = ask(sid, **{"for": "guest", "expires_in": 14}); hid = h["id"]; token = token_of(h)
    quiet = session("/", key=KEY2)                                         # a session nobody calls and nobody is waited on for
    time.sleep(9)
    check("a session nobody calls is closed for idleness as before", http("GET", f"/v1/sessions/{quiet}", tok=KEY2)[0] == 404)
    check("a session waiting on a guest is kept, though nobody has called it", psql(f"select ended_at is null from handoffs where id='{hid}'") == "t" and psql(f"select count(*) from live_sessions where id='{sid}'") == "1")
    time.sleep(11)
    check("a guest link nobody opened in time ends by itself", psql(f"select outcome from handoffs where id='{hid}'") == "expired")
    r = {}; await viewer(token, {}, nothing, r); check("and no longer opens", first(r).get("t") == "error", r["msgs"])
    a.restart(TRASED_HANDOFF_CONTROL_SECONDS="3")
    sid = session(); s, _, h = ask(sid, **{"for": "guest"}); hid = h["id"]; token = token_of(h)
    async def linger(ws, inbox):
        await heard(inbox, lambda m: m.get("t") == "ready", 10); end = await heard(inbox, lambda m: m.get("t") == "ended", 8); check("a guest who takes too long is timed out", end == {"t": "ended", "outcome": "expired"}, end)
    r = {}; await viewer(token, {}, linger, r)
    check("and the agent gets the session back", look(sid)[0] == 200 and status(sid, hid) == "expired")
    http("DELETE", f"/v1/sessions/{sid}", tok=KEY)
    a.restart()

asyncio.run(main())

# ---- the page itself, as a guest's browser shows it: alone, then inside another site's frame
IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1"
def ctx(browser, phone):
    return guard(browser.new_context(**(dict(viewport={"width": 390, "height": 844}, device_scale_factor=3, is_mobile=True, has_touch=True, user_agent=IPHONE) if phone else dict(viewport={"width": 1280, "height": 800}))))
def phase(p, want, secs=15):
    try: p.wait_for_selector(f"main[data-handoff={want}]", timeout=secs * 1000); return True
    except Exception: return False
def rects(browser, path, box, phone):
    c = guard(browser.new_context(viewport={"width": int(box["width"]), "height": int(box["height"])}, **(dict(device_scale_factor=2, is_mobile=True, has_touch=True) if phone else {})))
    p = c.new_page(); p.goto(site.local + path)
    out = p.evaluate("()=>Object.fromEntries([...document.querySelectorAll('input:not([type=hidden]),button')].map(e=>{const r=e.getBoundingClientRect();return [e.name||e.id||e.textContent.trim(),{x:r.x+r.width/2,y:r.y+r.height/2}]}))")
    c.close(); return out
def press(p, frame=None):
    """The person presses the one button on the start screen."""
    where = frame or p
    where.wait_for_selector("main[data-handoff=start]", timeout=10000); where.locator("[data-testid=start]").click()
def bound(hid): return psql(f"select viewer_hash is not null from handoffs where id='{hid}'") == "t"
def painted(p): p.wait_for_function("()=>{const c=document.querySelector('canvas');return c && c.width>300 && c.getContext('2d').getImageData(c.width/2|0,40,1,1).data[3]===255}", timeout=10000)

PARENT = """<!doctype html><meta name=viewport content="width=device-width, initial-scale=1"><title>Northwind</title>
<body style="margin:0;font:16px system-ui;background:#f4f1ea"><h1 style="margin:0;padding:14px 16px;font-size:18px">Northwind: connect your account</h1>
<iframe id=f style="display:block;border:0;width:100%;height:calc(100vh - 50px)"></iframe>
<script>window.msgs=[];addEventListener('message',e=>msgs.push({origin:e.origin,data:e.data}));document.getElementById('f').src=new URLSearchParams(location.search).get('u')</script>"""
class Parent(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200); self.send_header("Content-Type", "text/html"); self.end_headers(); self.wfile.write(PARENT.encode())
    def log_message(self, *a): pass
def host_site():
    port = free_port(); srv = ThreadingHTTPServer(("127.0.0.1", port), Parent); threading.Thread(target=srv.serve_forever, daemon=True).start(); return f"http://localhost:{port}"
ALLOWED = host_site(); STRANGER = host_site()

pw = sync_playwright().start(); b = pw.chromium.launch(channel="chromium")
# -- alone, on a phone
sid = session(); s, _, h = ask(sid, **{"for": "guest", "reason": "Sign in to Acme so Northwind can fetch your invoices", "label": "Northwind Assistant"}); hid = h["id"]; link = h["url"]
# A link checker or preview: a browser that loads the page and runs its scripts, and presses nothing.
pc = guard(b.new_context()); scanner = pc.new_page(); scanner.goto(link); time.sleep(2.5)
check("a browser that loads the link and runs it without pressing anything sees the start screen", scanner.locator("main[data-handoff=start]").count() == 1, scanner.content()[:200])
scanner.reload(); time.sleep(1.0); pc.close()
check("loading the link, any number of times, claims nothing and opens nothing", not bound(hid) and psql(f"select opened_at is null from handoffs where id='{hid}'") == "t")
check("and the agent's hand-off is still waiting", status(sid, hid) == "waiting")
c = ctx(b, True); p = c.new_page(); errors = []; p.on("pageerror", lambda e: errors.append(str(e))); p.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
p.goto(link); p.wait_for_selector("main[data-handoff=start]", timeout=10000)
check("the start screen names the site, says what is asked, and offers one button", p.inner_text("[data-testid=start-site]").strip().startswith(site.host) and "invoices" in p.inner_text("main") and "Northwind Assistant" in p.inner_text("header") and p.locator("button").count() == 1, p.inner_text("main"))
check("the start screen claims nothing", not bound(hid))
shot(p, "handoff_guest-00-phone-start")
press(p)
check("pressing the button opens the live browser, with no sign-in on the way", phase(p, "live") and p.url == link, p.url)
check("and claims the link for this browser", bound(hid))
painted(p)
check("the bar names the real site and what the maker asked for", p.inner_text("[data-testid=site]").startswith(site.host) and "invoices" in p.inner_text("[data-testid=reason]"), p.inner_text("header"))
check("the page links nowhere: no way from it into an account or a dashboard", p.locator("a[href]").count() == 0)
box = p.locator("canvas").bounding_box(); view = p.viewport_size
check("the picture fills the phone's width between the bars", abs(box["width"] - view["width"]) < 1 and box["height"] > view["height"] * 0.7, box)
shot(p, "handoff_guest-01-phone-live")
at = rects(b, "/login", box, True)
p.touchscreen.tap(box["x"] + at["email"]["x"], box["y"] + at["email"]["y"]); p.keyboard.type("guest@acme.test", delay=15)
p.touchscreen.tap(box["x"] + at["password"]["x"], box["y"] + at["password"]["y"]); p.keyboard.type(PW, delay=15)
shot(p, "handoff_guest-02-phone-typing")
c2 = ctx(b, True); p2 = c2.new_page(); p2.goto(link); press(p2)
check("after the press, a second phone that opens the same link and presses is turned away, and told why", phase(p2, "refused") and bool(p2.inner_text("[data-testid=refused]").strip()), p2.inner_text("main") if p2.locator("main").count() else "")
shot(p2, "handoff_guest-03-phone-second-browser"); c2.close()
p.reload(); check("the guest's own tab comes back after a reload, straight to the browser", phase(p, "live") and p.locator("main[data-handoff=start]").count() == 0, p.get_attribute("main", "data-handoff"))
painted(p); box = p.locator("canvas").bounding_box(); n = len(site.debug()["last"]["attempts"])
# The site's own sign-in button: what was typed before the reload is still in the page.
p.touchscreen.tap(box["x"] + at["go"]["x"], box["y"] + at["go"]["y"])
check("the site got exactly the password the guest typed", until(lambda: site.debug()["last"]["attempts"][n:] == [PW], 8), site.debug()["last"]["attempts"])
time.sleep(1.0); p.get_by_role("button", name="Done").tap()
check("Done ends it, and the page says so", phase(p, "ended") and bool(p.inner_text("[data-testid=ended]").strip()), p.inner_text("main"))
shot(p, "handoff_guest-04-phone-done")
check("the agent is told, and is back on a signed-in page", until(lambda: status(sid, hid) == "done", 10) and "Signed in as guest@acme.test" in json.dumps(look(sid)[2]))
check("no script errors on the guest's phone, and nothing its policy had to block", errors == [], errors)
p.reload(); check("the used link shows a plain ending", phase(p, "refused"), p.inner_text("body")[:200]); shot(p, "handoff_guest-05-phone-used-link")
c.close(); http("DELETE", f"/v1/sessions/{sid}", tok=KEY)

# -- loaded in one browser and never pressed: another browser can still take it; and one nobody presses runs out
sid = session(); s, _, h = ask(sid, **{"for": "guest"}); hid = h["id"]; link = h["url"]
c = ctx(b, False); first_look = c.new_page(); first_look.goto(link); first_look.wait_for_selector("main[data-handoff=start]", timeout=10000)
shot(first_look, "handoff_guest-00b-desktop-start")
c2 = ctx(b, True); p2 = c2.new_page(); p2.goto(link); press(p2)
check("a link loaded in one browser but never pressed can still be opened by another browser", phase(p2, "live") and bound(hid), p2.get_attribute("main", "data-handoff"))
first_look.locator("[data-testid=start]").click()
check("the browser that only looked is turned away when it presses later", phase(first_look, "refused"), first_look.inner_text("main"))
c.close(); c2.close(); http("DELETE", f"/v1/sessions/{sid}", tok=KEY)
sid = session(); s, _, h = ask(sid, **{"for": "guest", "expires_in": 12}); hid = h["id"]; link = h["url"]
c = ctx(b, True); p = c.new_page(); p.goto(link); p.wait_for_selector("main[data-handoff=start]", timeout=10000)
check("until it is pressed, the link waits as long as it was given", until(lambda: psql(f"select outcome from handoffs where id='{hid}'") == "expired", 25))
press(p); check("a link nobody pressed in time has ended when it is pressed", phase(p, "refused"), p.inner_text("main"))
p.reload(); check("and its page says so before anything is pressed", p.locator("[data-testid=refused]").count() == 1, p.inner_text("body")[:200])
c.close(); http("DELETE", f"/v1/sessions/{sid}", tok=KEY)

# -- inside the maker's own page
sid = session(); s, _, h = ask(sid, **{"for": "guest", "reason": "Sign in to Acme", "label": "Northwind Assistant", "embed_origins": [ALLOWED]}); hid = h["id"]; link = h["url"]
plain_sid = session(key=KEY2); plain_link = http("POST", f"/v1/sessions/{plain_sid}/handoff", {"for": "guest"}, KEY2)[2]["url"]
def frame_of(p): return next((f for f in p.frames if f != p.main_frame), None)
def in_frame(p, want, secs=12):
    f = frame_of(p)
    try: f.wait_for_selector(f"main[data-handoff={want}]", timeout=secs * 1000); return True
    except Exception: return False
c = ctx(b, False); errors = []
ps = c.new_page(); ps.goto(STRANGER + "/?u=" + link); time.sleep(1.5)
check("a site the link did not name can't show it in a frame", not in_frame(ps, "live", 2) and frame_of(ps).locator("canvas").count() == 0, frame_of(ps).url)
check("and hears nothing about it", ps.evaluate("msgs") == [], ps.evaluate("msgs"))
check("being refused a frame did not use the link up", psql(f"select viewer_hash is null from handoffs where id='{hid}'") == "t")
pn = c.new_page(); pn.goto(ALLOWED + "/?u=" + plain_link); time.sleep(1.5)
check("a link made without a framing site can't be framed even by a site that frames others", not in_frame(pn, "live", 2) and frame_of(pn).locator("canvas").count() == 0, frame_of(pn).url)
ps.close(); pn.close()
p = c.new_page(); p.on("pageerror", lambda e: errors.append(str(e))); p.goto(ALLOWED + "/?u=" + link)
check("the site the link named shows the start screen in its own page", in_frame(p, "start"), frame_of(p).url)
shown = until(lambda: [m for m in p.evaluate("msgs") if m["data"].get("source") == "trased"], 5)
check("the page that frames it is told the link is shown, and nothing is claimed", shown and shown[0]["data"]["state"] == "shown" and not bound(hid), shown)
shot(p, "handoff_guest-05b-desktop-framed-start")
press(p, frame_of(p))
check("pressing inside the frame shows the live browser", in_frame(p, "live"), frame_of(p).url)
f = frame_of(p); f.wait_for_function("()=>{const c=document.querySelector('canvas');return c && c.width>300 && c.getContext('2d').getImageData(c.width/2|0,40,1,1).data[3]===255}", timeout=10000)
heard_open = until(lambda: [m for m in p.evaluate("msgs") if m["data"].get("source") == "trased" and m["data"]["state"] == "opened"], 5)
check("the page that frames it is told the browser was opened, by the API's own origin", heard_open and heard_open[0] == {"origin": a.B, "data": {"source": "trased", "type": "handoff", "state": "opened"}}, heard_open)
shot(p, "handoff_guest-06-desktop-framed")
box = f.locator("canvas").bounding_box(); at = rects(b, "/login", box, False)
n = len(site.debug()["last"]["attempts"])
p.mouse.click(box["x"] + at["email"]["x"], box["y"] + at["email"]["y"]); time.sleep(0.4); p.keyboard.type("framed@acme.test", delay=15)
p.mouse.click(box["x"] + at["password"]["x"], box["y"] + at["password"]["y"]); time.sleep(0.4); p.keyboard.type(PW2, delay=15); time.sleep(0.3); shot(p, "handoff_guest-06b-desktop-framed-typed"); p.keyboard.press("Enter")
check("typing inside the frame reaches the site", until(lambda: site.debug()["last"]["attempts"][n:] == [PW2], 8), site.debug()["last"]["attempts"])
time.sleep(1.0); f.get_by_role("button", name="Done").click()
check("Done inside the frame ends it", in_frame(p, "ended"))
said = until(lambda: [m["data"]["state"] for m in p.evaluate("msgs") if m["data"].get("source") == "trased" and m["data"]["state"] not in ("shown", "opened")], 5)
check("and the page that frames it is told it is done", said == ["done"], p.evaluate("msgs"))
shot(p, "handoff_guest-07-desktop-framed-done")
check("the agent is told too", until(lambda: status(sid, hid) == "done", 10))
check("no script errors in the frame's page", errors == [], errors)
c.close()
# -- framed, on a phone
s, _, h = ask(sid, **{"for": "guest", "reason": "Approve the sign-in", "label": "Northwind Assistant", "embed_origins": [ALLOWED]})
c = ctx(b, True); p = c.new_page(); p.goto(ALLOWED + "/?u=" + h["url"])
in_frame(p, "start"); time.sleep(0.5); shot(p, "handoff_guest-08a-phone-framed-start"); press(p, frame_of(p))
check("framed on a phone, the browser comes up after the press", in_frame(p, "live")); time.sleep(1.2); shot(p, "handoff_guest-08-phone-framed")
http("DELETE", f"/v1/sessions/{sid}/handoff", tok=KEY)
check("a link taken back while framed tells the page that frames it", until(lambda: "withdrawn" in [m["data"].get("state") for m in p.evaluate("msgs")], 8), p.evaluate("msgs"))
c.close(); b.close(); pw.stop()
http("DELETE", f"/v1/sessions/{sid}", tok=KEY); http("DELETE", f"/v1/sessions/{plain_sid}", tok=KEY2)

check("the passwords the guests typed are in none of the responses the agent's side got", not a.leaks(PW, PW2), a.leaks(PW, PW2))
log = open(LOG).read()
check("nor in the API's log", PW not in log and PW2 not in log)
check("no guest link or pass is in the API's log", not re.search(r"/handoff/g/[0-9a-f]{64}", log) and not re.search(r"\b[0-9a-f]{64}\b", log), re.findall(r".{60}[0-9a-f]{64}", log)[:2])
d = subprocess.run(["pg_dump", "-h", PGHOST, "-p", PGPORT, "-U", PGUSER, a.db], capture_output=True).stdout; check("nor are the passwords in the database", PW.encode() not in d and PW2.encode() not in d)
finish()
