"""The sign-in hand-off, as the agent and the person's page each see it through the API.

An agent hands its browser to its person for a step only they can do. These checks cover who
may open the link, what the agent is kept out of meanwhile, that what the person types never
reaches the agent, and every way a hand-off can end.
"""
import asyncio, json, os, re, subprocess, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *
import websockets

ensure_services(); build(); container(1); site = Site()
a = Api(fresh_db("trased_e2e_handoff")).start()
http = a.http3; psql = a.psql; SITE = site.url; WEB = a.site_url; WSB = a.WS; LOG = a.log
PW="Human-Typed-Pass-77!&z"
async def viewer(token, session, screen, steps, results):
    """Connects as the person's page would. `steps` is an async function given (ws, inbox)."""
    async with websockets.connect(f"{WSB}/api/handoff/{token}/ws", proxy=None, max_size=None) as ws:
        hello={"session":session} if session else {}
        if screen: hello["screen"]=screen
        await ws.send(json.dumps(hello))
        inbox={"msgs":[], "frames":0, "closed":False}
        async def pump():
            try:
                async for m in ws:
                    if isinstance(m,bytes): inbox["frames"]+=1; inbox["last_frame"]=m
                    else: inbox["msgs"].append(json.loads(m))
            except Exception: pass
            inbox["closed"]=True
        task=asyncio.create_task(pump())
        try: await steps(ws, inbox)
        finally:
            results.update(inbox); task.cancel()
async def heard(inbox, pred, secs=8):
    t=time.time()
    while time.time()-t<secs:
        for m in inbox["msgs"]:
            if pred(m): return m
        await asyncio.sleep(0.05)
    return None
def last(inbox, t):
    ms=[m for m in inbox["msgs"] if m.get("t")==t]; return ms[-1] if ms else None
async def main():
    T=a.signin("owner@acme.test"); T2=a.signin("other@acme.test")
    KEY=http("POST","/api/keys",{"name":"agent"},T)[2]["key"]
    NOOWNER=a.cli_key("ownerless")[0]
    site.post("/signup",{"email":"mine@acme.test","password":PW,"confirm":PW})
    # a key with no account
    s2,_,se2=http("POST","/v1/sessions",{"url":SITE+"/login"},NOOWNER)
    s,_,v=http("POST",f"/v1/sessions/{se2['id']}/handoff",{"reason":"x"},NOOWNER); check("a key with no account can't hand off, and is told why", s==400 and v.get("error"), v)
    http("DELETE",f"/v1/sessions/{se2['id']}",tok=NOOWNER)
    s,_,sess=http("POST","/v1/sessions",{"url":SITE+"/login","profile":"work"},KEY); sid=sess["id"]
    shape=http("GET",f"/v1/sessions/{sid}",tok=KEY)[2].get("viewport")
    s,_,h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"Sign in to Acme"},KEY)
    check("the agent starts a hand-off and gets a link", s==201 and h["status"]=="waiting" and h["url"].startswith(WEB+"/handoff/") and len(h["url"].rsplit("/",1)[1])>=32, h)
    hid=h["id"]; token=h["url"].rsplit("/",1)[1]
    check("the link's token is stored only as a hash", psql(f"select count(*) from handoffs where token_hash='{token}'")=="0" and psql("select count(*) from handoffs")=="1")
    s,_,v=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"again"},KEY); check("asking again returns the same hand-off, without a second link", s==200 and v=={"id":hid,"status":"waiting"}, v)
    for name,(m,p,b) in {"look":("GET",f"/v1/sessions/{sid}/look",None),"act":("POST",f"/v1/sessions/{sid}/act",{"action":"press","key":"Tab"}),"navigate":("POST",f"/v1/sessions/{sid}/navigate",{"url":SITE+"/"}),"screenshot":("GET",f"/v1/sessions/{sid}/screenshot",None),"markdown":("GET",f"/v1/sessions/{sid}/markdown",None),"login":("POST",f"/v1/sessions/{sid}/login",{"action":"fill"}),"snapshots":("POST",f"/v1/sessions/{sid}/snapshots",{}),"session info":("GET",f"/v1/sessions/{sid}",None)}.items():
        s,_,v=http(m,p,b,KEY); check(f"while handed over, {name} is refused (409)", s==409 and v.get("error"), (s,v))
    def mcp(name,args,key=KEY):
        c,_,v=http("POST","/mcp",{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}},key)
        return v["result"]["content"][0].get("text",""), v["result"].get("isError",False)
    t,err=mcp("look",{"session_id":sid}); check("MCP look is refused too", err, t)
    t,err=mcp("handoff",{"session_id":sid}); check("MCP handoff says one is already open", not err and hid in t, t)
    t0=time.time(); s,_,v=http("GET",f"/v1/sessions/{sid}/handoff?id={hid}&wait=2",tok=KEY); check("status waits, then says waiting", s==200 and v["status"]=="waiting" and time.time()-t0>=1.8, (v,time.time()-t0))
    check("an unknown hand-off id: 404", http("GET",f"/v1/sessions/{sid}/handoff?id=nope",tok=KEY)[0]==404)

    r={}
    async def nothing(ws,inbox): await heard(inbox, lambda m: m.get("t") in ("error","signin","ready"), 5)
    await viewer("0"*64, T, None, nothing, r); check("a made-up link is refused", r["msgs"] and r["msgs"][0]["t"]=="error", r["msgs"])
    r={}; await viewer(token, None, None, nothing, r); check("signed out: told to sign in", r["msgs"][:1]==[{"t":"signin"}], r["msgs"])
    r={}; await viewer(token, "trss_bogus", None, nothing, r); check("a bad sign-in token: told to sign in", r["msgs"][:1]==[{"t":"signin"}], r["msgs"])
    r={}; await viewer(token, T2, None, nothing, r); check("another account is refused", r["msgs"] and r["msgs"][0]["t"]=="error", r["msgs"])
    r={}; await viewer(token, KEY, None, nothing, r); check("an API key can't open the view", r["msgs"][:1]==[{"t":"signin"}], r["msgs"])
    check("none of that opened it", psql("select opened_at is null from handoffs")=="t")

    r={}; second={}
    async def person(ws, inbox):
        ready=await heard(inbox, lambda m: m.get("t")=="ready", 10)
        check("the owner gets in: ready, with the reason, the page and the screen size", ready and ready["reason"]=="Sign in to Acme" and ready["url"]==SITE+"/login" and ready["viewport"]=={"w":390,"h":700}, ready)
        fields=await heard(inbox, lambda m: m.get("t")=="fields" and len(m["list"])>=2, 8)
        check("the page reports its fields with positions", fields and [f["kind"] for f in fields["list"]][:2]==["email","password"] and fields["list"][1]["secret"] is True and all(0<=f["x"]<390 for f in fields["list"]), fields)
        await asyncio.sleep(1.0); check("frames are streaming", inbox["frames"]>=1, inbox["frames"])
        check("a frame is a JPEG", inbox.get("last_frame",b"")[:3]==b"\xff\xd8\xff")
        # a second viewer while this one is connected
        await viewer(token, T, None, nothing, second)
        e,p=fields["list"][0],fields["list"][1]
        async def tap(f):
            x,y=f["x"]+f["w"]/2, f["y"]+f["h"]/2
            await ws.send(json.dumps({"t":"touch","p":"start","x":x,"y":y})); await ws.send(json.dumps({"t":"touch","p":"end","x":x,"y":y}))
        inbox["msgs"].clear(); await tap(e)
        f=await heard(inbox, lambda m: m.get("t")=="focus", 6); check("a tap on the email field focuses it, and the page says what kind it is", f and f["kind"]=="email" and f["secret"] is False and f["value"]=="", f)
        await ws.send(json.dumps({"t":"text","v":"mine@acme"})); await ws.send(json.dumps({"t":"text","v":"mine@acme.test"}))
        inbox["msgs"].clear(); await tap(p)
        f=await heard(inbox, lambda m: m.get("t")=="focus" and m.get("secret"), 6); check("a tap on the password field: marked secret, its value never sent", f and f["kind"]=="password" and f["value"]=="", f)
        await ws.send(json.dumps({"t":"text","v":PW}))
        await asyncio.sleep(0.4); inbox["msgs"].clear()
        await ws.send(json.dumps({"t":"key","k":"Enter"}))
        pg=await heard(inbox, lambda m: m.get("t")=="page", 8); check("Enter submits, and the page tells the view where it went", pg and pg["url"].startswith(SITE), pg)
        await asyncio.sleep(0.8)
        check("nothing the view was sent contains the password", PW not in json.dumps(inbox["msgs"]))
        check("no 'secret' report reaches the view", not any(m.get("t")=="secret" for m in inbox["msgs"]))
        await ws.send(json.dumps({"t":"done"}))
        end=await heard(inbox, lambda m: m.get("t")=="ended", 15); check("Done ends it", end=={"t":"ended","outcome":"done"}, end)
    await viewer(token, T, {"w":390,"h":700,"scale":2,"touch":True}, person, r)
    check("a second window is refused while the first is open", second.get("msgs") and second["msgs"][0].get("t")=="error", second.get("msgs"))
    check("the site got exactly what the person typed", site.debug()["last"]["attempts"][-1]==PW, site.debug()["last"])
    s,_,v=http("GET",f"/v1/sessions/{sid}/handoff?id={hid}",tok=KEY); check("the agent is told it is done", v=={"id":hid,"status":"done"}, v)
    s,_,info=http("GET",f"/v1/sessions/{sid}",tok=KEY); check("the agent has the session back, in the shape it had before the person's phone reshaped it", s==200 and shape and info.get("viewport")==shape, (shape,info))
    look=http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[2]; check("and sees the signed-in page", "Signed in as mine@acme.test" in look.get("text",""), look)
    s,_,pr=http("GET","/api/profiles",tok=T); check("the profile was saved at Done, before the session closed", pr["profiles"] and pr["profiles"][0]["name"]=="work" and pr["profiles"][0]["cookies"]>=1, pr)
    http("POST",f"/v1/sessions/{sid}/navigate",{"url":SITE+"/reveal"},KEY); look=http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[2]
    check("a page that prints the password the person typed: hidden from the agent", "Your password is [hidden]" in look.get("text",""), look)
    md=http("GET",f"/v1/sessions/{sid}/markdown",tok=KEY)[2]; check("and from read", "[hidden]" in md.get("markdown","") and PW not in json.dumps(md), md)
    r={}; await viewer(token, T, None, nothing, r); check("the link is dead once the hand-off has ended", r["msgs"] and r["msgs"][0]["t"]=="error", r["msgs"])
    check("the record says opened and done", psql("select opened_at is not null, outcome from handoffs")=="t|done")
    http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
    s,_,sess=http("POST","/v1/sessions",{"url":SITE+"/","profile":"work"},KEY); sid=sess["id"]
    look=http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[2]; check("a new session with the profile starts signed in", "Signed in as mine@acme.test" in look.get("text",""), look)

    # cancel
    s,_,h=http("POST",f"/v1/sessions/{sid}/handoff",{},KEY); hid=h["id"]; token=h["url"].rsplit("/",1)[1]
    async def cancel(ws,inbox):
        await heard(inbox, lambda m: m.get("t")=="ready", 10); await ws.send(json.dumps({"t":"cancel"})); await heard(inbox, lambda m: m.get("t")=="ended", 10)
    r={}; waiter=asyncio.get_event_loop().run_in_executor(None, lambda: http("GET",f"/v1/sessions/{sid}/handoff?id={hid}&wait=30",tok=KEY))
    await asyncio.sleep(0.5); t0=time.time(); await viewer(token, T, {"w":1200,"h":800,"scale":1,"touch":False}, cancel, r)
    s,_,v=await waiter; check("Cancel ends it, and an agent already waiting hears at once", last(r,"ended")=={"t":"ended","outcome":"cancelled"} and v["status"]=="cancelled" and time.time()-t0<8, (r["msgs"][-2:],v))
    check("the agent can use the session again", http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[0]==200)
    t,err=mcp("handoff",{"session_id":sid,"handoff_id":hid}); check("MCP says cancelled", "cancelled" in t and not err, t)

    # a dropped connection can come back
    s,_,h=http("POST",f"/v1/sessions/{sid}/handoff",{},KEY); hid=h["id"]; token=h["url"].rsplit("/",1)[1]
    async def drop(ws,inbox): await heard(inbox, lambda m: m.get("t")=="ready", 10)
    r={}; await viewer(token, T, {"w":390,"h":700,"scale":2,"touch":True}, drop, r); await asyncio.sleep(0.5)
    check("after the view drops, the hand-off is still open and the agent still kept out", http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[0]==409)
    async def back(ws,inbox):
        ok_=await heard(inbox, lambda m: m.get("t")=="ready", 10); check("the person can come back to it", ok_ is not None, inbox["msgs"]); await ws.send(json.dumps({"t":"done"})); await heard(inbox, lambda m: m.get("t")=="ended", 10)
    r={}; await viewer(token, T, {"w":390,"h":700,"scale":2,"touch":True}, back, r)

    # the MCP tool, start to finish
    t,err=mcp("handoff",{"session_id":sid,"reason":"Approve it"}); m=re.search(r"handoff_id: (\S+)\nlink: (\S+)",t); check("MCP handoff returns an id and a link", m and not err, t)
    hid,token=m.group(1),m.group(2).rsplit("/",1)[1]
    check("an agent that lists the tools is offered handoff", "handoff" in a.tools())
    # the session closes under it
    async def gone(ws,inbox):
        await heard(inbox, lambda m: m.get("t")=="ready", 10)
        http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
        for _ in range(100):
            if inbox["closed"]: break
            await asyncio.sleep(0.1)
        check("closing the session closes the person's view", inbox["closed"])
    r={}; await viewer(token, T, None, gone, r)
    check("and the record says why", psql(f"select outcome from handoffs where id='{hid}'")=="session closed")

    # expiry
    a.restart(TRASED_HANDOFF_OPEN_SECONDS="2",TRASED_HANDOFF_CONTROL_SECONDS="3")
    s,_,sess=http("POST","/v1/sessions",{"url":SITE+"/"},KEY); sid=sess["id"]
    s,_,h=http("POST",f"/v1/sessions/{sid}/handoff",{},KEY); hid=h["id"]; token=h["url"].rsplit("/",1)[1]
    check("kept out while waiting", http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[0]==409); time.sleep(2.5)
    check("a link nobody opened in time expires, and the agent gets the session back", http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[0]==200)
    s,_,v=http("GET",f"/v1/sessions/{sid}/handoff?id={hid}",tok=KEY); check("the agent is told it expired", v.get("status")=="expired", v)
    r={}; await viewer(token, T, None, nothing, r); check("the expired link no longer opens", r["msgs"] and r["msgs"][0]["t"]=="error", r["msgs"])
    s,_,h=http("POST",f"/v1/sessions/{sid}/handoff",{},KEY); hid=h["id"]; token=h["url"].rsplit("/",1)[1]
    async def linger(ws,inbox): 
        await heard(inbox, lambda m: m.get("t")=="ready", 10); end=await heard(inbox, lambda m: m.get("t")=="ended", 8); check("a person who takes too long is timed out", end=={"t":"ended","outcome":"expired"}, end)
    r={}; await viewer(token, T, None, linger, r)
    check("and the agent gets the session back", http("GET",f"/v1/sessions/{sid}/look",tok=KEY)[0]==200)
    http("DELETE",f"/v1/sessions/{sid}",tok=KEY)
    check("the password the person typed is in none of the responses the agent's side got", not a.leaks(PW), a.leaks(PW))
    check("nor in the API log", PW not in open(LOG).read())
    d=subprocess.run(["pg_dump","-h",PGHOST,"-p",PGPORT,"-U",PGUSER,a.db],capture_output=True).stdout; check("nor in the database", PW.encode() not in d)
def jpeg_size(j):
    """Width and height of a JPEG."""
    import struct
    i=2
    while i<len(j):
        if j[i]!=0xFF: i+=1; continue
        m=j[i+1]
        if m in (0xC0,0xC1,0xC2): h,w=struct.unpack(">HH",j[i+5:i+9]); return w,h
        i+=2+struct.unpack(">H",j[i+2:i+4])[0]

async def picture():
    """What the person sees: movement as a light stream, and a sharp still whenever the page holds still."""
    a.restart()
    T=a.signin("owner@acme.test"); KEY=a.user_key(T,"picture")[0]
    sid=http("POST","/v1/sessions",{"url":SITE+"/long"},KEY)[2]["id"]
    h=http("POST",f"/v1/sessions/{sid}/handoff",{"reason":"x"},KEY)[2]; token=h["url"].rsplit("/",1)[1]
    W,H,SCALE=390,700,3; sharp=(W*SCALE,H*SCALE)
    async with websockets.connect(f"{WSB}/api/handoff/{token}/ws", proxy=None, max_size=None) as ws:
        await ws.send(json.dumps({"session":T,"screen":{"w":W,"h":H,"scale":SCALE,"touch":True}}))
        frames=[]
        async def pump():
            async for m in ws:
                if isinstance(m,bytes): frames.append(m)
        task=asyncio.create_task(pump())
        await asyncio.sleep(2.5)
        d=[jpeg_size(f) for f in frames]
        check("on a phone with a dense screen, the picture at rest is as sharp as the screen", d and d[-1]==sharp, d[-3:])
        n=len(frames); await asyncio.sleep(3)
        check("a page that is not changing sends next to nothing", len(frames)-n<=8, len(frames)-n)
        n=len(frames)
        for i in range(12):
            await ws.send(json.dumps({"t":"wheel","x":W/2,"y":400,"dx":0,"dy":60})); await asyncio.sleep(0.03)
        await asyncio.sleep(1.5)
        d=[jpeg_size(f) for f in frames[n:]]
        check("while the page scrolls, the picture keeps up as lighter frames", any(x!=sharp for x in d), d)
        check("once it stops, the last picture is the sharp one", d and d[-1]==sharp, d[-4:])
        task.cancel()
    http("DELETE",f"/v1/sessions/{sid}",tok=KEY)

asyncio.run(main())
asyncio.run(picture())
finish()
