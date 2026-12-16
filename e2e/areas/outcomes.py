"""Each session keeps a trail of what it did and how each step went, so the admin page can tell
a session that worked from one that was blocked or kept failing.

The trail keeps a page's host and path only: never a query string, what a page said, what was
typed or a password.
"""
import os, sys, json
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *

ensure_services(); build(); container(1); site = Site()
a = Api(fresh_db("trased_e2e_outcomes"), TRASED_ADMIN_EMAILS="owner@acme.test").start()
T = a.signin("owner@acme.test"); KEY, _ = a.user_key(T)
OTHER_T = a.signin("someone@acme.test")

def events(sid):
    raw = a.psql(f"select coalesce(json_agg(e order by e.id), '[]') from (select id, kind, page, result, status, detail from session_events where session_id = '{sid}') e")
    return json.loads(raw or "[]")

def detail(sid, tok=None):
    return a.http("GET", f"/api/admin/sessions/{sid}", tok=tok or T)

def outcome(sid):
    """The outcome the admin page shows, once the trail has caught up."""
    got = {}
    def ready():
        code, d = detail(sid)
        got["d"] = d
        return code == 200 and d.get("outcome") is not None
    until(ready, 10)
    return (got.get("d") or {}).get("outcome") or {}

def blob(sid): return a.psql(f"select coalesce(string_agg(coalesce(page,'') || ' ' || coalesce(detail,'') || ' ' || kind || ' ' || result, ' | '), '') from session_events where session_id = '{sid}'")

# ---- a session that does its job
s = S(a, KEY, site.url + "/plain")
s.type("Note", "typed-secret-4417")
s.click("Press me")
s.nav(site.url + "/got?token=qs-secret-8812&email=x")
s.look(); s.md()
s.close()
o = outcome(s.id)
check("a session that opened pages and acted worked", o.get("label") == "Worked", o)
ev = events(s.id)
kinds = [e["kind"] for e in ev]
check("its first step is the open, with the page's status", kinds[:1] == ["open"] and ev[0]["status"] == 200 and ev[0]["page"] == f"{site.host}/plain", ev[:1])
check("the type and the click are recorded as done", any(e["kind"] == "type" and e["result"] == "ok" for e in ev) and any(e["kind"] == "click" and e["result"] == "ok" for e in ev), kinds)
check("reads of the page are recorded as reads", "look" in kinds and "read" in kinds, kinds)
b = blob(s.id)
check("the typed text is not in the trail", "typed-secret-4417" not in b, b[:300])
check("the query string is not in the trail", "qs-secret-8812" not in b and "token=" not in b and "?" not in b, b[:300])
check("the page went to is kept as host and path", any(e["page"] == f"{site.host}/got" for e in ev), [e["page"] for e in ev])

# ---- blocked by an HTTP refusal
s = S(a, KEY, site.url + "/forbidden"); s.close()
o = outcome(s.id)
check("a session whose page answered 403 was blocked, and says where", o.get("label") == "Blocked" and site.host.split(":")[0] in (o.get("detail") or "") and "403" in (o.get("detail") or ""), o)

# ---- blocked by a challenge page, after a page that worked
s = S(a, KEY, site.url + "/plain"); s.nav(site.url + "/challenge"); s.close()
o = outcome(s.id)
check("a session that ended on a challenge page was blocked by it", o.get("label") == "Blocked" and "Cloudflare challenge" in (o.get("detail") or ""), o)

# ---- blocked by a captcha frame
s = S(a, KEY, site.url + "/captcha"); s.close()
o = outcome(s.id)
check("a session on a page with a visible captcha was blocked by it", o.get("label") == "Blocked" and "hCaptcha" in (o.get("detail") or ""), o)

# ---- a block it got past stops counting
s = S(a, KEY, site.url + "/challenge"); s.nav(site.url + "/plain"); s.close()
o = outcome(s.id)
check("a session that moved on from a blocked page to one that loaded is not blocked", o.get("label") == "Worked", o)

# ---- refused actions, and a session that mostly failed
s = S(a, KEY, site.url + "/plain")
r = s.act(action="click", id=9999)
check("a click on a control that is not there is refused", isinstance(r, dict) and r.get("ok") is False, r)
s.act(action="type", id=9998, text="x"); s.act(action="click", id=9997)
s.close()
ev = events(s.id)
check("a refused click is recorded with why", any(e["kind"] == "click" and e["result"] == "refused" and e["detail"] == "gone" for e in ev), ev)
o = outcome(s.id)
check("a session whose actions were mostly refused shows errors", o.get("label") == "Errors", o)

# ---- a login with nothing saved
s = S(a, KEY, site.url + "/login")
r = s.login(action="fill")
s.close()
ev = events(s.id)
check("a login with nothing saved is recorded as none saved", any(e["kind"] == "login" and e["result"] == "refused" and e["detail"] == "none saved" for e in ev), ev)
check("the login step carries no link, address or secret", all("http" not in (e["detail"] or "") for e in ev if e["kind"] == "login"), ev)

# ---- a hand-off
s = S(a, KEY, site.url + "/plain")
code, h = a.http("POST", f"/v1/sessions/{s.id}/handoff", {"reason": "Sign in"}, KEY)
check("a hand-off starts", code == 201, (code, h))
a.http("DELETE", f"/v1/sessions/{s.id}/handoff", tok=KEY)
s.close()
until(lambda: len([e for e in events(s.id) if e["kind"] == "handoff"]) >= 2, 10)
hs = [e["result"] for e in events(s.id) if e["kind"] == "handoff"]
check("a hand-off is recorded when it starts and when it ends", hs[:1] == ["started"] and hs[-1:] == ["withdrawn"], hs)
o = outcome(s.id)
check("a session whose last hand-off was not finished says so", o.get("label") == "Handed off" and o.get("detail") == "withdrawn", o)

# ---- the cap
s = S(a, KEY, site.url + "/plain")
until(lambda: len(events(s.id)) >= 1, 10)
a.psql(f"insert into session_events (session_id, kind, page, result) select '{s.id}', 'look', 'x/', 'ok' from generate_series(1, 498)")
for _ in range(4): s.act(action="scroll", direction="down")
s.close()
until(lambda: False, 2)
n = int(a.psql(f"select count(*) from session_events where session_id = '{s.id}'"))
check("a session's trail stops at 500 steps", n == 500, n)
code, d = detail(s.id)
check("the admin page says the trail was cut short", code == 200 and d.get("capped") is True, d.get("capped"))

# ---- the admin pages
code, d = detail("no-such-session")
check("an unknown session is not found", code == 404, code)
code, _ = detail(s.id, OTHER_T)
check("a session's trail is for admins only", code == 404, code)
code, o = a.http("GET", "/api/admin/overview", tok=T)
rows = {r["id"]: r for r in o.get("sessions", [])}
check("the admin sessions list carries each session's outcome", code == 200 and all("outcome" in r for r in rows.values()) and any((r.get("outcome") or {}).get("label") == "Blocked" for r in rows.values()), [r.get("outcome") for r in list(rows.values())[:3]])
oc = o.get("outcomes") or {}
check("the overview counts today's sessions by outcome", (oc.get("today") or {}).get("Blocked", 0) >= 3 and (oc.get("today") or {}).get("Worked", 0) >= 1, oc.get("today"))
check("the overview lists the sites that blocked agents", any(h["host"] == site.host for h in oc.get("blocking_hosts", [])), oc.get("blocking_hosts"))
code, act = a.http("GET", "/api/activity", tok=T)
check("an account's own sessions carry the outcome too", code == 200 and any((r.get("outcome") or {}).get("label") == "Blocked" for r in act.get("sessions", [])), code)

# ---- the admin pages in a real browser: the list opens a session's own page, and back returns to it
from playwright.sync_api import sync_playwright
WEB = serve_site(a); SHOTS = os.environ.get("E2E_OUTCOME_SHOTS")
pw = sync_playwright().start(); br = pw.chromium.launch(channel="chromium")
ctx = guard(br.new_context(viewport={"width": 1440, "height": 900})); pg = ctx.new_page()
pg.goto(WEB + "/login"); pg.evaluate(f"localStorage.setItem('trased_session', {json.dumps(T)})")
pg.goto(WEB + "/admin/sessions"); pg.wait_for_load_state("networkidle"); pg.wait_for_timeout(300)
check("the admin sessions table has an outcome for each row", pg.get_by_role("columnheader", name="Outcome").count() == 1 and pg.locator("tbody tr").count() >= 6, pg.locator("tbody tr").count())
if SHOTS: pg.screenshot(path=f"{SHOTS}/admin-sessions.png", full_page=True)
blocked = pg.locator("tbody tr", has_text="Blocked").first
with ctx.expect_page() as popup:
    blocked.locator("a[target=_blank]").click()
check("the address in a row still opens the site in a new tab", popup.value.url.startswith(site.url), popup.value.url)
popup.value.close()
check("and leaves the list where it was", pg.url == WEB + "/admin/sessions", pg.url)
pg.mouse.wheel(0, 300); pg.wait_for_timeout(200)
blocked.locator("td").first.click()
pg.wait_for_url("**/admin/sessions/*", timeout=8000); pg.wait_for_load_state("networkidle"); pg.wait_for_timeout(300)
main = pg.inner_text("main")
check("clicking a row opens that session's own page, with its outcome and its steps", "Blocked" in main and pg.get_by_role("columnheader", name="Step").count() == 1 and pg.locator("tbody tr").count() >= 1, main[:300])
if SHOTS: pg.screenshot(path=f"{SHOTS}/admin-session.png", full_page=True)
pg.get_by_role("button", name="Sessions").first.click()
pg.wait_for_url(WEB + "/admin/sessions", timeout=8000)
check("back returns to the sessions list", pg.url == WEB + "/admin/sessions", pg.url)
worked = [r for r in rows.values() if (r.get("outcome") or {}).get("label") == "Worked"]
if SHOTS and worked:
    pg.goto(WEB + "/admin/sessions/" + worked[-1]["id"]); pg.wait_for_load_state("networkidle"); pg.wait_for_timeout(300)
    pg.screenshot(path=f"{SHOTS}/admin-session-worked.png", full_page=True)
    pg.goto(WEB + "/admin"); pg.wait_for_load_state("networkidle"); pg.wait_for_timeout(300)
    pg.locator("#outcomes").scroll_into_view_if_needed(); pg.screenshot(path=f"{SHOTS}/admin-overview.png", full_page=True)
br.close(); pw.stop()
finish()
