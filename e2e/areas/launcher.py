"""Each session gets a browser container of its own from trased-launcher, so the number of
browsers is no longer the number of containers someone set up by hand.

These checks cover what a user relies on: many sessions at once, a ready browser waiting so a
session does not wait for one, the normal busy answer at the maximum, a session's browser going
when it closes, sessions living through a restart of the launcher or of the API, and each
browser locked down as the fixed ones are: its own token, Chrome's sandbox, no published port,
and no way from its pages to private addresses, other browsers included.
"""
import json, os, sys, threading, time, urllib.request
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *
import trased
from playwright.sync_api import sync_playwright

POOL = "e2e-area"
GRACE = 20
ensure_services(); build(); site = Site()
image = browser_image()
L = Launcher(pool=POOL, min_idle=2, grace=GRACE)
L.remove_all()
trased._cleanup.insert(0, ("launcher-area-containers", L.remove_all))   # after every launcher here has stopped
L.start()

def boxes():
    """The pool's containers as Docker has them, keyed by the launcher's id."""
    return {b["id"]: b for b in launched(POOL)}

def leased(url):
    try: return health_at(url).get("leased") is True
    except Exception: return None

# ---- the warm pool

check("two ready browsers are waiting once the launcher is up", until(lambda: len(boxes()) == 2 and L.status().get("idle") == 2, 30), (L.status(), len(boxes())))
check("and none of them has a session's browser running", not any(leased(b["url"]) for b in boxes().values()))

# ---- the launcher itself

check("the launcher refuses a caller without its token", L.call("GET", "/status", tok=None)[0] == 401)
check("and one with the wrong token", L.call("POST", "/acquire", tok="x" * 40)[0] == 401)
check("a refused call starts and leases nothing", L.status().get("busy") == 0 and len(boxes()) == 2, L.status())
check("an id that is not one of the launcher's is refused before it reaches Docker", L.call("POST", "/release", {"id": "../../containers/x"})[0] == 400)

# ---- each container, as it runs

one = next(iter(boxes().values()))["info"]
hc = one["HostConfig"]
check("a browser container runs as user 1001", one["Config"]["User"] == "1001:1001", one["Config"]["User"])
check("and its processes really do", trased._run(["docker", "exec", one["Id"], "id", "-u"]).stdout.strip() == "1001")
check("with Chrome's seccomp profile and no new privileges", any(o.startswith("seccomp=") and '"syscalls"' in o for o in hc["SecurityOpt"] or []) and "no-new-privileges:true" in (hc["SecurityOpt"] or []))
check("with every capability dropped and none added", hc["CapDrop"] == ["ALL"] and not hc.get("CapAdd") and not hc.get("Privileged"), (hc["CapDrop"], hc.get("CapAdd")))
check("on a read-only root with a scratch /tmp", hc["ReadonlyRootfs"] is True and "/tmp" in (hc.get("Tmpfs") or {}))
check("with no port published on this machine", not hc.get("PortBindings") and not any(v for v in (one["NetworkSettings"].get("Ports") or {}).values()), (hc.get("PortBindings"), one["NetworkSettings"].get("Ports")))
check("with memory, CPU and process limits", hc["Memory"] > 0 and hc["NanoCpus"] > 0 and (hc.get("PidsLimit") or 0) > 0)
check("on the internal network only", list(one["NetworkSettings"]["Networks"]) == [LAUNCHER_NET], list(one["NetworkSettings"]["Networks"]))
# browserd starts Chrome once at boot, sandboxed, and reports a fault instead of health if it can't.
check("Chrome's sandbox comes up in it", "error" not in health_at(f"http://{one['NetworkSettings']['Networks'][LAUNCHER_NET]['IPAddress']}:7400"))

# ---- the API on the launcher

a = Api(fresh_db("trased_e2e_launcher"), TRASED_LAUNCHER_URL=L.url, TRASED_LAUNCHER_TOKEN=LAUNCHER_TOKEN).start()
KEYS = [a.cli_key(f"agent-{i}")[0] for i in range(8)]

opened = [None] * 8
def open_one(i):
    try: opened[i] = S(a, KEYS[i], site.url + "/login")
    except AssertionError as e: opened[i] = e
t = time.time(); threads = [threading.Thread(target=open_one, args=(i,)) for i in range(8)]
[x.start() for x in threads]; [x.join() for x in threads]
took = time.time() - t
sessions = [s for s in opened if isinstance(s, S)]
check("eight sessions open at once", len(sessions) == 8, [str(s)[:200] for s in opened if not isinstance(s, S)])
print(f"INFO eight sessions opened together in {took:.1f}s", flush=True)
check("and every one of them works", all("Sign in" in s.text() for s in sessions))
urls = {a.psql(f"select slot_url from live_sessions where id='{s.id}'") for s in sessions}
check("each on a browser container of its own", len(urls) == 8, urls)
check("all of them leased", all(leased(u) for u in urls))
check("two ready browsers are waiting again after the hand-outs", until(lambda: L.status().get("idle") == 2, 40), L.status())

# ---- a browser's token is its own

by_url = {b["url"]: b for b in boxes().values()}
A, B = [by_url[u] for u in sorted(urls)[:2]]
tok_a = L.call("GET", f"/browsers/{A['id']}")[1]["token"]
tok_b = L.call("GET", f"/browsers/{B['id']}")[1]["token"]
check("two browsers have different tokens", tok_a != tok_b and len(tok_a) >= 32)
def browserd(url, path, tok):
    r = urllib.request.Request(url + path, method="POST", data=b"", headers={"Authorization": "Bearer " + tok})
    try: return plain.open(r, timeout=10).status
    except urllib.error.HTTPError as e: return e.code
check("one browser's token does not open another", browserd(B["url"], "/release", tok_a) == 401)
check("and that browser's session is untouched", leased(B["url"]) is True)
check("no token is in the launcher's log", tok_a not in open(L.log).read() and tok_b not in open(L.log).read())
check("nor in the API's log", tok_a not in open(a.log).read())
check("nor in the database", not a.psql(f"select 1 from live_sessions where launcher_id is not null and (slot_url like '%{tok_a}%' or launcher_id like '%{tok_a}%')"))

# ---- a page in a launched browser can't reach private addresses, the other browsers included

s0 = sessions[0]
mine = a.psql(f"select slot_url from live_sessions where id='{s0.id}'")
other = next(u for u in urls if u != mine)
for name, url in [("another session's browser", other + "/health"), ("its own daemon", "http://127.0.0.1:7400/health"), ("an address on a private network", "http://10.0.0.1/"), ("this machine's API", f"http://{HOST_FROM_CONTAINER}:{a.port}/health")]:
    r = s0.nav(url); txt = s0.text(); seen = json.dumps(r) + txt
    # Refused by the browser's guard: the load fails, and nothing of what answers there shows.
    check(f"a page can't reach {name}", '"leased"' not in txt and '"ok"' not in txt and "database" not in txt and ("ERR_" in seen or "error" in seen.lower()), seen[:300])
s0.nav(site.url + "/login")
check("the practice site still loads after that", "Sign in" in s0.text())

# ---- the direct connection

cdp = s0.v.get("cdp_url")
pw = sync_playwright().start()
try:
    b = pw.chromium.connect_over_cdp(cdp)
    pages = [p for c in b.contexts for p in c.pages]
    check("a direct connection reaches the session's own launched browser", any(p.title() == "Sign in" for p in pages), [p.title() for p in pages])
    b.close()
except Exception as e:
    check("a direct connection reaches the session's own launched browser", False, e)
pw.stop()

# ---- closing a session removes its container

gone_url = a.psql(f"select slot_url from live_sessions where id='{sessions[7].id}'")
sessions[7].close(); sessions = sessions[:7]
check("closing a session removes its browser's container", until(lambda: gone_url not in {b["url"] for b in boxes().values()}, 15))

# ---- the launcher restarts: busy browsers carry on

busy_before = {b["id"] for b in boxes().values() if leased(b["url"])}
L.kill()
check("with the launcher down, open sessions keep working", all("Sign in" in s.text() for s in sessions[:3]))
L.start()
after = boxes()
check("a restarted launcher removes no busy browser", busy_before <= set(after), busy_before - set(after))
check("and every session still works", all("Sign in" in s.text() for s in sessions))
check("it counts them as busy", L.status().get("busy") == len(busy_before), (L.status(), len(busy_before)))
fresh = S(a, KEYS[7], site.url + "/login")
others = {a.psql(f"select slot_url from live_sessions where id='{s.id}'") for s in sessions}
check("and a new session gets a browser no other session has", a.psql(f"select slot_url from live_sessions where id='{fresh.id}'") not in others and "Sign in" in fresh.text())
sessions.append(fresh)

# ---- the API restarts: sessions are picked up on the same browsers, with their own tokens

s1 = sessions[1]; s1.type("Email", "kept@acme.test")
where = a.psql(f"select slot_url, launcher_id from live_sessions where id='{s1.id}'")
a.kill(); a.start()
code, v = s1.look_full()
check("after an API crash a session is picked up on its own launched browser", code == 200 and "kept@acme.test" in json.dumps(v), (code, str(v)[:300]))
check("on the same browser as before", a.psql(f"select slot_url, launcher_id from live_sessions where id='{s1.id}'") == where)
a.term(); a.start()
check("and after a polite restart too", s1.look_full()[0] == 200 and all(s.look_full()[0] == 200 for s in sessions))

# ---- the maximum

for s in sessions: s.close()
sessions = []
until(lambda: L.status().get("busy") == 0, 15)
L.stop(); L.remove_all()
L = Launcher(pool=POOL, min_idle=1, max=2, grace=GRACE).start()
held = [S(a, KEYS[0], site.url + "/login"), S(a, KEYS[1], site.url + "/login")]
code, v = a.http("POST", "/v1/sessions", {"url": site.url + "/login"}, KEYS[2])
check("at the maximum a new session gets the normal busy answer", code == 503 and "No browser is free" in str(v), (code, v))
check("and no container past the maximum is started", len(boxes()) <= 2, len(boxes()))
held[0].close()
check("once one closes there is room again", until(lambda: a.http("POST", "/v1/sessions", {"url": site.url + "/login"}, KEYS[2])[0] == 201, 30))
for s in held[1:]: s.close()

# ---- a browser nobody comes back for

o = S(a, KEYS[3], site.url + "/login"); url = a.psql(f"select slot_url from live_sessions where id='{o.id}'")
a.kill()      # the API is gone and does not come back
check("a browser left alone past its orphan time is removed", until(lambda: url not in {b["url"] for b in boxes().values()}, GRACE + 30), boxes())
finish()
