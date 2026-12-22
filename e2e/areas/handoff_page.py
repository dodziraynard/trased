"""The hand-off page, used as a person would use it: on a phone-sized touch screen, then a desktop.

The agent gives its person a link. These checks cover what that person meets when they open
it: signing in first, seeing and working the agent's browser, typing a password the agent
never sees, each way it can end, and a connection that drops.
"""
import json, os, re, subprocess, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *
from playwright.sync_api import sync_playwright

ensure_services(); build(); PARTNER = "partner.test"   # the practice site under a second name: another site, to a browser
container(1, allow=[f"{PARTNER}:{port_for('E2E_SITE_PORT')}"], hosts=[f"{PARTNER}:{HOST_FROM_CONTAINER}"]); site = Site()
api = Api(fresh_db("trased_e2e_handoff_page")).start()
WEB = serve_site(api); http = api.http3; SITE = site.url; LOG = api.log
PW="Human-Typed-Pass-77!&z"; PW2="Desk-Typed-Pass-88#q"
IPHONE="Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1"
DESK="Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
def ctx(browser, phone):
    return guard(browser.new_context(**(dict(viewport={"width":390,"height":844}, device_scale_factor=3, is_mobile=True, has_touch=True, user_agent=IPHONE) if phone else dict(viewport={"width":1280,"height":800}, user_agent=DESK))))
def phase(p, want, secs=15):
    try: p.wait_for_selector(f"main[data-handoff={want}]", timeout=secs*1000); return True
    except Exception: return p.get_attribute("main","data-handoff")
def rects(browser, path, box, phone, cookies=None):
    """Where the fixture page's controls sit at this screen size, read from a plain copy of the page."""
    c=guard(browser.new_context(viewport={"width":int(box["width"]),"height":int(box["height"])}, **(dict(device_scale_factor=2,is_mobile=True,has_touch=True) if phone else {})))
    p=c.new_page(); p.goto(site.local+path)
    out=p.evaluate("()=>Object.fromEntries([...document.querySelectorAll('input:not([type=hidden]),button')].map(e=>{const r=e.getBoundingClientRect();return [e.name||e.id||e.textContent.trim(),{x:r.x+r.width/2,y:r.y+r.height/2}]}))")
    c.close(); return out
def agent_wait(sid,hid,key,want,secs=12):
    t=time.time()
    while time.time()-t<secs:
        v=http("GET",f"/v1/sessions/{sid}/handoff?id={hid}&wait=2",tok=key)[2]
        if v.get("status")==want: return v
    return v
T=api.signin("owner@acme.test"); T2=api.signin("other@acme.test")
KEY=http("POST","/api/keys",{"name":"agent"},T)[2]["key"]
site.post("/signup",{"email":"mine@acme.test","password":PW,"confirm":PW}); site.post("/signup",{"email":"desk@acme.test","password":PW2,"confirm":PW2})
sid=http("POST","/v1/sessions",{"url":SITE+"/login","profile":"phone"},KEY)[2]["id"]
h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Sign in to Acme so I can download the March invoice"},KEY)[2]; hid=h["id"]; link=h["url"]; token=link.rsplit("/",1)[1]
pw=sync_playwright().start()
b=pw.chromium.launch(channel="chromium")
# ---- phone ----
c=ctx(b,True); p=c.new_page(); errors=[]; p.on("pageerror", lambda e: errors.append(str(e)))
r=p.goto(link)
check("the link serves the app with 200, no-referrer, noindex and no-store", r.status==200 and r.headers.get("referrer-policy")=="no-referrer" and "noindex" in r.headers.get("x-robots-tag","") and r.headers.get("cache-control")=="no-store", r.headers)
p.wait_for_url("**/login", timeout=10000)
check("signed out: sent to sign in, with the page remembered", p.url.endswith("/login") and token in (p.evaluate("localStorage.getItem('trased_return_handoff')") or ""), p.url)
shot(p,"handoff_page-01-phone-login")
p.goto(WEB+"/auth/done#token="+T)
p.wait_for_url("**/handoff/*", timeout=10000)
check("after signing in, back on the hand-off page", p.url==link and p.evaluate("localStorage.getItem('trased_return_handoff')") is None, p.url)
check("the page goes live", phase(p,"live")==True, phase(p,"live",1))
metas=p.evaluate("()=>[document.querySelector('meta[name=robots]')?.content, document.querySelector('meta[name=referrer]')?.content]")
check("the page itself says noindex and no-referrer", "noindex" in (metas[0] or "") and metas[1]=="no-referrer", metas)
check("the bar names the real site and the agent's reason", p.inner_text("[data-testid=site]").startswith(site.host) and "March invoice" in p.inner_text("[data-testid=reason]"), p.inner_text("header"))
check("a site without https is marked as such beside its name", p.inner_text("[data-testid=site]").strip()!=site.host, p.inner_text("[data-testid=site]"))
p.wait_for_function("()=>{const c=document.querySelector('canvas');return c.width>300 && c.getContext('2d').getImageData(c.width/2|0,40,1,1).data[3]===255}", timeout=10000)
box=p.locator("canvas").bounding_box()
view=p.viewport_size
check("the picture fills the room between the bars, at the phone's own width", abs(box["width"]-view["width"])<1 and box["y"]>0 and box["y"]+box["height"]<=view["height"]+1 and box["height"]>view["height"]*0.7, box)
p.locator("[data-testid=reason]").tap()
check("a tap on the cut-off reason shows all of it", p.inner_text("[data-testid=whole-reason]").endswith("download the March invoice"), p.inner_text("main")[:200])
shot(p,"handoff_page-02b-phone-reason"); p.locator("[data-testid=whole-reason]").tap()
shot(p,"handoff_page-02-phone-live")
at=rects(b,"/login",box,True)
s,_,v=http("GET",f"/v1/sessions/{sid}/look",tok=KEY); check("with a person in, the agent is still kept out", s==409, (s,v))
# a second window, and another account
c2=ctx(b,True); c2.add_init_script(f"localStorage.setItem('trased_session','{T}')"); p2=c2.new_page(); p2.goto(link)
why_window=p2.inner_text("[data-testid=refused]") if phase(p2,"refused")==True else ""
check("a second window is refused, and says why", bool(why_window.strip()), p2.inner_text("main"))
shot(p2,"handoff_page-03-phone-second-window"); c2.close()
c3=ctx(b,True); c3.add_init_script(f"localStorage.setItem('trased_session','{T2}')"); p3=c3.new_page(); p3.goto(link)
why_account=p3.inner_text("[data-testid=refused]") if phase(p3,"refused")==True else ""
check("another account is refused, for a reason of its own", bool(why_account.strip()) and why_account!=why_window, p3.inner_text("main"))
c3.close()
check("the first window is still live after both", p.get_attribute("main","data-handoff")=="live")
# tap the email field: the keyboard bar must take focus inside the tap
active=lambda: p.evaluate("()=>{const a=document.activeElement;return a&&a.dataset.testid==='typing'?{type:a.type,mode:a.inputMode,value:a.value}:null}")
p.touchscreen.tap(box["x"]+at["email"]["x"], box["y"]+at["email"]["y"])
a=active(); check("tapping the email field focuses a real email input at once", a and a["type"]=="email", a)
p.keyboard.type("mine@acme.test", delay=15)
shot(p,"handoff_page-04-phone-typing-email")
p.touchscreen.tap(box["x"]+at["password"]["x"], box["y"]+at["password"]["y"])
a=active(); check("tapping the password field switches it to a password input, emptied", a and a["type"]=="password" and a["value"]=="", a)
p.keyboard.type(PW, delay=15)
time.sleep(0.6); shot(p,"handoff_page-05-phone-typing-password")
# Hide, then a tap on the same field brings the bar back
p.get_by_role("button",name="Hide").tap(); check("Hide puts the bar away", active() is None)
p.touchscreen.tap(box["x"]+at["password"]["x"], box["y"]+at["password"]["y"]); a=active(); check("a tap on the same field brings the bar back", a and a["type"]=="password", a)
p.keyboard.type(PW, delay=15)   # a secret field starts empty, so this replaces what was there
p.keyboard.press("Enter")
p.wait_for_function("()=>!document.querySelector('[data-testid=site]').textContent.includes('nothing')", timeout=3000)
t=time.time(); done=False
while time.time()-t<8 and not done: done = site.debug()["last"]["attempts"][-1:]==[PW]; time.sleep(0.2)
check("the site got exactly the password that was typed", done, site.debug()["last"]["attempts"])
time.sleep(1.0); check("the bar closes when the page moves on", active() is None, active())
shot(p,"handoff_page-06-phone-signed-in")
p.get_by_role("button",name="Done").tap()
said_done=p.inner_text("[data-testid=ended]") if phase(p,"ended")==True else ""
check("Done ends it, and the page says so", bool(said_done.strip()), p.inner_text("main"))
shot(p,"handoff_page-07-phone-done")
check("no script errors on the phone", errors==[], errors)
v=agent_wait(sid,hid,KEY,"done"); check("the agent is told it is done", v.get("status")=="done", v)
s,_,v=http("GET",f"/v1/sessions/{sid}/look",tok=KEY); check("the agent is back in, on a signed-in page", s==200 and "Signed in as mine@acme.test" in json.dumps(v), (s,str(v)[:200]))
p.reload(); check("the link is dead once used", phase(p,"refused")==True, p.inner_text("main"))
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
sid=http("POST","/v1/sessions",{"url":SITE+"/","profile":"phone"},KEY)[2]["id"]
s,_,v=http("GET",f"/v1/sessions/{sid}/look",tok=KEY); check("a new session with that profile starts signed in", "Signed in as mine@acme.test" in json.dumps(v), str(v)[:200])
http("DELETE",f"/v1/sessions/{sid}",tok=KEY)

# ---- phone: a long page ----
sid=http("POST","/v1/sessions",{"url":SITE+"/long"},KEY)[2]["id"]
h=http("POST",f"/v1/sessions/{sid}/handoff",{},KEY)[2]; hid=h["id"]
c=ctx(b,True); c.add_init_script(f"localStorage.setItem('trased_session','{T}')"); p=c.new_page(); p.goto(h["url"]); phase(p,"live")
check("with no reason given, the bar still says what this is", bool(p.inner_text("[data-testid=reason]").strip()), p.inner_text("header"))
box=p.locator("canvas").bounding_box(); time.sleep(0.8)
before=p.evaluate("()=>{const c=document.querySelector('canvas');return c.toDataURL().length}")
p.mouse.move(box["x"]+200, box["y"]+500)
cdp=c.new_cdp_session(p)   # a real finger drag
for typ,y in (("touchStart",600),("touchMove",500),("touchMove",350),("touchMove",200),("touchMove",120)):
    cdp.send("Input.dispatchTouchEvent",{"type":typ,"touchPoints":[{"x":200,"y":y}]}); time.sleep(0.05)
cdp.send("Input.dispatchTouchEvent",{"type":"touchEnd","touchPoints":[]}); time.sleep(1.2)
after=p.evaluate("()=>{const c=document.querySelector('canvas');return c.toDataURL().length}")
check("dragging a finger scrolls the real page", before!=after, (before,after))
p.get_by_role("button",name="Cancel").tap()
said_cancel=p.inner_text("[data-testid=ended]") if phase(p,"ended")==True else ""
check("Cancel ends it, and the page says something other than for Done", bool(said_cancel.strip()) and said_cancel!=said_done, p.inner_text("main"))
shot(p,"handoff_page-09-phone-cancelled")
v=agent_wait(sid,hid,KEY,"cancelled"); check("the agent is told it was cancelled", v.get("status")=="cancelled", v)
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)

# ---- phone: a sign-in form inside a frame from another site ----
sid=http("POST","/v1/sessions",{"url":SITE+"/embedded?on="+PARTNER},KEY)[2]["id"]
h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Sign in"},KEY)[2]; hid=h["id"]
c=ctx(b,True); c.add_init_script(f"localStorage.setItem('trased_session','{T}')"); p=c.new_page(); p.goto(h["url"]); phase(p,"live"); time.sleep(1.2)
check("a site without https says so in words on a phone too", p.get_by_text("Not encrypted",exact=True).is_visible(), p.inner_text("header"))
box=p.locator("canvas").bounding_box()
c2=guard(b.new_context(viewport={"width":int(box["width"]),"height":int(box["height"])},device_scale_factor=2,is_mobile=True,has_touch=True)); q=c2.new_page(); q.goto(site.local+"/embedded?on="+PARTNER,wait_until="commit"); q.locator("iframe").wait_for(); fr=q.locator("iframe").bounding_box(); c2.close()
inside=rects(b,"/login",fr,True)
tap=lambda n: p.touchscreen.tap(box["x"]+fr["x"]+inside[n]["x"], box["y"]+fr["y"]+inside[n]["y"])
n=len(site.debug()["last"]["attempts"])
tap("email"); a=active(); check("a tap inside a frame brings the keyboard up, and what is typed there is not shown in the bar", a and a["type"]=="password", a); p.keyboard.type("mine@acme.test", delay=15); time.sleep(0.4)
tap("password"); time.sleep(0.4); p.keyboard.type(PW, delay=15); time.sleep(0.5); shot(p,"handoff_page-08-phone-framed"); p.keyboard.press("Enter")
t=time.time()
while time.time()-t<8 and len(site.debug()["last"]["attempts"])==n: time.sleep(0.2)
# The launcher gives its browsers no second name for the practice site, so there the frame stays empty.
if not LAUNCHER: check("a sign-in form inside a frame can be filled in and sent from a phone", site.debug()["last"]["attempts"][n:]==[PW], site.debug()["last"]["attempts"][n:])
if active(): p.get_by_role("button",name="Hide").tap()
p.get_by_role("button",name="Done").tap(); phase(p,"ended"); agent_wait(sid,hid,KEY,"done")
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)

# ---- desktop ----
sid=http("POST","/v1/sessions",{"url":SITE+"/probe","profile":"desk"},KEY)[2]["id"]
h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Sign in to Acme"},KEY)[2]; hid=h["id"]; link2=h["url"]; token2=link2.rsplit("/",1)[1]
c=ctx(b,False); c.add_init_script(f"localStorage.setItem('trased_session','{T}')"); c.grant_permissions(["clipboard-read","clipboard-write"]); p=c.new_page(); errors=[]; p.on("pageerror", lambda e: errors.append(str(e)))
p.goto(link2); check("desktop: already signed in, straight to live", phase(p,"live")==True, phase(p,"live",1))
box=p.locator("canvas").bounding_box()
view=p.viewport_size
check("desktop: the picture is all the room under the bar", abs(box["width"]-view["width"])<1 and box["y"]>0 and box["y"]+box["height"]<=view["height"]+1 and box["height"]>view["height"]*0.7, box)
time.sleep(1.5)
probe=site.debug()["last"]["probe"]
check("the site's own scripts cannot see the reporter or its channel", len(probe)>=3 and set(probe)=={"undefined,undefined,0"}, probe[-5:])
# go to the sign-in page by typing nothing: the agent left us on /probe, so use the page's own link bar? There is none; reload and back are tested below.
at=rects(b,"/probe",box,False)
p.mouse.click(box["x"]+at["note"]["x"], box["y"]+at["note"]["y"]); p.keyboard.type("hello"); p.keyboard.press("Backspace")
p.evaluate("navigator.clipboard.writeText(' pasted')"); p.keyboard.press("Control+V"); time.sleep(0.8)
shot(p,"handoff_page-10-desktop-live")
p.get_by_role("button",name="Cancel").click(); phase(p,"ended")
agent_wait(sid,hid,KEY,"cancelled")
typed=json.dumps(http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[2])
check("desktop: mouse click, keys, Backspace and paste all reached the page", "hell pasted" in typed, typed[:600])
http("POST",f"/v1/sessions/{sid}/navigate",{"url":SITE+"/"},KEY); http("POST",f"/v1/sessions/{sid}/navigate",{"url":SITE+"/long"},KEY); http("POST",f"/v1/sessions/{sid}/navigate",{"url":SITE+"/login"},KEY)
h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Sign in to Acme"},KEY)[2]; hid=h["id"]
p.goto(h["url"]); check("desktop: a second hand-off on the same session opens", phase(p,"live")==True)
box=p.locator("canvas").bounding_box()
p.get_by_role("button",name="Back").click(); time.sleep(1.2)
p.mouse.move(box["x"]+600, box["y"]+300); p.mouse.wheel(0, 1500); time.sleep(1.0)
shot(p,"handoff_page-11-desktop-back-wheel")
p.get_by_role("button",name="Cancel").click(); phase(p,"ended"); agent_wait(sid,hid,KEY,"cancelled")
look=json.dumps(http("GET",f"/v1/sessions/{sid}",tok=KEY)[2])
check("desktop: Back went back a page", "/long" in look, look[:300])
# A link sent to the person opens here, not in their own browser; what the agent may not open, they may not either.
http("POST",f"/v1/sessions/{sid}/navigate",{"url":SITE+"/login"},KEY)
h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Sign in to Acme"},KEY)[2]; hid=h["id"]
p.goto(h["url"]); phase(p,"live"); link=p.get_by_test_id("link")
p.get_by_test_id("site").click(); link.get_by_role("textbox").wait_for()
for bad in ("javascript:alert(1)","file:///etc/passwd","https://user:pw@example.com/"):
    link.get_by_role("textbox").fill(bad); p.get_by_role("button",name="Open",exact=True).click()
    said=p.get_by_role("alert"); said.wait_for(); check(f"a pasted {bad.split(':')[0]} link the browser may not open is refused, and says so", "opened" in said.inner_text(), said.inner_text())
shot(p,"handoff_page-11b-desktop-link-refused")
def open_(to): link.get_by_role("textbox").fill(to); p.get_by_role("button",name="Open",exact=True).click()
for name,to in (("a page that can't be reached",SITE.rsplit(":",1)[0]+":1/"),("a link with no page behind it",SITE+"/nothing")):
    open_(to); p.get_by_role("alert").wait_for(); time.sleep(0.8)
    check(f"{name}: it says so, and goes on saying it", p.get_by_role("alert").count()==1 and link.count()==1, p.inner_text("main"))
open_(SITE+"/login"); link.wait_for(state="detached")
p.get_by_test_id("site").click(); open_(SITE+"/login#access_token=1")
try: link.wait_for(state="detached", timeout=5000); closed=True
except Exception: closed=False
check("a link to the page already open, with a new #part, closes the box", closed)
p.get_by_test_id("site").click(); open_(SITE+"/slow?s=8"); p.get_by_role("status").wait_for(); time.sleep(0.5); shot(p,"handoff_page-11b-desktop-link-opening")
t=time.time(); p.get_by_role("button",name="Close",exact=True).click(); p.get_by_role("button",name="Cancel",exact=True).click()
ended=phase(p,"ended",5); check("a slow link does not hold up Cancel", ended==True and time.time()-t<3, (ended,time.time()-t)); agent_wait(sid,hid,KEY,"cancelled")
http("POST",f"/v1/sessions/{sid}/navigate",{"url":SITE+"/login"},KEY)
h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Sign in to Acme"},KEY)[2]; hid=h["id"]
p.goto(h["url"]); phase(p,"live"); p.get_by_test_id("site").click(); link.get_by_role("textbox").wait_for()
p.evaluate("u=>navigator.clipboard.writeText(u)", SITE+"/long?from=email"); link.get_by_role("textbox").fill(""); p.keyboard.press("Control+V"); time.sleep(0.3)
check("a link pasted into the box stays in the box, not in the page", link.get_by_role("textbox").input_value()==SITE+"/long?from=email", link.get_by_role("textbox").input_value())
p.keyboard.press("Enter"); link.wait_for(state="detached"); time.sleep(0.8); shot(p,"handoff_page-11c-desktop-link-opened")
p.get_by_role("button",name="Done").click(); phase(p,"ended"); agent_wait(sid,hid,KEY,"done")
look=json.dumps(http("GET",f"/v1/sessions/{sid}",tok=KEY)[2])
check("a pasted link opened in the agent's browser, and the box closed", "/long?from=email" in look, look[:300])
http("POST",f"/v1/sessions/{sid}/navigate",{"url":SITE+"/login"},KEY)
h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Sign in to Acme"},KEY)[2]; hid=h["id"]
p.goto(h["url"]); phase(p,"live"); box=p.locator("canvas").bounding_box(); at=rects(b,"/login",box,False)
p.mouse.click(box["x"]+at["email"]["x"], box["y"]+at["email"]["y"]); p.keyboard.type("desk@acme.test"); p.keyboard.press("Tab"); p.keyboard.type(PW2)
n=len(site.debug()["last"]["attempts"]); p.get_by_role("button",name="Reload").click(); time.sleep(1.2)
p.mouse.click(box["x"]+at["email"]["x"], box["y"]+at["email"]["y"]); p.keyboard.type("desk@acme.test"); p.keyboard.press("Tab"); p.keyboard.type(PW2); p.keyboard.press("Enter")
t=time.time(); done=False
while time.time()-t<8 and not done: done = site.debug()["last"]["attempts"][n:]==[PW2]; time.sleep(0.2)
check("desktop: Reload cleared the form, then click, type, Tab, type, Enter signed in with the exact password", done, site.debug()["last"]["attempts"][n:])
time.sleep(0.8); shot(p,"handoff_page-12-desktop-signed-in")
p.get_by_role("button",name="Done").click()
check("desktop: Done ends it", phase(p,"ended")==True)
agent_wait(sid,hid,KEY,"done")
look=json.dumps(http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[2]); check("desktop: the agent is back in and signed in", "Signed in as desk@acme.test" in look, look[:300])
check("no script errors on desktop", errors==[], errors)
# the session closing under the page
http("POST",f"/v1/sessions/{sid}/navigate",{"url":SITE+"/login"},KEY)
h=http("POST",f"/v1/sessions/{sid}/handoff",{},KEY)[2]; p.goto(h["url"]); phase(p,"live")
http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
said=p.inner_text("[data-testid=ended]") if phase(p,"ended")==True else ""
check("the agent closing the session ends the page, which says what happened", bool(said.strip()) and said not in (said_done,said_cancel), p.inner_text("main"))
shot(p,"handoff_page-13-desktop-session-closed")
# expiry, as the page shows it
api.restart(TRASED_HANDOFF_CONTROL_SECONDS="4")
sid=http("POST","/v1/sessions",{"url":SITE+"/login"},KEY)[2]["id"]
h=http("POST",f"/v1/sessions/{sid}/handoff",{},KEY)[2]; p.goto(h["url"]); phase(p,"live")
clock=p.inner_text("[aria-label='Time left']"); time.sleep(1.2)
check("the clock counts down", p.locator("[aria-label='Time left']").count()==0 or p.inner_text("[aria-label='Time left']")!=clock, clock)
said=p.inner_text("[data-testid=ended]") if phase(p,"ended",10)==True else ""
check("time running out ends the page, which says what happened", bool(said.strip()) and said not in (said_done,said_cancel), p.inner_text("main"))
# a dropped connection
http("DELETE",f"/v1/sessions/{sid}",tok=KEY)   # sessions now outlive a restart: close it, or the plan's one browser is still taken
api.restart(); sid=http("POST","/v1/sessions",{"url":SITE+"/login"},KEY)[2]["id"]
h=http("POST",f"/v1/sessions/{sid}/handoff",{},KEY)[2]
socks=[]
def through(ws):
    socks.append(ws)
    ws.connect_to_server()
p.route_web_socket("**/api/handoff/**", through)
p.goto(h["url"]); phase(p,"live"); n=len(socks); socks[-1].close()
check("a dropped connection comes back by itself", phase(p,"live",10)==True and len(socks)==n+1, (len(socks),n,p.inner_text("main")))
api.stop()      # the service goes away for longer than the page keeps trying
check("a connection that stays down offers Reconnect", phase(p,"lost",30)==True and p.get_by_role("button",name="Reconnect").count()==1, p.inner_text("main"))
api.start()     # and comes back: the session and its hand-off were picked up
shot(p,"handoff_page-14-desktop-lost")
p.get_by_role("button",name="Reconnect").click()
check("and Reconnect brings the same browser back, after a restart of the service", phase(p,"live")==True, phase(p,"live",1))
asked=[]; p.on("request", lambda r: asked.append(r.url) if "/api/handoff/" in r.url else None)
p.goto(WEB+"/handoff/nothex"); check("a malformed link is refused on the spot, without asking the server", phase(p,"refused")==True and not asked, asked)
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)

# ---- the question Done asks when a password was typed and the site's own button never pressed
errors2=[]
def opened(b, path, phone):
    sid=http("POST","/v1/sessions",{"url":SITE+path},KEY)[2]["id"]
    h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Sign in"},KEY)[2]
    c=ctx(b,phone)
    c.add_init_script(f"localStorage.setItem('trased_session','{T}')"); p=c.new_page(); p.on("pageerror", lambda e: errors2.append(str(e)))
    p.goto(h["url"]); p.wait_for_selector("main[data-handoff=live]", timeout=15000)
    p.wait_for_function("()=>{const c=document.querySelector('canvas');return c.width>300 && c.getContext('2d').getImageData(c.width/2|0,40,1,1).data[3]===255}", timeout=10000)
    return sid,h["id"],c,p,p.locator("canvas").bounding_box()
status=lambda sid,hid: http("GET",f"/v1/sessions/{sid}/handoff?id={hid}",tok=KEY)[2]["status"]
# desktop: nothing typed
sid,hid,c,p,box=opened(b,"/login",False)
p.get_by_role("button",name="Done",exact=True).click()
check("nothing typed: Done hands back at once", until(lambda: p.get_attribute("main","data-handoff")=="ended") and status(sid,hid)=="done", status(sid,hid))
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
# desktop: only the email typed
sid,hid,c,p,box=opened(b,"/login",False); at=rects(b,"/login",box,False)
p.mouse.click(box["x"]+at["email"]["x"], box["y"]+at["email"]["y"]); time.sleep(0.4); p.keyboard.type("mine@acme.test", delay=10)
p.get_by_role("button",name="Done",exact=True).click()
check("only an email typed: Done hands back at once", until(lambda: p.get_attribute("main","data-handoff")=="ended"), p.get_attribute("main","data-handoff"))
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
# desktop: password typed, Done, Go back, Done again
sid,hid,c,p,box=opened(b,"/login",False)
p.mouse.click(box["x"]+at["password"]["x"], box["y"]+at["password"]["y"]); time.sleep(0.4); p.keyboard.type(PW, delay=10); time.sleep(0.3)
p.get_by_role("button",name="Done",exact=True).click()
q=until(lambda: p.locator("[data-testid=unsent]").count() and p.inner_text("[data-testid=unsent]"))
check("a password typed and nothing sent: Done asks before handing back", bool(q and q.strip()) and status(sid,hid)=="waiting", q)
dialog=p.locator("[role=alertdialog]"); check("the question offers to go back or to finish anyway", dialog.get_by_role("button",name="Go back").count()==1 and dialog.get_by_role("button",name="Finish anyway").count()==1)
shot(p,"handoff_page-11-link-page-unsent-question")
p.get_by_role("button",name="Go back").click()
check("Go back: still live, nothing handed back", until(lambda: p.locator("[data-testid=unsent]").count()==0) and p.get_attribute("main","data-handoff")=="live" and status(sid,hid)=="waiting")
p.get_by_role("button",name="Done",exact=True).click()
check("it asks once: Done a second time hands back", until(lambda: p.get_attribute("main","data-handoff")=="ended") and status(sid,hid)=="done", status(sid,hid))
s,_,v=http("GET",f"/v1/sessions/{sid}/look",tok=KEY); check("the unsent password stays hidden from the agent", s==200 and PW not in json.dumps(v))
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
# desktop: Finish anyway
sid,hid,c,p,box=opened(b,"/login",False)
p.mouse.click(box["x"]+at["password"]["x"], box["y"]+at["password"]["y"]); time.sleep(0.4); p.keyboard.type(PW, delay=10); time.sleep(0.3)
p.get_by_role("button",name="Done",exact=True).click(); until(lambda: p.locator("[data-testid=unsent]").count())
p.get_by_role("button",name="Finish anyway").click()
check("Finish anyway hands back", until(lambda: p.get_attribute("main","data-handoff")=="ended") and status(sid,hid)=="done")
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
# desktop: a site that signs in without loading a new page
sid,hid,c,p,box=opened(b,"/spa",False); at2=rects(b,"/spa",box,False)
p.mouse.click(box["x"]+at2["email"]["x"], box["y"]+at2["email"]["y"]); time.sleep(0.4); p.keyboard.type("mine@acme.test", delay=10)
p.mouse.click(box["x"]+at2["password"]["x"], box["y"]+at2["password"]["y"]); time.sleep(0.4); p.keyboard.type(PW, delay=10); time.sleep(0.3)
p.mouse.click(box["x"]+at2["go"]["x"], box["y"]+at2["go"]["y"]); time.sleep(1.2)
p.get_by_role("button",name="Done",exact=True).click()
check("a site that signs in on the same page: once its form is gone, Done hands back at once", until(lambda: p.get_attribute("main","data-handoff")=="ended") and p.locator("[data-testid=unsent]").count()==0, p.get_attribute("main","data-handoff"))
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
# phone: typed through the bar
sid,hid,c,p,box=opened(b,"/login",True); atp=rects(b,"/login",box,True)
p.touchscreen.tap(box["x"]+atp["password"]["x"], box["y"]+atp["password"]["y"]); p.keyboard.type(PW, delay=12); time.sleep(0.4)
p.get_by_role("button",name="Hide").tap(); p.get_by_role("button",name="Done",exact=True).tap()
q=until(lambda: p.locator("[data-testid=unsent]").count() and p.inner_text("[data-testid=unsent]"))
check("phone: Done asks the same way", bool(q and q.strip()), q)
bb=p.get_by_role("button",name="Go back").bounding_box(); fb=p.get_by_role("button",name="Finish anyway").bounding_box()
vs=p.viewport_size; check("phone: both choices are tall enough for a finger and on screen", bb["height"]>=44 and fb["height"]>=44 and fb["x"]+fb["width"]<=vs["width"] and fb["y"]+fb["height"]<=vs["height"], (bb,fb))
shot(p,"handoff_page-12-link-page-phone-unsent-question")
p.get_by_role("button",name="Go back").tap()
p.touchscreen.tap(box["x"]+atp["email"]["x"], box["y"]+atp["email"]["y"]); p.keyboard.type("mine@acme.test", delay=12)
p.touchscreen.tap(box["x"]+atp["password"]["x"], box["y"]+atp["password"]["y"]); p.keyboard.type(PW, delay=12); p.keyboard.press("Enter")
ok=until(lambda: site.debug()["last"]["attempts"][-1:]==[PW], 8); time.sleep(1.0)
check("phone: after Go back the form can be sent", ok, site.debug()["last"]["attempts"])
p.get_by_role("button",name="Done",exact=True).tap()
check("phone: and then Done hands back", until(lambda: p.get_attribute("main","data-handoff")=="ended") and status(sid,hid)=="done")
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
check("no script errors while answering that question", errors2==[], errors2)
b.close()
# ---- what the agent could read ----
lk=api.leaks(PW,PW2); check("neither password a person typed is in anything the agent's side was sent, in any form", not lk, lk)
check("nor in the API log", PW not in open(LOG).read() and PW2 not in open(LOG).read())
dump=subprocess.run(["pg_dump","-h",PGHOST,"-p",PGPORT,"-U",PGUSER,api.db],capture_output=True,text=True).stdout
check("nor in the database", len(dump)>1000 and PW not in dump and PW2 not in dump)
finish()
