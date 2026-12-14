"""What customers leave with Trased is encrypted, and the browser only obeys its server.

A saved profile holds a person's cookies and site storage. These checks cover that a database
copy gives none of it away once a vault key is set, that a wrong or missing key refuses the
profile and never overwrites it, and that the browser's daemon turns away callers without its
token.
"""
import base64, json, os, subprocess, sys, urllib.request
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *

TOKEN = "e2e-browser-token"
ensure_services(); build(); container(1, token=TOKEN); site = Site()
DB = fresh_db("trased_e2e_encryption"); db = lambda q: psql(q, DB)
K1 = base64.b64encode(bytes([7]) * 32).decode(); K2 = base64.b64encode(bytes([9]) * 32).decode()
WHO = "cookie-7731@acme.test"; COOKIE = b"cookie-7731"; STORED = "storage-4482"; PW = "Site-Pass-1!"
site.post("/signup", {"email": WHO, "password": PW, "confirm": PW})
dump = lambda: subprocess.run(["pg_dump", "-h", PGHOST, "-p", PGPORT, "-U", PGUSER, DB], capture_output=True).stdout


def daemon(method, path, token=None):
    r = urllib.request.Request(browser_url(1) + path, method=method, data=b"" if method == "POST" else None, headers={"Authorization": "Bearer " + token} if token else {})
    try: return plain.open(r, timeout=10).status
    except urllib.error.HTTPError as e: return e.code


def opened(key, profile=None, path="/"):
    """Opens a page. Returns (status, session or None, the page's text)."""
    c, v = a.http("POST", "/v1/sessions", {"url": site.url + path, **({"profile": profile} if profile else {})}, key)
    if c != 201: return c, None, ""
    s = S(a, key, sid=v["id"]); return c, s, s.text()


def sign_in(key, profile):
    """Signs in on the practice site and leaves a value in its storage, then closes to save the profile."""
    c, s, _ = opened(key, profile, "/store-quiet")
    s.nav(site.url + "/login"); s.type("Email", WHO); s.type("Password", PW); s.click("Sign in")
    ok = "Signed in as " + WHO in s.text(); return ok and s.close() == 204


def still_in(key, profile):
    c, s, t = opened(key, profile)
    if not s: return False
    s.nav(site.url + "/show"); kept = s.text(); s.close()
    return "Signed in as " + WHO in t and "kept is " + STORED in kept


# ---- the browser's daemon
check("the browser's health can be read without a token", daemon("GET", "/health") == 200)
check("taking the browser without a token is refused", daemon("POST", "/lease") == 401)
check("taking the browser with a wrong token is refused", daemon("POST", "/lease", "nope") == 401)
check("releasing the browser without a token is refused", daemon("POST", "/release") == 401)
check("the browser's DevTools socket is refused without a token", daemon("GET", "/cdp") == 401)
check("refused calls did not start a browser", browser_health(1).get("leased") is False, browser_health(1))

# ---- no vault key
a = Api(DB, TRASED_BROWSERD_TOKEN=TOKEN, TRASED_ADMIN_EMAILS="admin@acme.test").start(vault=None)
A, _ = a.cli_key("a"); B, _ = a.cli_key("b")
check("a profile session signs in and saves on close", sign_in(A, "work"))
check("without a vault key the profile is stored readable (the starting point)", COOKIE in dump())
check("a saved profile brings back the sign-in and the site's storage", still_in(A, "work"))

# ---- a server without the browser's token
a.restart(vault=None, TRASED_BROWSERD_TOKEN=None)
c, s, _ = opened(A); check("a server that lacks the browser's token can't open a session", c >= 500, c)
check("and no browser was started for it", browser_health(1).get("leased") is False, browser_health(1))

# ---- a vault key: profiles saved before it are sealed when the server starts
a.restart(vault=K1)
d = dump()
check("a copy of the database has no cookie in it", COOKIE not in d)
check("a copy of the database has no site storage in it", STORED.encode() not in d)
check("every profile is stored sealed, none readable", db("select count(*) filter (where state is null and state_sealed is not null) = count(*) and count(*) > 0 from profiles") == "t")
check("each owner has one data key", db("select count(*) = count(distinct owner) and count(*) > 0 from owner_keys") == "t", db("select count(*) from owner_keys"))
check("a profile saved before the key still signs in", still_in(A, "work"))
check("and again after it was saved sealed", still_in(A, "work"))
check("a profile first saved with the key signs in", sign_in(A, "fresh") and still_in(A, "fresh"))
c, s, t = opened(B, "work"); check("another key's profile of the same name is signed out", "Signed out" in t, t); s.close()
check("a copy of the database still has no secrets after more saves", COOKIE not in dump() and STORED.encode() not in dump())
c, l = a.http("GET", "/v1/profiles", tok=A); check("the key's profiles are listed, each with cookies", {p["name"] for p in l["profiles"]} == {"fresh", "work"} and all(p["cookies"] > 0 for p in l["profiles"]), l)
c, cap = a.http("POST", "/v1/capture", {"url": site.url + "/", "markdown": True, "profile": "work"}, A); check("a capture with a sealed profile is signed in", c == 200 and "Signed in as " + WHO in cap.get("markdown", ""), cap)

owner = db("select owner from profiles where name='work' and cookies>0")
db(f"update profiles set state_sealed=(select state_sealed from profiles where owner='{owner}' and name='work') where owner='{owner}' and name='fresh'")
c, s, _ = opened(A, "fresh"); check("a sealed profile copied onto another row does not open", c >= 500, c)
if s: s.close()

T = a.signin("admin@acme.test")
sec = a.http("GET", "/api/admin/overview", tok=T)[1].get("security", {})
check("the admin page reports the key and the token are set and nothing is stored readable", sec.get("vault_key") is True and sec.get("browser_token") is True and sec.get("profiles_plain") == 0 and sec.get("profiles_sealed", 0) > 0, sec)

# ---- a wrong key, then no key: refused, never overwritten
sealed_before = db(f"select md5(state_sealed) from profiles where owner='{owner}' and name='work'")
a.restart(vault=K2)
c, s, _ = opened(A, "work"); check("a different vault key can't open the profile", c >= 500, c)
if s: s.close()
a.restart(vault=None)
c, s, _ = opened(A, "work"); check("without the key an encrypted profile is refused, where an empty one would sign the person out", c >= 500, c)
if s: s.close()
sec = a.http("GET", "/api/admin/overview", tok=T)[1].get("security", {}); check("the admin page shows the key is missing", sec.get("vault_key") is False, sec)
check("the stored profile was left as it was", db(f"select md5(state_sealed) from profiles where owner='{owner}' and name='work'") == sealed_before)
a.restart(vault=K1)
check("with the right key again the profile signs in", still_in(A, "work"))
c, s, t = opened(A); check("sessions without a profile work throughout", c == 201 and "Signed out" in t, c); s.close()

# ---- a key that is not a key stops the server
a.stop()
for bad, why in (("not base64!", "not base64"), ("c2hvcnQ=", "too short")):
    p = subprocess.run([str(BIN)], env={**a._env, "TRASED_VAULT_KEY": bad}, capture_output=True, text=True, timeout=20); said = p.stderr + p.stdout
    check(f"a vault key that is {why} stops the server and names the setting", p.returncode != 0 and "TRASED_VAULT_KEY" in said, (p.returncode, said[-200:]))
    check(f"and the key that is {why} is not printed", bad not in said)
finish()
