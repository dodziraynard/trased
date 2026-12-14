"""The hand-off shown inside the conversation, for chat apps that can show MCP Apps.

First the protocol: which clients are offered the view, what the view's document may reach,
and the rules of the one-time pass that lets the view in to the browser. Then the view itself,
mounted the way a chat app mounts it (the official host bridge, a sandbox on another origin,
the CSP the resource declares) and used as a person would, on a desktop and on a phone.
"""
import asyncio, base64, json, os, re, subprocess, sys, time, urllib.parse
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *
import websockets
from playwright.sync_api import sync_playwright

ensure_services(); build(); container(1); site = Site()
api = Api(fresh_db("trased_e2e_handoff_view")).start(TRASED_HANDOFF_PASS_SECONDS="3")
http = api.http3; SITE = site.url; WEB = api.site_url; B = api.B; WSB = api.WS; LOG = api.log
PW = "Human-Typed-Pass-77!&z"
UI = {"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}}
MIME = "text/html;profile=mcp-app"
T = api.signin("owner@acme.test"); T2 = api.signin("other@acme.test")
KEY, _ = api.user_key(T, "agent"); KEY2, _ = api.user_key(T2, "other")
site.post("/signup", {"email": "mine@acme.test", "password": PW, "confirm": PW})


def rpc(method, params=None, key=None, sid=None):
    code, v = api.http("POST", "/mcp", {"jsonrpc": "2.0", "id": 1, "method": method, "params": params or {}}, key, headers={"Mcp-Session-Id": sid} if sid else None)
    return code, api.header("mcp-session-id"), (v if isinstance(v, dict) else {})


def call(name, args, key, sid=None):
    return rpc("tools/call", {"name": name, "arguments": args}, key, sid)[2]


refused = lambda v: "error" in v or v.get("result", {}).get("isError") is True
said = lambda r: r["content"][0]["text"]


async def door(ticket, hold=None, path="/api/handoff-view/ws", hello=None):
    """Connects as the view would. Returns the first message, and runs `hold(ws)` while let in."""
    async with websockets.connect(WSB + path, proxy=None, max_size=None) as ws:
        await ws.send(json.dumps(hello if hello is not None else {"ticket": ticket, "screen": View.SCREEN}))
        first = None
        try:
            while True:
                m = await asyncio.wait_for(ws.recv(), 8)
                if isinstance(m, str): first = json.loads(m); break
        except Exception: pass
        if hold and first and first.get("t") == "ready": return first, await hold(ws)
        return first, None
turned_away = lambda first: bool(first) and first.get("t") == "error"


async def ending(ws, word):
    """Presses Done or Cancel as the view would, and returns how the server says it ended."""
    await ws.send(json.dumps({"t": word}))
    try:
        while True:
            m = await asyncio.wait_for(ws.recv(), 5)
            if isinstance(m, str) and json.loads(m).get("t") == "ended": return json.loads(m).get("outcome")
    except Exception: return None


async def protocol():
    # ---- which clients are offered the view
    init = lambda caps, key=KEY: rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": caps, "clientInfo": {"name": "e2e", "version": "1"}}, key)
    c, plain_s, v = init({}); caps = v["result"]["capabilities"]; plain_words = v["result"]["instructions"]
    check("a client that shows no views is not offered one", c == 200 and plain_s and "extensions" not in caps and "tools" in caps, caps)
    c, ui, v = init({"extensions": UI}); caps = v["result"]["capabilities"]
    check("a client that shows views is told the server has one", "io.modelcontextprotocol/ui" in caps.get("extensions", {}), caps)
    check("and its instructions differ, since its person sees the browser in the conversation", v["result"]["instructions"] != plain_words)
    c, odd, v = init({"extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html"]}}})
    check("a client offering some other kind of view is treated as one that shows none", "extensions" not in v["result"]["capabilities"], v["result"]["capabilities"])
    check("starting an MCP session needs a key", init({"extensions": UI}, None)[0] == 401)

    tools = {t["name"]: t for t in rpc("tools/list")[2]["result"]["tools"]}
    URI = tools["handoff"].get("_meta", {}).get("ui", {}).get("resourceUri")
    check("the public tool list has handoff and handoff_wait, and leaves out the tool meant for the view alone", "handoff_view" not in tools and "handoff_wait" in tools, list(tools))
    check("handoff names its view, in the old spelling as well as the new", bool(URI) and tools["handoff"]["_meta"].get("ui/resourceUri") == URI, tools["handoff"].get("_meta"))
    check("no other public tool carries a view", all("_meta" not in t for n, t in tools.items() if n != "handoff"))
    tools = {t["name"]: t for t in rpc("tools/list", None, KEY, ui)[2]["result"]["tools"]}
    check("a client that shows views also gets the view's own tool, marked as for the view alone", tools.get("handoff_view", {}).get("_meta", {}).get("ui", {}).get("visibility") == ["app"], tools.get("handoff_view"))
    check("a client that shows none does not", "handoff_view" not in [t["name"] for t in rpc("tools/list", None, KEY, plain_s)[2]["result"]["tools"]])

    # ---- the view's document
    check("listing resources needs a key", rpc("resources/list")[0] == 401)
    check("reading a resource needs a key", rpc("resources/read", {"uri": URI})[0] == 401)
    rs = rpc("resources/list", None, KEY, ui)[2]["result"]["resources"]
    check("the view is listed as a resource of the right kind", any(r["uri"] == URI and r["mimeType"] == MIME for r in rs), rs)
    cs = rpc("resources/read", {"uri": URI}, KEY, ui)[2]["result"]["contents"]; html = cs[0].get("text", "")
    check("reading it gives the view, with its address and kind", cs[0]["uri"] == URI and cs[0]["mimeType"] == MIME)
    check("the view is one whole HTML document with its script inside", html.lstrip().lower().startswith("<!doctype html") and "<script" in html)
    check("it loads no file from outside itself", not re.search(r'<script[^>]+src=|<link[^>]+rel="stylesheet"|<link[^>]+modulepreload', html))
    meta = cs[0].get("_meta", {}).get("ui", {})
    check("it asks to reach this API and its socket, and nowhere else", set(meta.get("csp", {}).get("connectDomains", [])) == {B, WSB} and set(meta.get("csp", {})) == {"connectDomains"}, meta)
    check("an unknown resource is an error", "error" in rpc("resources/read", {"uri": URI + ".nope"}, KEY, ui)[2])

    # ---- a hand-off started by a client that shows no views
    sid = http("POST", "/v1/sessions", {"url": SITE + "/login"}, KEY)[2]["id"]
    v = call("handoff", {"session_id": sid, "reason": "Sign in to Acme"}, KEY, plain_s)["result"]; t = said(v)
    m = re.search(r"handoff_id: (\w+)", t); hid = m.group(1) if m else ""
    check("without a view the agent is given the hand-off's id and the link, as text and nothing else", hid and re.search(re.escape(WEB) + r"/handoff/\w+", t) and "structuredContent" not in v, v)
    check("the view's tool can't be called by a client that shows no views", refused(call("handoff_view", {"session_id": sid, "handoff_id": hid, "open": True}, KEY, plain_s)))
    check("nor by a call with no MCP session at all", refused(call("handoff_view", {"session_id": sid, "handoff_id": hid, "open": True}, KEY, None)))
    v = call("handoff", {"session_id": sid}, KEY, plain_s)["result"]
    check("asking again while one is open names the same hand-off", hid in said(v) and "structuredContent" not in v, v)
    http("DELETE", f"/v1/sessions/{sid}", tok=KEY)

    # ---- a hand-off started by a client that shows views
    sid = http("POST", "/v1/sessions", {"url": SITE + "/login"}, KEY)[2]["id"]
    r = call("handoff", {"session_id": sid, "reason": "Sign in to Acme"}, KEY, ui)["result"]; sc = r.get("structuredContent", {}).get("handoff", {})
    hid = sc.get("id", ""); link = sc.get("link") or ""
    check("with a view the agent's text still names the hand-off and keeps the link, for a person who can't see the view", hid and hid in said(r) and link in said(r), said(r))
    check("and the result tells the view which hand-off to show", sc.get("session_id") == sid and sc.get("status") == "waiting" and link.startswith(WEB + "/handoff/"), sc)
    check("the result the model sees holds no pass", "ticket" not in json.dumps(r) and "ws://" not in json.dumps(r))
    r2 = call("handoff", {"session_id": sid}, KEY, ui)["result"]
    check("asking again while one is open names the same hand-off and gives no second link", hid in said(r2) and r2["structuredContent"]["handoff"]["id"] == hid and not r2["structuredContent"]["handoff"]["link"], r2)

    # ---- the pass
    def view(open_=False, key=KEY, s=None, h=None):
        res = call("handoff_view", {"session_id": s or sid, "handoff_id": h or hid, "open": open_}, key, ui)["result"]
        return res["structuredContent"], said(res)
    st, _ = view()
    check("the view can ask how the hand-off stands", st["status"] == "waiting" and st["reason"] == "Sign in to Acme" and st["live"] is False and st["opened"] is False and st["seconds_left"] > 0, st)
    check("asking how it stands gives no pass", "ticket" not in st and "ws" not in st)
    st, _ = view(True, KEY2); check("another account's key learns nothing about the hand-off and gets no pass", "ticket" not in st and "reason" not in st, st)
    st, _ = view(True, KEY, h="nope"); check("a wrong hand-off id gets no pass", "ticket" not in st, st)
    st, _ = view(True, KEY, s="nope"); check("a wrong session id gets no pass", "ticket" not in st, st)
    a, txt = view(True)
    check("opening gives the view a pass and the address of its socket", len(a.get("ticket", "")) >= 32 and a.get("ws") == WSB + "/api/handoff-view/ws", a)
    check("the pass is kept out of the text a model could read", a["ticket"] not in txt, txt)
    check("making a pass does not count as opening the hand-off", view()[0]["opened"] is False)
    b, _ = view(True)
    check("a second pass is a different one", b["ticket"] != a["ticket"])
    first, _ = await door(a["ticket"]); check("the first pass stops working when a second is made, and the view is told to ask again", turned_away(first) and first.get("again") is True, first)
    first, _ = await door(""); check("no pass: turned away", turned_away(first), first)
    first, _ = await door("0" * 64); check("a made-up pass: turned away", turned_away(first), first)
    first, _ = await door(None, hello={"session": T, "screen": View.SCREEN}); check("an account's sign-in is no way in through the view's door", turned_away(first), first)
    token = link.rsplit("/", 1)[1]
    first, _ = await door(None, path=f"/api/handoff/{token}/ws", hello={"ticket": b["ticket"], "screen": View.SCREEN}); check("a pass is no way in through the link's door", not first or first.get("t") != "ready", first)
    check("none of those tries used the pass up or opened the hand-off", view()[0]["opened"] is False)
    time.sleep(3.4)
    first, _ = await door(b["ticket"]); check("a pass that waited too long is turned away, and the view is told to ask again", turned_away(first) and first.get("again") is True, first)

    d, _ = view(True); inside = {}
    async def while_in(ws):
        inside["status"] = view()[0]; inside["open"] = view(True)[0]; inside["reuse"] = (await door(d["ticket"]))[0]
    first, _ = await door(d["ticket"], hold=while_in)
    check("a good pass shows the browser, with the agent's reason, at the screen size asked for", first and first.get("t") == "ready" and first["reason"] == "Sign in to Acme" and first["viewport"] == {"w": View.SCREEN["w"], "h": View.SCREEN["h"]} and first["url"].endswith("/login"), first)
    check("while the browser is on screen the hand-off counts as opened and in use", inside["status"]["live"] is True and inside["status"]["opened"] is True, inside["status"])
    check("while it is on screen no second pass is given", "ticket" not in inside["open"], inside["open"])
    check("the same pass a second time is turned away", turned_away(inside["reuse"]), inside["reuse"])
    await asyncio.sleep(0.5)
    st, _ = view(); check("after the view's connection drops the hand-off is still open, with nobody connected", st["status"] == "waiting" and st["live"] is False and st["opened"] is True, st)
    first, _ = await door(d["ticket"]); check("a used pass does not open it again", turned_away(first), first)

    # ---- ending from the view
    loop = asyncio.get_event_loop()
    waiter = loop.run_in_executor(None, lambda: call("handoff_wait", {"session_id": sid, "handoff_id": hid}, KEY, ui))
    e, _ = view(True)
    async def cancel(ws):
        await asyncio.sleep(1.0); return await ending(ws, "cancel")
    first, outcome = await door(e["ticket"], hold=cancel)
    check("Cancel in the view ends the hand-off", outcome == "cancelled", outcome)
    w = (await waiter)["result"]
    check("an agent waiting with handoff_wait hears at once that it was cancelled", "cancelled" in said(w), w)
    st, _ = view(True); check("afterwards the view is told how it ended and that the agent knows, and gets no pass", st.get("status") == "cancelled" and st.get("told") is True and "ticket" not in st, st)

    r = call("handoff", {"session_id": sid, "reason": "Again"}, KEY, ui)["result"]; hid2 = r["structuredContent"]["handoff"]["id"]
    f, _ = view(True, h=hid2)
    first, outcome = await door(f["ticket"], hold=lambda ws: ending(ws, "done"))
    check("Done in the view ends the hand-off", first["reason"] == "Again" and outcome == "done", outcome)
    st, _ = view(h=hid2); check("with no agent waiting, the view learns the agent has not heard yet", st.get("status") == "done" and st.get("told") is False, st)
    st, _ = view(h=hid); check("the earlier hand-off is over and gives no pass", st["status"] != "waiting" and "ticket" not in st, st)
    w = call("handoff", {"session_id": sid, "handoff_id": hid2}, KEY, ui)["result"]
    check("the agent asking with handoff hears it is done", "done" in said(w) and w["structuredContent"]["handoff"]["status"] == "done", w)
    st, _ = view(h=hid2); check("and now the view learns the agent has heard", st.get("told") is True, st)
    check("waiting on an unknown hand-off is an error", refused(call("handoff_wait", {"session_id": sid, "handoff_id": "nope"}, KEY, ui)))
    check("waiting without saying which hand-off is an error", refused(call("handoff_wait", {"session_id": sid}, KEY, ui)))
    check("handoff_wait works for a client that shows no views too", "done" in said(call("handoff_wait", {"session_id": sid, "handoff_id": hid2}, KEY, plain_s)["result"]))
    check("the browser is the agent's again", "Sign in" in said(call("look", {"session_id": sid}, KEY, ui)["result"]))

    # ---- the session closes under the view
    r = call("handoff", {"session_id": sid}, KEY, ui)["result"]; hid3 = r["structuredContent"]["handoff"]["id"]
    g, _ = view(True, h=hid3)
    http("DELETE", f"/v1/sessions/{sid}", tok=KEY)
    st, _ = view(True, h=hid3); check("once the session is closed the view is told, and gets no pass", "ticket" not in st and st.get("status") != "waiting", st)
    first, _ = await door(g["ticket"]); check("a pass made before the session closed opens nothing", turned_away(first) and not first.get("again"), first)
    log = open(LOG).read()
    check("no pass is written to the server's log", not any(x["ticket"] in log for x in (a, b, d, e, f, g)) and "ticket=" not in log)
asyncio.run(protocol())


# ================= the view, mounted in a stand-in chat app =================
IPHONE="Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1"
seen_requests=[]; console=[]
def ctx(b, phone):
    return guard(b.new_context(**(dict(viewport={"width":390,"height":844}, device_scale_factor=3, is_mobile=True, has_touch=True, user_agent=IPHONE) if phone else dict(viewport={"width":1280,"height":800}))))
def page(c):
    p=c.new_page()
    p.on("request", lambda r: seen_requests.append(r.url))
    p.on("websocket", lambda w: seen_requests.append(w.url))
    p.on("console", lambda m: console.append(f"{m.type}: {m.text}") if m.type in ("error","warning") else None)
    p.on("pageerror", lambda e: console.append("pageerror: "+str(e)))
    return p
def host(p, **q):
    q["sandbox"]=SANDBOX
    p.goto(HOST+"/?"+"&".join(f"{k}={urllib.parse.quote(str(v))}" for k,v in q.items()))
    p.wait_for_function("()=>window.__host && ['mounted','failed','no-view'].includes(window.__host.phase)", timeout=20000)
    return p.evaluate("()=>window.__host")
def H(p): return p.evaluate("()=>window.__host")
def view(p, secs=10):
    """The frame the view runs in: the innermost one."""
    t=time.time()
    while time.time()-t<secs:
        for f in p.frames:
            try:
                if f!=p.main_frame and f.locator("#root").count() and f.locator("[data-view]").count(): return f
            except Exception: pass
        time.sleep(0.1)
    raise SystemExit("the view never rendered: "+json.dumps(console[-5:]))
def attr(f, name="data-view"): return f.locator("[data-view]").first.get_attribute(name)
def until(fn, secs=10):   # as the library's, and patient with a frame that is still loading
    t=time.time()
    while time.time()-t<secs:
        try:
            v=fn()
            if v: return v
        except Exception: pass
        time.sleep(0.1)
    return None
def rects(b, path, box, phone):
    c=guard(b.new_context(viewport={"width":int(round(box["width"])),"height":int(round(box["height"]))}, **(dict(device_scale_factor=2,is_mobile=True,has_touch=True) if phone else {})))
    p=c.new_page(); p.goto(site.local+path)
    out=p.evaluate("()=>Object.fromEntries([...document.querySelectorAll('input:not([type=hidden]),button')].map(e=>{const r=e.getBoundingClientRect();return [e.name||e.id||e.textContent.trim(),{x:r.x+r.width/2,y:r.y+r.height/2}]}))")
    c.close(); return out
def picture(f): f.wait_for_function("()=>{const c=document.querySelector('canvas');return c && c.width>300 && c.getContext('2d').getImageData(c.width/2|0,40,1,1).data[3]===255}", timeout=12000)
def frame_box(p): return p.locator("#frame").bounding_box()
api.restart()
HOST,SANDBOX=chat_host(api,KEY)
new=lambda path="/login": http("POST","/v1/sessions",{"url":SITE+path},KEY)[2]["id"]
pw=sync_playwright().start()
b=pw.chromium.launch(channel="chromium")
# ================= desktop =================
sid=new(); c=ctx(b,False); p=page(c)
h=host(p, session=sid, reason="Sign in to Acme so I can download the March invoice")
check("the official client connects, and the server advertises resources and the extension", h["phase"]=="mounted" and "resources" in h["server"]["capabilities"] and "io.modelcontextprotocol/ui" in h["server"]["capabilities"].get("extensions",{}), (h["phase"],h["errors"],h["server"]))
check("the host finds the view from the tool", h["resourceUri"]=="ui://trased/handoff.html")
check("the model is not shown the tool meant for the view, and the view is", "handoff_view" not in h["modelTools"] and "handoff" in h["modelTools"] and "handoff_wait" in h["modelTools"] and "handoff_view" in h["appOnlyTools"], (h["modelTools"],h["appOnlyTools"]))
check("the CSP the view declares is this API and its socket, and nothing else", set(h["csp"].get("connectDomains",[]))=={B,WSB} and set(h["csp"])=={"connectDomains"}, h["csp"])
f=view(p)
check("the view says it can run in the conversation and full screen", {"inline","fullscreen"}<=set((H(p).get("appCapabilities") or {}).get("availableDisplayModes") or []), H(p).get("appCapabilities"))
until(lambda: attr(f,"data-status")=="waiting" and f.locator("[data-testid=open-browser]").count())
check("the card says what is asked, in the agent's words", "March invoice" in f.inner_text("[data-testid=card-reason]"), f.inner_text(".card"))
note0=f.inner_text("[data-testid=card-note]"); vs=p.viewport_size
fb=until(lambda: (lambda x: x if x and x["height"]>60 else None)(frame_box(p)))
check("the card takes a small part of the conversation, sized to itself", fb and fb["height"]<vs["height"]/2, fb)
shot(p,"handoff_view-01-desktop-card")
stored=base64.b64encode(json.dumps(H(p)["toolResult"]).encode()).decode()
hr=H(p)["toolResult"]; link=hr["structuredContent"]["handoff"]["link"]; hid=hr["structuredContent"]["handoff"]["id"]
f.locator("[data-testid=open-tab]").click()
check("'Open in a new tab' asks the host to open the link", until(lambda: H(p)["links"]==[link]), H(p)["links"])
check("looking at the card took no pass and opened nothing", H(p)["appCalls"].count("handoff_view")>=1 and http("GET",f"/v1/sessions/{sid}/handoff?id={hid}",tok=KEY)[2]["status"]=="waiting")
f.locator("[data-testid=open-browser]").click()
check("'Open the browser' asks for full screen and gets it", until(lambda: H(p)["modes"]==["fullscreen"]), H(p)["modes"])
f.wait_for_selector("main[data-handoff=live]", timeout=15000)
picture(f)
fb=frame_box(p); box=f.locator("canvas").bounding_box()
check("full screen: the frame is the window, and the picture fills the room between the bars", abs(fb["width"]-vs["width"])<1 and abs(fb["height"]-vs["height"])<1 and abs(box["width"]-vs["width"])<2 and box["y"]>0 and box["y"]+box["height"]<=vs["height"]+1 and box["height"]>vs["height"]*0.7, (fb,box))
check("the bar names the real site and the agent's reason", f.inner_text("[data-testid=site]").startswith(site.host) and "March invoice" in f.inner_text("[data-testid=reason]"))
s,_,v=http("GET",f"/v1/sessions/{sid}/look",tok=KEY); check("the agent is kept out meanwhile", s==409)
at=rects(b,"/login",box,False)
p.mouse.click(box["x"]+at["email"]["x"], box["y"]+at["email"]["y"]); time.sleep(0.4); p.keyboard.type("mine@acme.test", delay=12)
p.mouse.click(box["x"]+at["password"]["x"], box["y"]+at["password"]["y"]); time.sleep(0.4); p.keyboard.type(PW, delay=12)
time.sleep(0.6); shot(p,"handoff_view-02-desktop-live-fullscreen")
f.get_by_role("button",name="Done",exact=True).click()
q=until(lambda: f.locator("[data-testid=unsent]").count() and f.inner_text("[data-testid=unsent]"))
check("Done with a password typed and the site's form unsent asks first", bool(q and q.strip()), q)
check("and has not handed back yet", http("GET",f"/v1/sessions/{sid}/handoff?id={hid}",tok=KEY)[2]["status"]=="waiting")
shot(p,"handoff_view-03-desktop-unsent-question")
f.get_by_role("button",name="Go back").click()
check("'Go back' returns to the browser", until(lambda: f.locator("[data-testid=unsent]").count()==0) and f.locator("main").get_attribute("data-handoff")=="live")
p.mouse.click(box["x"]+at["go"]["x"], box["y"]+at["go"]["y"])
ok=until(lambda: site.debug()["last"]["attempts"][-1:]==[PW], 8)
check("the site's own button sends exactly what was typed", ok, site.debug()["last"]["attempts"])
until(lambda: "nothing" not in f.inner_text("[data-testid=site]"), 3); time.sleep(0.8)
f.get_by_role("button",name="Done",exact=True).click()
check("after the page has moved on, Done hands back at once", until(lambda: attr(f)=="over" and attr(f,"data-status")=="done", 8), (attr(f),attr(f,"data-status")))
said_done=f.inner_text("[data-testid=card-ended]"); check("the card says how it ended", bool(said_done.strip()), f.inner_text(".card"))
check("the view leaves full screen", until(lambda: H(p)["modes"]==["fullscreen","inline"]), H(p)["modes"])
cx=until(lambda: H(p)["context"])
check("the model's context is told, for the next turn", cx and hid in cx[-1]["content"][0]["text"] and "done" in cx[-1]["content"][0]["text"], cx)
check("no message is sent on its own", H(p)["messages"]==[])
btn=until(lambda: f.locator("[data-testid=tell-agent]").count(), 8)
check("nobody was waiting: the card offers to tell the agent", bool(btn), f.inner_text(".card"))
fb=until(lambda: (lambda x: x if x["height"]<vs["height"]/2 else None)(frame_box(p)),5); check("once ended, the card is small again", bool(fb), frame_box(p))
shot(p,"handoff_view-04-desktop-ended-tell-agent")
f.locator("[data-testid=tell-agent]").click()
check("a press sends one message from the person, and the offer goes away", until(lambda: len(H(p)["messages"])==1 and H(p)["messages"][0]["role"]=="user" and H(p)["messages"][0]["content"][0]["text"].strip()) and f.locator("[data-testid=tell-agent]").count()==0, H(p)["messages"])
r=p.evaluate("(a)=>window.__callAsModel('handoff_wait',a)",{"session_id":sid,"handoff_id":hid})
check("the agent's wait call says done", "done" in r["content"][0]["text"], r)
s,_,v=http("GET",f"/v1/sessions/{sid}/look",tok=KEY); check("the agent is back in, on the signed-in page", s==200 and "Signed in as mine@acme.test" in json.dumps(v), str(v)[:200])
check("what was typed is hidden from the agent", PW not in json.dumps(v))
# the same conversation, opened again later
p2=page(c); host(p2, session=sid, replay=stored); f2=view(p2)
check("the conversation opened again later: the view gets the stored result, says it is over, and offers nothing", until(lambda: attr(f2,"data-status")=="done") and f2.locator("button").count()==0, f2.inner_text(".card"))
p2.close()

# ---- a second view while the first has the browser; then Cancel ----
hid2=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Once more"},KEY)[2]["id"]
p1=page(c); host(p1, session=sid, nofull=1, maxh=800); f1=view(p1)
until(lambda: f1.locator("[data-testid=open-browser]").count()); f1.locator("[data-testid=open-browser]").click()
f1.wait_for_selector("main[data-handoff=live]", timeout=15000); picture(f1)
fb=until(lambda: (lambda x: x if 300<x["height"]<=800 else None)(frame_box(p1)),5)
check("with no full screen on offer it runs in the conversation, within the height the app allows", fb and H(p1)["modes"]==[], (frame_box(p1),H(p1)["modes"]))
shot(p1,"handoff_view-05-desktop-inline-live")
p2=page(c); host(p2, session=sid); f2=view(p2)
elsewhere=until(lambda: (lambda t: t if t.strip() and t!=note0 else None)(f2.inner_text("[data-testid=card-note]")), 8); check("a second view says why it can't show the browser", bool(elsewhere), f2.inner_text(".card"))
f2.locator("[data-testid=open-browser]").click()
check("pressing Open there falls back to the card, still saying why", until(lambda: attr(f2)=="card" and f2.inner_text("[data-testid=card-note]")!=note0 and H(p2)["modes"][-1:]==["inline"], 8), (attr(f2),f2.inner_text(".card"),H(p2)["modes"]))
check("and the first view was not disturbed", f1.locator("main").get_attribute("data-handoff")=="live")
p2.close()
f1.get_by_role("button",name="Cancel").click()
check("Cancel ends it, and the card says something other than for Done", until(lambda: attr(f1,"data-status")=="cancelled" and f1.inner_text("[data-testid=card-ended]").strip() not in ("",said_done.strip()), 8), f1.inner_text(".card"))
time.sleep(4.6); check("a cancelled hand-off offers no message to send", f1.locator("[data-testid=tell-agent]").count()==0)
p1.close()

# ---- a host that will not pass the view's calls to the server ----
hid3=http("POST",f"/v1/sessions/{sid}/handoff",{},KEY)[2]["id"]
p3=page(c); host(p3, session=sid, notools=1); f3=view(p3)
stored3=base64.b64encode(json.dumps(H(p3)["toolResult"]).encode()).decode()
until(lambda: f3.locator("[data-testid=open-browser]").count()); 
check("with no reason given the card still says what this is", bool(f3.inner_text("[data-testid=card-reason]").strip()), f3.inner_text(".card"))
f3.locator("[data-testid=open-browser]").click()
check("when the view can't reach Trased it falls back to the card and says so", until(lambda: attr(f3)=="card" and f3.inner_text("[data-testid=card-note]").strip() not in ("",note0.strip()), 8), f3.inner_text(".card"))
p3.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
p4=page(c); host(p4, session=sid, replay=stored3); f4=view(p4)
check("opened again after the session closed: the view offers nothing to press", until(lambda: f4.locator("button").count()==0 and f4.inner_text(".card").strip(), 8), f4.inner_text(".card"))
p4.close()
# ---- a host that never sends the tool's result ----
sid=new(); p5=page(c); host(p5, session=sid, noresult=1); f5=view(p5)
waiting_card=f5.inner_text(".card")
check("when the tool's result never arrives, the card stops waiting and tells the person what to do", until(lambda: f5.inner_text(".card").strip() not in ("",waiting_card.strip()), 10), f5.inner_text(".card"))
p5.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY); c.close()

# ================= phone =================
sid=new(); c=ctx(b,True); p=page(c); vs=p.viewport_size; sent_before=len(site.debug()["last"]["attempts"])
h=host(p, session=sid, reason="Sign in to Acme", platform="mobile", inset=34)
f=view(p); until(lambda: f.locator("[data-testid=open-browser]").count())
fb=until(lambda: (lambda x: x if x and x["height"]>60 else None)(frame_box(p)))
tb=f.locator("[data-testid=open-browser]").bounding_box()
check("phone: the card fits the width, and its button is tall enough for a finger", fb and fb["width"]<=vs["width"] and tb["height"]>=44, (fb,tb))
shot(p,"handoff_view-06-phone-card")
hid=H(p)["toolResult"]["structuredContent"]["handoff"]["id"]
waiting=p.evaluate("(a)=>{window.__w=window.__callAsModel('handoff_wait',a).then(r=>window.__wr=r); return true}",{"session_id":sid,"handoff_id":hid})
f.locator("[data-testid=open-browser]").tap()
f.wait_for_selector("main[data-handoff=live]", timeout=15000); picture(f)
fb=frame_box(p); box=f.locator("canvas").bounding_box()
check("phone: full screen, with the picture at the phone's own width", abs(fb["width"]-vs["width"])<1 and abs(fb["height"]-vs["height"])<1 and abs(box["width"]-vs["width"])<2 and box["y"]>0 and box["y"]+box["height"]<=vs["height"]+1 and box["height"]>vs["height"]*0.7, (fb,box))
sharp=f.evaluate("()=>document.querySelector('canvas').width")
check("phone: the picture is drawn at the screen's own sharpness", until(lambda: f.evaluate("()=>document.querySelector('canvas').width")==vs["width"]*3, 6), sharp)
at=rects(b,"/login",box,True)
active=lambda: f.evaluate("()=>{const a=document.activeElement;return a&&a.dataset.testid==='typing'?{type:a.type,value:a.value}:null}")
p.touchscreen.tap(box["x"]+at["email"]["x"], box["y"]+at["email"]["y"])
a=active(); check("phone: tapping the email field raises a real email input at once", a and a["type"]=="email", a)
p.keyboard.type("mine@acme.test", delay=15)
p.touchscreen.tap(box["x"]+at["password"]["x"], box["y"]+at["password"]["y"])
a=active(); check("phone: tapping the password field switches to a password input, emptied", a and a["type"]=="password" and a["value"]=="", a)
p.keyboard.type(PW, delay=15); time.sleep(0.6)
shot(p,"handoff_view-07-phone-live-typing")
f.get_by_role("button",name="Hide").tap()
f.get_by_role("button",name="Done",exact=True).tap()
q=until(lambda: f.locator("[data-testid=unsent]").count() and f.inner_text("[data-testid=unsent]"))
check("phone: Done before the site's button asks first", bool(q and q.strip()), q)
shot(p,"handoff_view-08-phone-unsent-question")
f.get_by_role("button",name="Finish anyway").tap()
check("phone: 'Finish anyway' hands back", until(lambda: attr(f,"data-status")=="done", 8), attr(f,"data-status"))
r=until(lambda: p.evaluate("()=>window.__wr"), 8)
check("the agent that was waiting hears at once", r and "done" in r["content"][0]["text"], r)
time.sleep(4.8)
check("it was waiting, so the card offers no message", f.locator("[data-testid=tell-agent]").count()==0 and H(p)["messages"]==[], f.inner_text(".card"))
shot(p,"handoff_view-09-phone-ended")
check("a password typed and never sent did not reach the site", len(site.debug()["last"]["attempts"])==sent_before, site.debug()["last"]["attempts"])
s,_,v=http("GET",f"/v1/sessions/{sid}/look",tok=KEY); check("and the agent cannot read it off the page", s==200 and PW not in json.dumps(v), str(v)[:300])
c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
# dark theme card
sid=new(); c=ctx(b,True); p=page(c); host(p, session=sid, reason="Sign in to Acme", platform="mobile", theme="dark"); f=view(p)
until(lambda: f.locator("[data-testid=open-browser]").count()); p.evaluate("()=>{document.body.style.background='#262624';document.querySelectorAll('.bubble').forEach(b=>{b.style.background='#30302e';b.style.color='#faf9f5'});document.getElementById('frame').style.background='#30302e'}")
col=f.evaluate("()=>getComputedStyle(document.querySelector('.card h1')).color")
check("dark theme: the card's text turns light", sum(int(x) for x in re.findall(r"\d+", col)[:3])>384, col)
shot(p,"handoff_view-10-phone-card-dark"); c.close(); http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
b.close()
allowed=(HOST+"/", SANDBOX.rsplit("/",1)[0]+"/", WSB+"/api/handoff-view/ws", "about:", "data:", "blob:")
bad=[u for u in seen_requests if not u.startswith(allowed)]
check("nothing was fetched from any other origin", bad==[], bad[:5])
check("the view reached the browser over its own socket", any(u.startswith(WSB+"/api/handoff-view/ws") for u in seen_requests))
csp=[m for m in console if "Content Security Policy" in m or "Refused to" in m]
check("the CSP blocked nothing", csp==[], csp[:5])
# The official client first asks for a stream with GET /mcp; this server has none and says 405, which the client expects.
errs=[m for m in console if m.startswith(("error","pageerror")) and "Content Security Policy" not in m and "405 (Method Not Allowed)" not in m]
check("no script errors", errs==[], errs[:6])
lk=api.leaks(PW); check("the password the person typed is in nothing the agent's side was sent", not lk, lk)
finish()
