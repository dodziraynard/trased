"""The homepage demo: a visitor with no account runs one of a few fixed tasks in a real browser.

These checks cover that each task runs to its result while the page streams the picture and the
agent's text, that the visitor can name a task and nothing else, that runs are few and short, that a
demo browser loads documents from its task's own site only (by link, script, redirect, new tab or
frame), that taking over pauses the script and Done lets it carry on, and that no account or API key
can reach a demo session or is charged for one.
"""
import asyncio, json, os, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *

# A second site, which the demo's browsers may reach on the network but must not load.
AWAY_PORT = port_for("E2E_SANDBOX_PORT"); HITS = []
class Away(BaseHTTPRequestHandler):
    def do_GET(self):
        HITS.append(self.path); self.send_response(200); self.send_header("Content-Type", "text/html"); self.end_headers(); self.wfile.write(b"<title>Away</title><p>away</p>")
    def log_message(self, *a): pass
threading.Thread(target=ThreadingHTTPServer(("0.0.0.0", AWAY_PORT), Away).serve_forever, daemon=True).start()
AWAY = f"{HOST_FROM_CONTAINER}:{AWAY_PORT}"
os.environ["E2E_DEMO_OFFSITE"] = f"http://{AWAY}"

DEMO_MAX = 2; LENGTH = 30
ensure_services(); build()
if LAUNCHER:
    container(1, allow=(AWAY,)); BROWSERS = DEMO_MAX + 2
else:
    container(1, allow=(AWAY,)); container(2, allow=(AWAY,)); BROWSERS = 2
site = Site()
a = Api(fresh_db("trased_e2e_demo"), browsers=BROWSERS).start(TRASED_DEMO_TEST_SITE=site.url, TRASED_DEMO_MAX=str(DEMO_MAX), TRASED_DEMO_SECONDS=str(LENGTH))
psql = a.psql
T = a.signin("owner@acme.test"); KEY, _ = a.user_key(T)
SCREEN = {"w": 1280, "h": 800, "scale": 1, "touch": False}


def run(coro):
    return asyncio.run(coro)


async def demo(hello):
    v = View(a, "/api/demo/ws", hello); await v.__aenter__(); return v


async def stop(v):
    try: await v.send(t="stop")
    except Exception: pass
    await asyncio.sleep(0.3); await v.__aexit__()


# ---- the second site is reachable: what keeps the demo off it is the demo's rule

s = S(a, KEY, site.url + "/login"); s.nav(f"http://{AWAY}/control"); s.close()
check("an ordinary session can load the second site", "/control" in HITS, HITS)
HITS.clear()


# ---- each task runs to its result

EXPECT = {"hacker-news": "Practice story 101", "wikipedia": "headless browser is a web browser", "github": "v9.1.0"}

async def each_task():
    for task, words in EXPECT.items():
        v = await demo({"t": "start", "task": task})
        result = await v.heard(lambda m: m.get("t") in ("result", "failed", "error", "busy"), 60)
        steps = [m for m in v.msgs if m.get("t") == "step"]
        check(f"{task}: the run reaches its result", bool(result) and result.get("t") == "result" and words in result.get("result", ""), result)
        check(f"{task}: each step carries the page text with control ids", len(steps) >= 2 and all("[" in m.get("text", "") for m in steps), [m.get("call") for m in steps])
        check(f"{task}: the picture streams", v.frames > 0, v.frames)
        check(f"{task}: the result comes with the same steps as MCP calls and curl", bool(result) and result.get("mcp") and result.get("curl") and result["mcp"][0].startswith("open") and len(result["mcp"]) == len(steps), result)
        await stop(v)
run(each_task())
time.sleep(1)
rows = psql("select via || ',' || api_key_id || ',' || coalesce(end_reason, 'open') from browser_sessions where via = 'demo' order by started_at")
check("each run is recorded as a demo, under no key, and closed when the visitor stops", rows.split("\n") == ["demo,demo,demo_done"] * 3, rows)
check("the second site was never loaded, not even in a frame", HITS == [], HITS)


# ---- a visitor names a task and nothing else

async def refused():
    out = []
    for hello in ({"t": "start", "task": "nope"}, {"t": "start", "task": "github", "url": f"http://{AWAY}/asked"}, {"t": "start", "url": f"http://{AWAY}/asked"}, {"t": "open", "task": "github"}):
        v = await demo(hello)
        m = await v.heard(lambda m: m.get("t") in ("error", "started", "starting"), 10)
        out.append((m or {}).get("t")); await v.__aexit__()
    return out
before = psql("select count(*) from browser_sessions")
answers = run(refused())
check("an unknown task, an address, or any other field is refused", answers == ["error"] * 4, answers)
check("a refused request opens no browser", psql("select count(*) from browser_sessions") == before)
check("an address sent with a task is never loaded", not any("asked" in h for h in HITS), HITS)


# ---- few at once, apart from accounts

async def crowd():
    runs = []
    for _ in range(DEMO_MAX):
        v = await demo({"t": "start", "task": "github"}); runs.append(v)
        await v.heard(lambda m: m.get("t") == "started", 40)
    extra = await demo({"t": "start", "task": "github"})
    told = await extra.heard(lambda m: m.get("t") in ("busy", "started", "error"), 20)
    # An account still opens its own session while the demo is full: the demo's share is its own.
    if not LAUNCHER:
        own = (None, None)
    else:
        own = a.http("POST", "/v1/sessions", {"url": site.url + "/login"}, KEY)
    for v in runs + [extra]: await stop(v)
    return (told or {}).get("t"), own
told, own = run(crowd())
check(f"one run more than the demo's {DEMO_MAX} is told every demo browser is busy", told == "busy", told)
if LAUNCHER:
    check("an account opens a session while every demo run is in use", own[0] == 201 and isinstance(own[1], dict), own)
    if isinstance(own[1], dict) and own[1].get("id"): a.http("DELETE", f"/v1/sessions/{own[1]['id']}", tok=KEY)


# ---- short: a run ends at its time even if the visitor stays

async def lingers():
    v = await demo({"t": "start", "task": "github"})
    started = await v.heard(lambda m: m.get("t") == "started", 40); t0 = time.time()
    ended = await v.heard(lambda m: m.get("t") == "ended", LENGTH + 20)
    took = time.time() - t0
    await asyncio.sleep(1.5); closed = v.closed; await v.__aexit__()
    return started, ended, took, closed
started, ended, took, closed = run(lingers())
check("a run says how long it has", bool(started) and started.get("seconds") == LENGTH, started)
check("a run ends at its time with the visitor still there", bool(ended) and ended.get("reason") == "time" and took < LENGTH + 8, (ended, took))
check("and its connection closes", closed)
time.sleep(1)
check("its browser is closed and recorded as timed out", psql("select end_reason from browser_sessions where via = 'demo' order by started_at desc limit 1") == "demo_time")
check("no demo browser is left open", psql("select count(*) from browser_sessions where via = 'demo' and ended_at is null") == "0")


# ---- taking over pauses the script; Done lets it carry on

async def take_over_mid_run():
    v = await demo({"t": "start", "task": "wikipedia"})
    await v.heard(lambda m: m.get("t") == "step", 40)
    await v.send(t="takeover")
    pass_ = await v.heard(lambda m: m.get("t") == "takeover", 10)
    n0 = len([m for m in v.msgs if m.get("t") == "step"])
    view = View(a, "/api/demo/live", {"pass": (pass_ or {}).get("pass", ""), "screen": SCREEN}); await view.__aenter__()
    ready = await view.heard(lambda m: m.get("t") == "ready", 15)
    await asyncio.sleep(4)
    n1 = len([m for m in v.msgs if m.get("t") == "step"])
    again = View(a, "/api/demo/live", {"pass": (pass_ or {}).get("pass", ""), "screen": SCREEN}); await again.__aenter__()
    second = await again.heard(lambda m: m.get("t") in ("ready", "error"), 10); await again.__aexit__()
    await view.send(t="done")
    resumed = await v.heard(lambda m: m.get("t") == "resumed", 10)
    result = await v.heard(lambda m: m.get("t") == "result", 40)
    await view.__aexit__(); await stop(v)
    return pass_, ready, n0, n1, second, resumed, result
pass_, ready, n0, n1, second, resumed, result = run(take_over_mid_run())
check("take over gives the page a pass to the browser", bool(pass_) and len(pass_.get("pass", "")) == 64 and pass_.get("ws", "").endswith("/api/demo/live"), pass_)
check("the pass opens the browser for the visitor", bool(ready), ready)
check("the script waits while the visitor has the browser", n1 <= n0 + 1, (n0, n1))
check("a pass opens the browser once", bool(second) and second.get("t") == "error", second)
check("Done hands the browser back", bool(resumed) and resumed.get("outcome") == "done", resumed)
check("and the script carries on to its result", bool(result) and "headless browser" in result.get("result", ""), result)


# ---- a demo browser stays on its task's site, however a page tries to leave

TRAPS = {"a link": (320, 200), "a script": (960, 200), "a redirect": (320, 600), "a new tab": (960, 600)}

async def trap(where):
    HITS.clear()
    v = await demo({"t": "start", "task": "hacker-news"})
    await v.heard(lambda m: m.get("t") == "result", 60)
    await v.send(t="takeover"); p = await v.heard(lambda m: m.get("t") == "takeover", 10)
    view = View(a, "/api/demo/live", {"pass": (p or {}).get("pass", ""), "screen": SCREEN}); await view.__aenter__()
    ok = await view.heard(lambda m: m.get("t") == "ready", 15)
    x, y = TRAPS[where]
    blocked = lambda: open(a.log).read().count("tried to load another")
    b0 = blocked()
    await view.send(t="mouse", p="move", x=x, y=y); await view.send(t="mouse", p="down", x=x, y=y); await view.send(t="mouse", p="up", x=x, y=y)
    await asyncio.sleep(4)
    pages = [m.get("url", "") for m in view.msgs if m.get("t") == "page"]
    tried = blocked() > b0
    await view.send(t="done"); await view.__aexit__(); await stop(v)
    return ok, list(HITS), pages, tried
for where in TRAPS:
    ok, hits, pages, tried = run(trap(where))
    check(f"leaving by {where}: the page did try, and was stopped", tried)
    check(f"leaving by {where}: the visitor had the browser", bool(ok), ok)
    check(f"leaving by {where} loads nothing from the other site", hits == [], (hits, pages))
    check(f"leaving by {where}: the page never shows the other site", not any(AWAY in u for u in pages), pages)


# ---- nobody else can reach a demo session, and no account pays for one

async def hold():
    v = await demo({"t": "start", "task": "github"})
    await v.heard(lambda m: m.get("t") == "result", 60)
    return v
async def reach():
    v = await hold()
    sid = psql("select id from browser_sessions where via = 'demo' and ended_at is null limit 1")
    got = a.http("GET", f"/v1/sessions/{sid}", tok=KEY)[0]
    look = a.http("GET", f"/v1/sessions/{sid}/look", tok=KEY)[0]
    login = a.http("POST", f"/v1/sessions/{sid}/login", {"action": "fill"}, KEY)[0]
    cdp = a.http("GET", f"/v1/sessions/{sid}/cdp", tok=KEY)[0]
    closed = a.http("DELETE", f"/v1/sessions/{sid}", tok=KEY)[0]
    still = psql(f"select ended_at is null from browser_sessions where id = '{sid}'")
    live = psql(f"select coalesce(profile_name, '') || '|' || coalesce(connect_hash, '') from live_sessions where id = '{sid}'")
    await stop(v)
    return sid, got, look, login, cdp, closed, still, live
sid, got, look, login, cdp, closed, still, live = run(reach())
check("an API key can't read, look at, sign in on or connect to a demo session", sid and got == 404 and look == 404 and login == 404 and cdp in (401, 404), (got, look, login, cdp))
check("an API key can't close a demo session", closed == 404 and still == "t", (closed, still))
check("a demo session has no profile and no direct connection", live in ("|", ""), live)
listed = json.dumps(a.http("GET", "/api/activity", tok=T)[1])
demo_ids = psql("select id from browser_sessions where via = 'demo'").split()
check("the account's own activity lists none of the demo runs", demo_ids and not any(i in listed for i in demo_ids), listed[:300])
check("no account is charged for a demo run", psql("select count(*) from browser_sessions b join api_keys k on k.id = b.api_key_id where b.via = 'demo'") == "0")


# ---- the box on the homepage, in a real browser

from playwright.sync_api import sync_playwright
web = serve_site(a)
pw = sync_playwright().start(); browser = pw.chromium.launch()
for name, size in (("desktop", {"width": 1440, "height": 900}), ("phone", {"width": 390, "height": 844})):
    ctx = guard(browser.new_context(viewport=size, device_scale_factor=2 if name == "phone" else 1, is_mobile=name == "phone", has_touch=name == "phone"))
    page = ctx.new_page(); page.goto(web + "/#demo"); page.locator("#demo").scroll_into_view_if_needed()
    page.get_by_role("button", name="Top story on Hacker News").click()
    result = page.get_by_test_id("demo-result")
    try: result.wait_for(timeout=60000); shown = result.inner_text()
    except Exception: shown = ""
    stage = page.get_by_test_id("demo-stage").inner_text()[:200]; open_now = psql("select count(*) from browser_sessions where ended_at is null")
    check(f"{name}: picking a task shows its result on the page", "Practice story 101" in shown, (shown[:200], stage, open_now))
    check(f"{name}: the page shows the browser's picture", page.get_by_test_id("demo-frame").count() == 1)
    check(f"{name}: the agent's text is beside it", "[" in page.get_by_test_id("demo-text").inner_text())
    check(f"{name}: the steps are there as code to copy", page.get_by_test_id("demo-code").inner_text().startswith("open"))
    page.locator("#demo").scroll_into_view_if_needed(); page.wait_for_timeout(300)
    print("SHOT " + shot(page, f"demo-{name}"), flush=True)
    page.locator("#demo").screenshot(path=str(WORK / "shots" / f"demo-{name}-section.png"))
    page.get_by_role("button", name="Take over").click()
    took = until(lambda: page.locator("[data-handoff=live]").count() == 1, 20)
    check(f"{name}: take over puts the browser in the visitor's hands", took)
    page.wait_for_timeout(500); page.locator("#demo").screenshot(path=str(WORK / "shots" / f"demo-{name}-takeover.png"))
    check(f"{name}: the visitor is not offered a link to open", page.get_by_test_id("site").is_disabled())
    page.get_by_role("button", name="Done").click()
    back = until(lambda: page.get_by_test_id("demo-frame").count() == 1, 20)
    check(f"{name}: Done gives the browser back to the agent", back)
    ctx.close()
browser.close(); pw.stop()

finish()
