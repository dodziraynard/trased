"""The dashboard and the admin pages, used in a real browser on a desktop and on a phone.

These checks cover what an account owner does there: signing in and landing where they meant
to go, making and revoking keys, seeing their sessions and profiles, running the vault,
paying, and signing out. They also cover what an admin sees and what everyone else must not.

Controls are found the way a person finds them, by role and name. What a page says in its
sentences is left alone: a check here is about what happened, and stays true when copy changes.
"""
import json, os, re, sys, time, urllib.request
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *
from playwright.sync_api import sync_playwright

ensure_services(); build()
api = Api(fresh_db("trased_e2e_dashboard"), TRASED_ADMIN_EMAILS="owner@acme.test").start()
WEB = serve_site(api); B = api.B; http = api.http; db = api.psql
USER = ["/dashboard", "/dashboard/keys", "/dashboard/sessions", "/dashboard/profiles", "/dashboard/billing", "/dashboard/account", "/vault"]
ADMIN = ["/admin", "/admin/accounts", "/admin/sessions", "/admin/system"]
links = lambda: re.findall(r"verify\?token=([A-Za-z0-9]+)", open(api.log).read())
settle = lambda p, ms=500: (p.wait_for_load_state("networkidle"), p.wait_for_timeout(ms))
main_text = lambda p: p.inner_text("main")
sidebar = lambda p, path: p.locator(f"aside nav a[href='{path}']")
vault = lambda tok: http("GET", "/api/vault", tok=tok)[1]

pw = sync_playwright().start(); br = pw.chromium.launch(channel="chromium")


def ctx_of(w, h, **k):
    c = guard(br.new_context(viewport={"width": w, "height": h}, **k)); c.grant_permissions(["clipboard-read", "clipboard-write"], origin=WEB); return c


ctx = ctx_of(1440, 960); p = ctx.new_page(); errors = []; p.on("pageerror", lambda e: errors.append(str(e)))


def ui_signin(email):
    """Asks for a sign-in link on the page, then opens the link as from the email."""
    db("delete from login_links"); n = len(links()); p.fill("#email", email); p.locator("form").get_by_role("button").first.click()
    until(lambda: len(links()) > n, 6)
    p.goto(B + "/api/auth/email/verify?token=" + links()[-1])


signout_local = lambda: p.evaluate("localStorage.clear(); sessionStorage.clear()")

# ---- every page is served, and a signed-out visitor is sent to sign in and brought back
codes = {a: plain.open(WEB + a).status for a in USER + ADMIN}
check("every page of the app is served", all(c == 200 for c in codes.values()), codes)
back = []
for a in ["/dashboard/keys", "/dashboard/sessions", "/dashboard/profiles", "/dashboard/billing", "/dashboard/account", "/vault?add=github.com", "/admin/accounts"]:
    p.goto(WEB + "/login"); signout_local(); p.goto(WEB + a); p.wait_for_url("**/login", timeout=8000); p.wait_for_timeout(300)
    ui_signin("owner@acme.test"); p.wait_for_url(WEB + a, timeout=8000); settle(p, 300)
    back.append((a, p.url == WEB + a and p.locator("h1").count() == 1))
check("a signed-out person opening a link to any section is sent to sign in, then lands on that section", all(ok for _, ok in back), back)
check("the remembered page is used once and then forgotten", p.evaluate("localStorage.getItem('trased_return')") is None)
p.goto(WEB + "/login"); signout_local(); p.evaluate("localStorage.setItem('trased_return','//evil.example/dashboard')")
ui_signin("owner@acme.test"); p.wait_for_url("**/dashboard", timeout=8000)
check("a remembered address that is not a page of the app is ignored", p.url == WEB + "/dashboard", p.url)
T = p.evaluate("localStorage.getItem('trased_session')"); UID = db("select id from users where email='owner@acme.test'")

# ---- a new account
settle(p)
check("a new account's overview offers to create a key and shows no sessions yet", p.locator("main").get_by_role("button", name="Create key").count() >= 1 and p.locator("main table").count() == 0, main_text(p))
check("the overview shows no form until one is asked for", p.locator("main form").count() == 0 and p.locator("main input").count() == 0)
check("the sidebar links to every section, and for an admin to the admin pages", all(sidebar(p, a).count() >= 1 for a in USER + ADMIN), [a for a in USER + ADMIN if not sidebar(p, a).count()])
check("the section you are on is marked in the sidebar", p.locator("aside nav a[aria-current=page]").first.get_attribute("href") == "/dashboard")
shot(p, "dashboard-01-overview-new-account")
tabs = p.get_by_role("tab")
if tabs.count() >= 2:
    first = main_text(p); tabs.nth(1).click(); p.wait_for_timeout(150)
    check("the connect step shows different instructions for each way of connecting", main_text(p) != first)
p.evaluate("window.__same=1")
for path in ["/dashboard/keys", "/dashboard/sessions", "/dashboard/profiles", "/vault"]:
    sidebar(p, path).first.click(); p.wait_for_url(WEB + path, timeout=5000); settle(p, 300)
    check(f"{path} opens from the sidebar, empty for a new account and with no form showing", p.locator("h1").count() == 1 and p.locator("main form").count() == 0 and p.locator("main table tbody tr").count() == 0, main_text(p))
check("moving between sections does not reload the page", p.evaluate("window.__same") == 1)

# ---- keys
p.goto(WEB + "/dashboard"); settle(p)
p.locator("main").get_by_role("button", name="Create key").first.click(); dlg = p.get_by_role("dialog")
check("Create key opens a window that asks for a name", dlg.count() == 1 and dlg.locator("input").count() >= 1)
p.keyboard.press("Escape"); p.wait_for_timeout(200)
check("Escape closes it and no key was made", p.get_by_role("dialog").count() == 0 and http("GET", "/api/keys", tok=T)[1]["keys"] == [])


def make_key(page, name, press_enter=False):
    page.locator("main").get_by_role("button", name="Create key").first.click(); d = page.get_by_role("dialog"); d.locator("input").fill(name)
    d.locator("input").press("Enter") if press_enter else d.get_by_role("button", name="Create key").click()
    page.wait_for_selector("[data-testid=new-key]"); return d, d.locator("[data-testid=new-key] code").inner_text()


dlg, key = make_key(p, "research")
check("the new key is shown in that window", key.startswith("trsd_") and key in dlg.inner_text(), key[:10])
dlg.locator("[data-testid=new-key]").get_by_role("button").click(); p.wait_for_timeout(150)
check("Copy puts the key on the clipboard", p.evaluate("navigator.clipboard.readText()") == key)
shot(p, "dashboard-04-new-key-shown")
check("the key works", http("GET", "/v1/profiles", tok=key)[0] == 200)
dlg.get_by_role("button", name="Done").click(); settle(p, 300)
check("once the window is closed the key is nowhere on the page", key not in p.content())
p.goto(WEB + "/dashboard/keys"); settle(p)
dlg, _ = make_key(p, "support", press_enter=True); dlg.get_by_role("button", name="Done").click()
dlg, tempkey = make_key(p, "temp"); dlg.get_by_role("button", name="Close").click(); settle(p, 300)
rows = p.locator("ul[aria-label='API keys'] li"); row = lambda name: rows.filter(has_text=name)
names = lambda: [n for n in ("research", "support", "temp") if row(n).count()]
check("the keys page lists each key by its name", names() == ["research", "support", "temp"], rows.all_inner_texts())
r = row("temp"); r.get_by_role("button", name="Revoke").click()
check("Revoke asks before doing anything", r.get_by_role("button", name="Revoke key").count() == 1 and http("GET", "/v1/profiles", tok=tempkey)[0] == 200)
r.get_by_role("button", name="Keep").click(); check("Keep leaves the key working", http("GET", "/v1/profiles", tok=tempkey)[0] == 200 and "temp" in names())
r.get_by_role("button", name="Revoke").click(); r.get_by_role("button", name="Revoke key").click(); p.wait_for_timeout(600)
check("Revoke key takes it off the list and the key stops working", "temp" not in names() and http("GET", "/v1/profiles", tok=tempkey)[0] == 401)
K1 = db("select id from api_keys where name='research'"); K2 = db("select id from api_keys where name='support'")

# ---- an account in use: sessions and profiles, put straight into the database
SEEDED = 24
db(f"insert into browser_sessions (id,api_key_id,url,started_at,ended_at,end_reason) select 's'||g, case when g%3=0 then '{K2}' else '{K1}' end, 'https://example.com/reports/'||g, now()-(g*7||' hours')::interval, now()-(g*7||' hours')::interval+interval '3 minutes', case when g%5=0 then 'idle' else 'closed' end from generate_series(1,{SEEDED}) g")
db(f"insert into browser_sessions (id,api_key_id,url,started_at) values ('open1','{K1}','https://news.ycombinator.com/', now()-interval '2 minutes')")
db(f"insert into profiles (owner,name,state,cookies) values ('{UID}','work','{{\"cookies\":[],\"storage\":{{}}}}',12),('{UID}','personal','{{\"cookies\":[],\"storage\":{{}}}}',1)")
c, act = http("GET", "/api/activity", tok=T); me = http("GET", "/api/auth/me", tok=T)[1]; ks = http("GET", "/api/keys", tok=T)[1]["keys"]
check("the account's activity counts every session, days oldest first, sessions newest first with the key's name",
      c == 200 and act["total_sessions"] == SEEDED + 1 and act["days"] == sorted(act["days"], key=lambda d: d["day"]) and act["sessions"][0]["id"] == "open1" and act["sessions"][0]["open"] and act["sessions"][0]["key_name"] == "research", act)
check("activity is for a signed-in person: no session and an API key are both refused", http("GET", "/api/activity")[0] == 401 and http("GET", "/api/activity", tok=key)[0] == 401)
check("the account says when it was made, and each key when it last opened a browser", bool(me.get("created_at")) and all(k.get("last_used_at") for k in ks), (me, ks))
T2 = api.signin("other@acme.test"); a2 = http("GET", "/api/activity", tok=T2)[1]
check("another account sees none of it", a2["total_sessions"] == 0 and a2["sessions"] == [] and http("GET", "/api/keys", tok=T2)[1]["keys"] == [])
p.goto(WEB + "/dashboard"); settle(p); t = main_text(p)
check("the overview of an account in use shows a chart of its use and its latest sessions", p.locator("main [role=img]").count() >= 1 and 1 <= p.locator("main table tbody tr").count() < SEEDED, t)
check("the browser time shown matches what the API says was used", f'{me["usage"]["minutes_used"]:g}' in t, me["usage"])
shot(p, "dashboard-05-overview-in-use")
sidebar(p, "/dashboard/sessions").first.click(); p.wait_for_url("**/dashboard/sessions"); settle(p, 300)
check("the sessions page lists every session, with where it went and which key opened it", p.locator("main table tbody tr").count() == SEEDED + 1 and "example.com/reports/1" in main_text(p) and "support" in main_text(p), main_text(p)[:400])
p.goto(WEB + "/dashboard/profiles"); settle(p); rows = p.locator("ul[aria-label='Profiles'] li")
check("the profiles page lists each profile with how many cookies it holds", rows.filter(has_text="work").count() == 1 and "12" in rows.filter(has_text="work").inner_text() and rows.filter(has_text="personal").count() == 1, main_text(p))
r = rows.filter(has_text="personal"); r.get_by_role("button", name="Delete").click()
check("Delete asks before doing anything", r.get_by_role("button", name="Delete profile").count() == 1 and db(f"select count(*) from profiles where owner='{UID}'") == "2")
r.get_by_role("button", name="Delete profile").click(); p.wait_for_timeout(600)
check("Delete profile removes it", rows.filter(has_text="personal").count() == 0 and db(f"select count(*) from profiles where owner='{UID}' and name='personal'") == "0")

# ---- the vault
SECRET = "Example-Pass-000!"
p.goto(WEB + "/vault"); settle(p)
p.locator("main").get_by_role("button", name="Add a login").click(); form = p.locator("form[aria-label='Add a login']")
check("the vault's form appears when asked for, with each of the account's agents to tick", form.count() == 1 and form.get_by_label("research").count() == 1 and form.get_by_label("support").count() == 1)
form.get_by_label("Site").fill("github.com"); form.get_by_label("Username or email").fill("dana"); form.get_by_label("Password").fill(SECRET); form.get_by_label("research").check(); form.get_by_role("button", name="Save login").click()
until(lambda: vault(T)["logins"], 8); p.wait_for_timeout(400); v = vault(T)
check("saving a login puts the form away and gives the ticked agent access", form.count() == 0 and v["logins"][0]["access"] == [K1], v)
check("the saved password is nowhere on the page", SECRET not in p.content())
li = p.locator("ul[aria-label='Logins'] > li").first; li.get_by_label("support").check(); p.wait_for_timeout(700)
check("ticking another agent on a login gives it access", sorted(vault(T)["logins"][0]["access"]) == sorted([K1, K2]))
li.get_by_label("research").uncheck(); p.wait_for_timeout(700)
check("unticking an agent takes its access away", vault(T)["logins"][0]["access"] == [K2])
shot(p, "dashboard-09-vault")
p.goto(WEB + f"/vault?site=github.com&agent={K1}"); settle(p, 700)
allow = p.get_by_role("button", name=re.compile("research"))
check("an agent's link to a saved login opens on it, with a button to allow that agent and no form", allow.count() == 1 and p.locator("form").count() == 0)
allow.click(); p.wait_for_timeout(800)
check("allowing gives the agent access, and the link comes out of the address bar", sorted(vault(T)["logins"][0]["access"]) == sorted([K1, K2]) and p.url == WEB + "/vault", p.url)
p.goto(WEB + f"/vault?add=gitlab.com&agent={K2}"); settle(p, 700); form = p.locator("form[aria-label='Add a login']")
check("an agent's link for a site with no login opens the form with the site filled in and that agent ticked", form.count() == 1 and form.get_by_label("Site").input_value() == "gitlab.com" and form.get_by_label("support").is_checked() and not form.get_by_label("research").is_checked(), form.inner_text())
form.get_by_role("button", name="Cancel").click()
li = p.locator("ul[aria-label='Logins'] > li").first; li.get_by_role("button", name="Delete").click(); li.get_by_role("button", name="Delete login").click(); p.wait_for_timeout(700)
check("a login is deleted after a second press", vault(T)["logins"] == [])
check("no reply about the vault carried the password", not api.leaks(SECRET))

# ---- plan and billing
plans = http("GET", "/api/admin/overview", tok=T)[1]["plans"]; paid = [x for x in plans if x["price"] > 0]
p.goto(WEB + "/dashboard/billing"); settle(p); t = main_text(p)
check("billing names every plan with its price, and the plan the account is on", all(x["name"] in t for x in plans) and all(f'${x["price"]}' in t for x in paid) and me["plan"]["name"] in t, t)
check("with payments off on this server, nothing offers a checkout", p.get_by_role("button", name=re.compile("Upgrade")).count() == 0)
shot(p, "dashboard-10-billing")
calls = []


def me_with(**change):
    def h(r):
        resp = r.fetch(); j = resp.json(); j["billing"].update(change.get("billing", {}))
        if "plan" in change: j["plan"] = change["plan"]
        r.fulfill(response=resp, json=j)
    return h


def pay(r):
    calls.append((r.request.url.split("/api/")[1], json.loads(r.request.post_data) if r.request.post_data else None)); r.fulfill(status=200, json={"url": WEB + "/pricing?paid=1"})


# The payment provider is never called from a test: the page's requests to start a checkout stop here.
ctx.route(B + "/api/auth/me", me_with(billing={"available": True})); ctx.route(B + "/api/billing/**", pay)
p.goto(WEB + "/dashboard/billing"); settle(p)
upgrade = lambda x: p.get_by_role("button", name=re.compile("Upgrade.*" + re.escape(x["name"])))
check("with payments on, each paid plan above the account's has an upgrade button", all(upgrade(x).count() == 1 for x in paid), [x["name"] for x in paid if upgrade(x).count() != 1])
top = max(paid, key=lambda x: x["price"]); low = min(paid, key=lambda x: x["price"])
upgrade(top).click(); p.wait_for_url("**/pricing?paid=1", timeout=8000)
check("Upgrade asks the API for a checkout for that plan and goes where it says", calls == [("billing/create-checkout-session", {"plan": top["id"]})], calls)
calls.clear(); p.goto(WEB + "/login?plan=" + low["id"]); p.wait_for_url("**/pricing?paid=1", timeout=8000)
check("a plan picked on the pricing table goes straight to its checkout after signing in", calls == [("billing/create-checkout-session", {"plan": low["id"]})], calls)
ctx.unroute(B + "/api/auth/me"); ctx.route(B + "/api/auth/me", me_with(billing={"available": True, "subscribed": True}, plan={**low, "browsers": 2}))
calls.clear(); p.goto(WEB + "/dashboard/billing"); settle(p)
manage = p.get_by_role("button", name="Manage billing")
check("a paying account can manage its billing and upgrade to the plan above", manage.count() == 1 and upgrade(top).count() == 1 and upgrade(low).count() == 0, main_text(p))
manage.click(); p.wait_for_url("**/pricing?paid=1", timeout=8000)
check("Manage billing opens the billing portal", [c[0] for c in calls] == ["billing/create-portal-session"], calls)
p.goto(WEB + "/dashboard"); settle(p); usual = set(main_text(p).splitlines())
p.goto(WEB + "/dashboard?upgraded=1"); settle(p)
check("back from paying, the overview tells the person something it does not say otherwise", set(main_text(p).splitlines()) - usual)
ctx.unroute(B + "/api/auth/me"); ctx.unroute(B + "/api/billing/**")

# ---- admin
p.goto(WEB + "/admin"); settle(p); t = main_text(p)
adm = http("GET", "/api/admin/overview", tok=T)[1]
check("the admin overview shows this month's sessions and the latest sign-ups", "other@acme.test" in t and "owner@acme.test" in t and str(adm["totals"]["sessions_month"]) in t, t)
shot(p, "dashboard-11-admin-overview")
sidebar(p, "/admin/accounts").first.click(); p.wait_for_url("**/admin/accounts"); settle(p, 300)
rows = p.locator("main table tbody tr")
check("admin accounts lists every account", rows.count() == 2 and all(any(e in x for x in rows.all_inner_texts()) for e in ("owner@acme.test", "other@acme.test")), rows.all_inner_texts())
p.fill("#find", "OTHER"); p.wait_for_timeout(150); check("the search narrows by email, in any case", rows.count() == 1 and "other@acme.test" in rows.first.inner_text())
p.fill("#find", "zzz"); p.wait_for_timeout(150); check("a search with no match lists no account", rows.filter(has_text="@acme.test").count() == 0); p.fill("#find", "")
p.goto(WEB + "/admin/sessions"); settle(p); rows = p.locator("main table tbody tr")
check("admin sessions shows who opened each session", rows.count() == SEEDED + 1 and all("owner@acme.test" in x for x in rows.all_inner_texts()))
p.goto(WEB + "/admin/system"); settle(p); marks = [i.get_attribute("data-ok") for i in p.locator("ul[aria-label='Security checks'] li").all()]
sec = adm["security"]; wrong = (not sec["vault_key"]) + (sec["profiles_plain"] > 0) + (not sec["browser_token"])
check("admin system marks each security check that fails: here an unencrypted profile and a browser with no token", sec["profiles_plain"] == 1 and marks.count("false") == wrong and "true" in marks, (marks, sec))
shot(p, "dashboard-14-admin-system")
p.get_by_role("button", name="Refresh").click(); p.wait_for_timeout(500); check("Refresh reads again without leaving the page", p.url.endswith("/admin/system") and p.locator("h1").count() == 1)

# ---- account, keyboard, sign out
p.goto(WEB + "/dashboard/account"); settle(p); t = main_text(p)
check("the account page shows the email and an address to write to", "owner@acme.test" in t and p.locator("main a[href^='mailto:']").count() >= 1, t)
p.keyboard.press("Tab"); p.keyboard.press("Tab")
f = p.evaluate("({tag:document.activeElement.tagName,o:getComputedStyle(document.activeElement).outlineStyle})")
check("the keyboard reaches the navigation, with a focus ring that can be seen", f["tag"] == "A" and f["o"] != "none", f)
for _ in range(3): p.keyboard.press("Tab")
p.keyboard.press("Enter"); p.wait_for_timeout(500); check("Enter on a focused section opens it", p.url != WEB + "/dashboard/account" and p.locator("h1").count() == 1, p.url)
p.goto(WEB + "/dashboard/account"); settle(p)
p.locator("main").get_by_role("button", name="Sign out").click(); p.wait_for_url(WEB + "/", timeout=8000)
check("Sign out ends the session in this browser and on the server", p.evaluate("localStorage.getItem('trased_session')") is None and http("GET", "/api/auth/me", tok=T)[0] == 401)
p.goto(WEB + "/dashboard"); p.wait_for_url("**/login", timeout=8000); check("after signing out the dashboard sends you to sign in", p.url.endswith("/login"), p.url)

# ---- a hand-off link wins over a remembered page
hand = "/handoff/" + "ab" * 32
p.evaluate(f"localStorage.setItem('trased_return','/dashboard/keys'); localStorage.setItem('trased_return_handoff', JSON.stringify({{path:'{hand}',at:Date.now()}}))")
T = api.signin("owner@acme.test"); p.goto(WEB + "/auth/done#token=" + T); p.wait_for_url("**" + hand, timeout=8000)
check("a waiting hand-off is where a sign-in lands, ahead of a remembered page", p.url == WEB + hand)

# ---- someone who is not an admin
p.goto(WEB + "/login"); signout_local(); p.goto(WEB + "/auth/done#token=" + T2); p.wait_for_url("**/dashboard", timeout=8000); settle(p)
check("without admin rights the sidebar has every section and no admin page", all(sidebar(p, a).count() >= 1 for a in USER) and p.locator("aside nav a[href^='/admin']").count() == 0)
p.goto(WEB + "/admin/accounts"); p.wait_for_url("**/dashboard", timeout=8000); settle(p, 300)
check("opening an admin address lands back on the dashboard, and the API gives away nothing", p.url == WEB + "/dashboard" and "owner@acme.test" not in p.content() and http("GET", "/api/admin/overview", tok=T2)[0] == 404)
check("no page threw a script error on the desktop", errors == [], errors)
ctx.close()

# ---- a phone
ph = ctx_of(390, 844, device_scale_factor=2, is_mobile=True, has_touch=True); q = ph.new_page(); perr = []; q.on("pageerror", lambda e: perr.append(str(e))); vs = q.viewport_size
T = api.signin("owner@acme.test"); q.goto(WEB + "/auth/done#token=" + T); q.wait_for_url("**/dashboard", timeout=8000); settle(q)
wide = {}
for a in USER + ADMIN:
    q.goto(WEB + a); settle(q, 350); wide[a] = q.evaluate("[document.documentElement.scrollWidth, innerWidth, document.querySelector('aside') ? getComputedStyle(document.querySelector('aside')).display : '']")
    shot(q, "dashboard-phone-" + a.strip("/").replace("/", "-"))
check("phone: no page is wider than the screen, and the sidebar is put away", all(w[0] <= w[1] and w[2] == "none" for w in wide.values()), wide)
q.goto(WEB + "/dashboard"); settle(q)
menu = q.get_by_role("button", name=re.compile("menu", re.I))
check("phone: the top bar has a button for the menu", menu.first.is_visible())
menu.first.click(); d = q.get_by_role("dialog"); q.wait_for_timeout(250)
check("phone: the menu holds the same navigation, admin pages included, and who is signed in", all(d.locator(f"nav a[href='{a}']").count() >= 1 for a in USER + ADMIN) and "owner@acme.test" in d.inner_text(), d.inner_text())
d.locator("nav a[href='/dashboard/keys']").first.click(); q.wait_for_url("**/dashboard/keys"); q.wait_for_timeout(350)
check("phone: choosing a section opens it and puts the menu away", q.get_by_role("dialog").count() == 0 and q.locator("h1").count() == 1)
fits = lambda box: box["x"] >= 0 and box["x"] + box["width"] <= vs["width"] and box["y"] >= 0 and box["y"] + box["height"] <= vs["height"]
no_sideways = lambda: q.evaluate("document.documentElement.scrollWidth") <= vs["width"]
q.locator("main").get_by_role("button", name="Create key").first.click(); d = q.get_by_role("dialog"); q.wait_for_timeout(250)
check("phone: the create-key window fits the screen", fits(d.bounding_box()), d.bounding_box())
d.locator("input").fill("phone"); d.get_by_role("button", name="Create key").click(); q.wait_for_selector("[data-testid=new-key]"); q.wait_for_timeout(200)
check("phone: the new key fits the screen too", d.bounding_box()["x"] + d.bounding_box()["width"] <= vs["width"] and no_sideways(), d.bounding_box())
d.get_by_role("button", name="Done").click(); q.wait_for_timeout(400)
check("phone: the key made there is listed", q.locator("ul[aria-label='API keys'] li").filter(has_text="phone").count() == 1)
q.goto(WEB + "/vault"); settle(q); q.locator("main").get_by_role("button", name="Add a login").click(); q.wait_for_timeout(250)
check("phone: the vault's form fits the screen", no_sideways() and q.locator("form[aria-label='Add a login']").count() == 1)
small = q.evaluate("[...document.querySelectorAll('main button, main a[class*=h-]')].filter(e=>e.offsetParent && e.getBoundingClientRect().height<32).map(e=>e.innerText)")
check("phone: nothing to press is too short for a finger", small == [], small)
check("phone: no page threw a script error", perr == [], perr)
ph.close(); br.close()
finish()
