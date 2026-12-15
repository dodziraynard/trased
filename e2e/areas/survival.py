"""Open sessions live through a restart of the server.

A deploy stops the server and starts a new one, and a crash does the same without warning.
These checks cover what an agent with a session open would lose: its page, what it typed, its
control ids, its profile, the secrecy of passwords, a hand-off its person was in the middle
of, and the plan's limits. They also cover the browser letting go when no server comes back.
"""
import asyncio, json, os, re, subprocess, sys, threading, time, urllib.request
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *

GRACE = 30   # seconds a browser keeps a session whose server has gone away, in this area
ensure_services(); build(); container(1, grace=GRACE); container(2, grace=GRACE); site = Site()
DB = fresh_db("trased_e2e_survival")
a = Api(DB, browsers=2).start()
SITE = site.url; OTHER = site.other
db = lambda q: psql(q, DB)
T = a.signin("owner@acme.test"); KEY, _ = a.user_key(T, "agent")
T2 = a.signin("second@acme.test"); KEY2, _ = a.user_key(T2, "agent2")
FREE, _ = a.cli_key("ownerless")
slot_of = lambda sid: db(f"select slot_url from live_sessions where id='{sid}'")
open_browsers = leased_browsers
refused = lambda code: code >= 400

# ---- a polite stop, a crash, and two restarts in a row
s = S(a, KEY, SITE + "/login"); t0 = time.time()
email = s.cid("Email"); r = s.act(action="type", id=email, text="dana@acme.test"); check("an agent types into a page", r.get("ok") is True, r)
first = s.look(); before = first["text"]; size = s.info()[1].get("viewport")
check("an open session is written down with its page, ready to be picked up", db("select target_id is not null, driver is not null, restorable from live_sessions") == "t|t|t", db("select * from live_sessions"))
took = a.term(); check("told to stop, the server stops without hanging the deploy", took < 10, took)
check("the browser is left running when the server stops", open_browsers() == 1)
check("the session is left for the next run to pick up", db("select driver is null from live_sessions") == "t" and db("select count(*) from api_instances") == "0", db("select * from api_instances"))
check("its usage record stays open across the stop", db("select ended_at is null from browser_sessions") == "t")
a.start()
c, v = s.look_full(); check("after a restart the same session id still answers", c == 200 and isinstance(v, dict), (c, v))
check("the first reply after a restart tells the agent something happened", new_notes(v, first), v.get("notes"))
restart_only = new_notes(v, first)
check("what the agent typed is still in the field", values(v.get("text", "")).get("Email") == "dana@acme.test", v.get("text"))
check("the control ids the agent already holds still work", s.cid("Email", v["text"]) == email and v["text"] == before, (v["text"], before))
v2 = s.look(); check("the agent is told about a restart once", not new_notes(v2, first), v2.get("notes"))
r = s.act(action="type", id=email, text="again@acme.test"); check("typing works after a restart, with the old id", r.get("ok") is True and "again@acme.test" in s.text(), r)
r = s.nav(SITE + "/signup"); check("navigating works after a restart", "Sign up" in json.dumps(r), r)
c, png = s.shot(); check("a screenshot works after a restart", c == 200 and png[:4] == b"\x89PNG", c)
m = s.md(); check("reading the page works after a restart", "Sign up" in m.get("markdown", ""), m)
r = s.click("Create account"); check("clicking works after a restart", r.get("ok") is True, r)
c, i = s.info(); check("the window keeps the size it was opened with", c == 200 and i.get("viewport") == size, (i, size))
check("a restart does not take a second browser", open_browsers() == 1, (browser_health(1), browser_health(2)))

a.kill(); a.start()
c, v = s.look_full()
check("after a crash the session answers once the dead run is seen to be gone", c == 200 and "Sign up" in json.dumps(v), (c, v))
check("and the agent is told", new_notes(v, first), v.get("notes"))
a.term(); a.start(); a.term(); a.start()
c, v = s.look_full(); check("a session lives through two restarts in a row", c == 200, (c, v))
a.http("GET", "/v1/sessions/nosuchsession00/look", tok=KEY); t = time.time(); c, v = a.http("GET", "/v1/sessions/nosuchsession01/look", tok=KEY)
check("an id that never existed is refused without a wait", c == 404 and time.time() - t < 2, (c, time.time() - t))
c, v = a.http("GET", f"/v1/sessions/{s.id}/look", tok=KEY2); check("another account's key still can't reach the session after restarts", c == 404, (c, v))
check("the session closes", s.close() == 204)
wall = time.time() - t0; row = db("select round(extract(epoch from (ended_at-started_at))::numeric,1), end_reason from browser_sessions"); length = float(row.split("|")[0])
check("usage is one unbroken length from open to close, however many restarts", abs(length - wall) < 3 and row.endswith("closed") and db("select count(*) from browser_sessions") == "1", (row, wall))
check("nothing about a closed session is left written down", db("select count(*) from live_sessions") == "0" and open_browsers() == 0)

# ---- passwords stay hidden across a restart
s = S(a, KEY, SITE + "/signup")
r = s.login(action="create", username="dana@acme.test"); check("login makes and types a password", r.get("ok") is True, r)
s.click("Create account"); pw = site.debug()["users"]["dana@acme.test"]
row = subprocess.run(["psql", "-qtA", "-h", PGHOST, "-p", PGPORT, "-U", PGUSER, DB, "-c", "select encode(sealed,'escape'), * from live_sessions"], capture_output=True).stdout
check("what is written down about a session is sealed: the password is nowhere in it", not secret_in(row, pw) and db("select sealed is not null from live_sessions") == "t")
a.kill(); a.start()
s.nav(SITE + "/reveal"); v = s.look()
check("after a crash, a page that prints the password still has it hidden from the agent", HIDDEN in v.get("text", "") and pw not in json.dumps(v), v)
m = s.md(); check("and hidden when the agent reads the page", pw not in json.dumps(m) and HIDDEN in m.get("markdown", ""), m)
c, png = s.shot(); check("and a picture of that page is refused", refused(c), (c, png[:120]))
a.term(); a.start()
v = s.look(); check("after a polite restart the password is still hidden", HIDDEN in v.get("text", "") and pw not in json.dumps(v), v)
s.nav(SITE + "/login"); r = s.login(action="fill"); check("the vault still fills for a session that lived through restarts", r.get("ok") is True, r)
c, png = s.shot(); check("a picture of a filled sign-in form is still given, with the field masked", c == 200 and png[:4] == b"\x89PNG", c)
s.close()

# ---- a profile is saved whole by a session that lived through a restart
p = S(a, KEY, SITE + "/store?v=first-site", profile="work")
check("a session with a profile opens", "stored first-site" in p.text(), p.text())
p.nav(SITE + "/login"); p.login(action="fill"); p.click("Sign in"); check("the agent signs in on a site", "Signed in as dana@acme.test" in p.text(), p.text())
p.nav(OTHER + "/store?v=second-site")
check("a second site stores its own value", "stored second-site" in p.text(), p.text())
a.kill(); a.start()
check("after a crash the profile session is still there", "stored second-site" in p.text(), p.text())
s2 = S(a, KEY2, SITE + "/login")   # the second account, on the second browser
c, v = a.http("POST", "/v1/sessions", {"url": SITE + "/login", "profile": "work"}, KEY); check("a profile in use is still claimed after a crash", refused(c), (c, v))
p.nav(SITE + "/")     # leaves the second site: its storage must come from what was written down
check("closing saves the profile", p.close() == 204)
p2 = S(a, KEY, SITE + "/", profile="work")
check("the next session with the profile is still signed in", "Signed in as dana@acme.test" in p2.text(), p2.text())
p2.nav(SITE + "/show"); check("the first site's storage came back, from before the crash", "kept is first-site" in p2.text(), p2.text())
p2.nav(OTHER + "/show"); check("and the second site's storage", "kept is second-site" in p2.text(), p2.text())
p2.close()

# ---- two sessions on two browsers, the plan's limit, and a browser that went away
s1 = S(a, KEY, SITE + "/login")
check("two accounts each have a session, on different browsers", open_browsers() == 2)
gone = 1 if slot_of(s2.id) == browser_url(1) else 2
a.term(); a.start()
c, v = a.http("POST", "/v1/sessions", {"url": SITE + "/login"}, KEY); check("after a restart the plan's limit on open browsers still counts the open one", refused(c), (c, v))
c, act = a.http("GET", "/api/activity", tok=T); check("the account's Sessions page shows the session once, still open", c == 200 and json.dumps(act).count(s1.id) == 1, act)
c, v = a.http("POST", "/v1/sessions", {"url": SITE + "/login"}, FREE); check("with every browser taken, another session is told none is free", c == 503, (c, v))
check("both sessions answer after the restart", s1.look_full()[0] == 200 and s2.look_full()[0] == 200)
a.kill()      # the second account's browser is replaced while the server is down
if LAUNCHER: remove_browser_at(slot_of(s2.id))
else: container(gone, grace=GRACE)
a.start()
c, v = s2.look_full(); check("a session whose browser went away is closed, and the agent is told it is gone", c == 404, (c, v))
check("its record says the browser went away", db(f"select end_reason from browser_sessions where id='{s2.id}'") == "browser_gone", db("select id,end_reason from browser_sessions"))
check("a session on the other browser carries on", s1.look_full()[0] == 200)
s3 = S(a, KEY2, SITE + "/login"); check("the freed browser takes a new session", bool(s3.id), s3.code); s3.close(); s1.close()

# ---- a call in flight when the server is told to stop
out = {}
def slow(): out["r"] = a.http("POST", "/v1/capture", {"url": SITE + "/slow?s=4", "markdown": True}, FREE)
th = threading.Thread(target=slow); th.start(); time.sleep(1.2)
a.term(); th.join()
check("a capture in flight when the server is told to stop is finished and answered", out["r"][0] == 200 and "Slow page done" in out["r"][1].get("markdown", ""), out["r"])
check("a capture leaves nothing behind", db("select count(*) from live_sessions") == "0" and open_browsers() == 0)

# ---- idle closing counts time on both sides of a restart
a = Api(DB, browsers=2, TRASED_IDLE_SECONDS="9").start()
i = S(a, KEY, SITE + "/login"); time.sleep(5); a.term(); a.start(); t = time.time()
until(lambda: db(f"select ended_at is null from browser_sessions where id='{i.id}'") != "t", 12, 0.3)
waited = time.time() - t
check("an idle session picked up after a restart is still closed for idleness", db(f"select end_reason from browser_sessions where id='{i.id}'") == "idle", db("select id,end_reason from browser_sessions order by started_at desc limit 2"))
check("and the idle seconds before the restart count", waited < 8.5, waited)
a.term(); a = Api(DB, browsers=2).start()

# ---- a message box that came up while nobody was connected
bx = S(a, KEY, SITE + "/box"); calm = bx.look(); bx.click("Later box"); a.kill(); time.sleep(3.5); a.start()
v = bx.look()
check("a message box the page put up during a restart is cleared, and the agent is told", "after the box" in v.get("text", "") and len(new_notes(v, calm)) > len(restart_only), v)
bx.close()

# ---- without a vault key, what can't be kept sealed is not kept
a.term(); a.start(vault=None)
plain_s = S(a, KEY2, SITE + "/login"); prof = S(a, KEY, SITE + "/login", profile="novault")
check("without a vault key a profile session is marked as ending with the server", db(f"select restorable from live_sessions where id='{prof.id}'") == "f" and db(f"select restorable, sealed is null from live_sessions where id='{plain_s.id}'") == "t|t")
a.term(); a.start(vault=None)
check("a session with nothing secret is picked up without a vault key", plain_s.look_full()[0] == 200)
check("the profile session is closed and its browser freed", prof.look_full()[0] == 404 and db(f"select end_reason from browser_sessions where id='{prof.id}'") == "server_restart")
plain_s.close(); a.term(); a.start()

# ---- the old and the new server alive together, as during a deploy
o = S(a, KEY, SITE + "/login"); o.type("Email", "overlap@acme.test")
connected = connected_clients
b = Api(DB, port=free_port(), browsers=2, log="api2.log").start()
check("a new run starting beside the old one takes none of its sessions", db("select count(distinct driver), count(*) from live_sessions") == "1|1" and connected() == 1)
n = S(b, KEY2, SITE + "/signup"); check("the new run opens a session on the browser the old run is not using", n.id and open_browsers() == 2 and o.look_full()[0] == 200, (browser_health(1), browser_health(2)))
c, v = b.http("POST", "/v1/sessions", {"url": SITE + "/login"}, KEY); check("the plan's limit holds across both runs", refused(c), (c, v))
got = {}
def via_new(): got["r"] = b.http("GET", f"/v1/sessions/{o.id}/look", tok=KEY)
th = threading.Thread(target=via_new); th.start(); time.sleep(2.5)
check("a call for the old run's session that reaches the new run waits", th.is_alive())
a.term(); th.join()
check("and is answered by the new run once the old one lets go", got["r"][0] == 200 and values(got["r"][1].get("text", "")).get("Email") == "overlap@acme.test", got)
check("every session then has one driver, the new run", db("select count(distinct driver), count(*) from live_sessions") == "1|2" and db("select count(*) from api_instances where seen_at > now() - interval '8 seconds'") == "1")
check("the new run's own session was untouched", "Sign up" in n.text())
o.on(b).close(); n.close(); b.term()

# ---- a person in the middle of a hand-off
PW = "Human-Typed-Pass-77!&z"
async def handoffs():
    global a
    a.start(); loop = asyncio.get_event_loop()
    site.post("/signup", {"email": "mine@acme.test", "password": PW, "confirm": PW})
    s = S(a, KEY, SITE + "/login"); size = s.info()[1].get("viewport")
    c, h = a.http("POST", f"/v1/sessions/{s.id}/handoff", {"reason": "Sign in to Acme"}, KEY); hid = h["id"]; token = h["url"].rsplit("/", 1)[1]
    check("a hand-off starts", c == 201 and h["status"] == "waiting", h)
    async with View(a, f"/api/handoff/{token}/ws", {"session": T, "screen": View.SCREEN}) as v:
        ready = await v.heard(lambda m: m.get("t") == "ready"); check("the person's view of the browser is live", ready and ready["reason"] == "Sign in to Acme", ready)
        left = ready["seconds_left"]
        fields = await v.heard(lambda m: m.get("t") == "fields" and len(m["list"]) >= 2)
        e, p = fields["list"][0], fields["list"][1]
        await v.tap(e); await v.heard(lambda m: m.get("t") == "focus"); await v.send(t="text", v="mine@acme.test")
        v.msgs.clear(); await v.tap(p); await v.heard(lambda m: m.get("t") == "focus" and m.get("secret")); await v.send(t="text", v=PW); await asyncio.sleep(0.6)
        waiting = {}
        def wait(): waiting["r"] = a.http("GET", f"/v1/sessions/{s.id}/handoff?id={hid}&wait=40", tok=KEY)
        th = threading.Thread(target=wait); th.start(); await asyncio.sleep(1.0)
        took = await loop.run_in_executor(None, a.term); th.join()
        check("with a person connected and an agent waiting, the server still stops without hanging", took < 10, took)
        check("the agent's wait is answered 'waiting', so it asks again", waiting["r"][0] == 200 and waiting["r"][1]["status"] == "waiting", waiting)
        await asyncio.sleep(0.5)
        check("the person's page is dropped without being told the hand-off is over", v.closed and not any(m.get("t") == "ended" for m in v.msgs), v.msgs[-3:])
    check("the hand-off is still open while the server is down", db("select ended_at is null, opened_at is not null from handoffs") == "t|t")
    a.start()
    c, st = a.http("GET", f"/v1/sessions/{s.id}/handoff?id={hid}&wait=1", tok=KEY); check("after the restart the agent is still told to wait", c == 200 and st["status"] == "waiting", (c, st))
    c, lk = s.look_full(); check("and is still kept out of the browser its person has", refused(c), (c, lk))
    async with View(a, f"/api/handoff/{token}/ws", {"session": T, "screen": View.SCREEN}) as v:
        ready = await v.heard(lambda m: m.get("t") == "ready")
        check("the person's page connects again with the same link, at their screen's size", ready and ready["url"] == SITE + "/login" and ready["viewport"] == {"w": View.SCREEN["w"], "h": View.SCREEN["h"]}, (ready, v.msgs[:2]))
        check("the time the person has left carried on across the restart", ready and ready["seconds_left"] < left, (ready, left))
        fields = await v.heard(lambda m: m.get("t") == "fields" and len(m["list"]) >= 2); check("the page's fields are reported to the person again", bool(fields), v.msgs[:3])
        await asyncio.sleep(0.8); check("the picture streams to the person again", v.frames >= 1, v.frames)
        v.msgs.clear(); await v.tap(fields["list"][0]); f = await v.heard(lambda m: m.get("t") == "focus")
        check("what the person typed before the restart is still in the field", f and f.get("value") == "mine@acme.test", f)
        v.msgs.clear(); await v.send(t="key", k="Enter")
        await v.heard(lambda m: m.get("t") == "page"); await asyncio.sleep(0.6)
        await v.send(t="done"); end = await v.heard(lambda m: m.get("t") == "ended", 15); check("Done ends the hand-off", end and end.get("outcome") == "done", end)
    check("the site got the password the person typed before the restart", site.debug()["last"]["attempts"][-1] == PW, site.debug()["last"])
    c, st = a.http("GET", f"/v1/sessions/{s.id}/handoff?id={hid}", tok=KEY); check("the agent is told the person is done", st.get("status") == "done", st)
    check("the agent has the browser back, signed in", "Signed in as mine@acme.test" in s.text(), s.text())
    s.nav(SITE + "/reveal"); t = s.text(); check("the password the person typed before the restart is hidden from the agent", HIDDEN in t and PW not in t, t)
    c, i = s.info(); check("the window is the agent's size again", i.get("viewport") == size, (i, size))
    a.term(); a.start()
    c, st = a.http("GET", f"/v1/sessions/{s.id}/handoff?id={hid}", tok=KEY); check("a later restart still knows how that hand-off ended", st.get("status") == "done", st)
    t = s.text(); check("and still hides the person's password", HIDDEN in t and PW not in t, t)

    # a crash while a hand-off waits unopened; then the in-chat view
    c, h2 = a.http("POST", f"/v1/sessions/{s.id}/handoff", {"reason": "Second"}, KEY); hid2 = h2["id"]; token2 = h2["url"].rsplit("/", 1)[1]
    a.kill(); a.start()
    ui = a.mcp_session(KEY, ui=True)
    st = a.mcp("tools/call", {"name": "handoff_view", "arguments": {"session_id": s.id, "handoff_id": hid2, "open": True}}, KEY, session=ui)["result"]["structuredContent"]
    check("after a crash the in-chat view is let in to the hand-off that was waiting", st.get("status") == "waiting" and st.get("reason") == "Second" and st.get("ticket") and st.get("opened") is False, {k: v for k, v in st.items() if k != "ticket"})
    async with View(a, "/api/handoff-view/ws", {"ticket": st["ticket"], "screen": View.SCREEN}) as v:
        ready = await v.heard(lambda m: m.get("t") == "ready"); check("and shows the person the browser", bool(ready), v.msgs[:2])
        a2 = Api(DB, port=free_port(), browsers=2, log="api2.log").start()     # a new run comes up beside the old one
        await loop.run_in_executor(None, a.term)
        await asyncio.sleep(0.5); check("when the old run stops, the in-chat view is dropped to reconnect", v.closed)
    a = a2
    c, st2 = a.http("GET", f"/v1/sessions/{s.id}/handoff?id={hid2}&wait=1", tok=KEY); check("the new run has the hand-off, still open", c == 200 and st2["status"] == "waiting", (c, st2))
    async with View(a, f"/api/handoff/{token2}/ws", {"session": T, "screen": View.SCREEN}) as v:
        ready = await v.heard(lambda m: m.get("t") == "ready"); check("the person's link opens it on the new run", bool(ready), v.msgs[:2])
        await v.send(t="cancel"); end = await v.heard(lambda m: m.get("t") == "ended", 10); check("Cancel ends the hand-off", end and end.get("outcome") == "cancelled", end)
    c, st2 = a.http("GET", f"/v1/sessions/{s.id}/handoff?id={hid2}", tok=KEY); check("the agent hears the person cancelled", st2.get("status") == "cancelled", st2)
    a.term(); a.start()
    told, err = a.tool("look", {"session_id": s.id}, KEY); again, _ = a.tool("look", {"session_id": s.id}, KEY)
    check("over MCP the first reply after a restart tells the agent, in words the next reply leaves out", not err and [l for l in told.splitlines() if l.strip() and l not in again.splitlines()], told[:300])
    _, err = a.tool("close", {"session_id": s.id}, KEY); check("a session closes over MCP after restarts", not err)
    check("nothing is left open after hand-offs and restarts", db("select count(*) from live_sessions") == "0" and db("select count(*) from browser_sessions where ended_at is null") == "0" and db("select count(*) from handoffs where ended_at is null") == "0")
    a.term()
asyncio.run(handoffs())

# ---- a server that never comes back: the browser lets go after its grace
a = Api(DB, browsers=2).start(); g = S(a, KEY, SITE + "/login"); slot = slot_of(g.id)
time.sleep(GRACE + 3); check("a browser its server is connected to is kept however long it runs", health_at(slot)["leased"] and health_at(slot)["connected"] == 1 and g.look_full()[0] == 200)
a.kill(); time.sleep(GRACE / 4); check("a browser left alone for less than its grace is kept", health_at(slot)["leased"] is True and health_at(slot)["connected"] == 0, health_at(slot))
a.start(); check("and its session is picked up", g.look_full()[0] == 200)
a.kill(); time.sleep(GRACE + 6)
# A launched browser that lets go has its container removed too.
check("left alone past its grace, the browser lets the session go", (lambda h: h is None or h.get("leased") is False)(health_or_none(slot)), health_or_none(slot))
a.start(); check("and the session is closed when the server returns", g.look_full()[0] == 404 and db(f"select end_reason from browser_sessions where id='{g.id}'") == "browser_gone")
check("no session record is left open anywhere", db("select count(*) from browser_sessions where ended_at is null") == "0" and db("select count(*) from live_sessions") == "0", db("select id,end_reason from browser_sessions where ended_at is null"))
a.term()

# ---- a browser that asks for a token, and a page with a frame from another site
TOKEN = "e2e-browser-token"
remove_container(2); container(1, grace=GRACE, token=TOKEN)
a = Api(DB, browsers=1, TRASED_BROWSERD_TOKEN=TOKEN).start()
frame_fields = lambda text: [i for i, role, _ in controls(text) if role == "textbox"]
s = S(a, KEY, SITE + "/framed"); ids = until(lambda: (lambda x: x if len(x) >= 2 else None)(frame_fields(s.text())), 8)
check("a page with a frame from another site lists the frame's fields", bool(ids), s.text())
r = s.act(action="type", id=ids[0], text="in-frame@acme.test"); check("typing into the frame works", r.get("ok") is True, r)
try: code = plain.open(urllib.request.Request((slot_of(s.id) if LAUNCHER else browser_url(1)) + "/release", method="POST", data=b"")).status
except Exception as e: code = getattr(e, "code", 0)
check("the browser's daemon refuses a call that lacks its token", code == 401, code)
first = s.look(); a.kill(); a.start()
v = s.look(); t2 = v.get("text", ""); ids2 = frame_fields(t2)
check("with a token set, the session is picked up after a crash and the agent is told", len(ids2) >= 2 and new_notes(v, first), v)
check("what was typed in the frame is still there", "in-frame@acme.test" in t2, t2)
r = s.act(action="type", id=ids2[0], text="again@acme.test"); check("typing into the frame works with the ids from the new look", r.get("ok") is True and "again@acme.test" in s.text(), r)
check("the session closes", s.close() == 204)
lk = a.leaks(pw, PW)
check("no reply to an agent, before or after any restart, carried a password", not lk, lk)
finish()
