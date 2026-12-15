"""The vault and the `login` tool: an agent signs up and signs in without ever seeing the password.

Covers where a saved password may be typed (its own site, a real password field, the page's own
document), what the agent gets back afterwards (never the password, in any form), and that the
database and the log hold no password in the clear.
"""
import base64, json, os, re, subprocess, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *

ensure_services(); build(); container(1); site = Site()
a = Api(fresh_db("trased_e2e_vault"))
a.start(vault=None)
A,AID=a.cli_key("a"); K2,K2ID=a.cli_key("b")
s=S(a,A,site.url+"/signup"); r=s.login(action="create",username="dana@acme.test"); check("without a vault key, logins are refused", r.get("ok") is False, r); s.close()
a.restart()

# --- sign up, in a session with no profile ---
s=S(a,A,site.url+"/signup")
r=s.login(action="fill"); e=r.get("error","")
check("fill with nothing saved is refused", r.get("ok") is False, r)
check("the refusal carries a link that opens the add form for this site with this agent", f"{a.site_url}/vault?add={HOST_FROM_CONTAINER}&agent={AID}" in e, e)
r=s.login(action="create"); check("create needs a username", r.get("ok") is False, r)
r=s.login(action="bogus"); check("unknown action refused", r.get("ok") is False, r)
r=s.login(action="create",username="dana@acme.test"); check("create works with no profile: username and both password fields", r.get("ok") is True and r.get("filled")==["username","password"] and r.get("password_fields")==2 and r.get("site")==HOST_FROM_CONTAINER, r)
check("the new login belongs to the key's account and lists only the key that made it", a.psql("select owner||'|'||string_agg(key_id,',') from login_access group by owner")==f"key:{AID}|{AID}", a.psql("select * from login_access"))
t=s.text(); v=values(t); check("after create, look shows the username and masks both password fields", v.get("Email")=="dana@acme.test" and v.get("Password")==MASK and v.get("Confirm")==MASK, v)
s.click("Create account"); t=s.text(); check("the site accepted the generated password", "Account created for dana@acme.test" in t, t)
PW=site.debug()["users"].get("dana@acme.test"); check("the site received a long password with a symbol in it", PW and len(PW)>=16 and re.search(r"[^A-Za-z0-9]",PW), PW and len(PW))
s.nav(site.url+"/reveal"); t=s.text(); check("a page that prints the password: look hides it", "Your password is" in t and not secret_in(t,PW), t)
code,f=s.a.http("GET",f"/v1/sessions/{s.id}/look?find=password",tok=s.k); check("and find hides it too", code==200 and "password" in f.get("text","").lower() and not secret_in(json.dumps(f),PW), (code,f))
m=s.md(); check("and read (markdown) hides it", "Your password is" in m.get("markdown","") and not secret_in(json.dumps(m),PW), m)
code,png=s.shot(); check("and a screenshot of it is refused with a reason", code>=400, (code,png[:200]))
code,sn=s.snap(); check("and so is a snapshot", code>=400, code)
check("the session closes", s.close()==204)

# --- sign in, in a new session, still no profile ---
s=S(a,A,site.url+"/login")
r=s.login(action="fill"); check("fill types the saved login in a session with no profile", r.get("ok") is True and r.get("filled")==["username","password"] and r.get("username")=="dana@acme.test", r)
check("the login records which agent last used it", a.psql("select last_used_by from logins where username='dana@acme.test'")==AID)
code,shot=s.shot(); check("a screenshot works while the password sits in its field", code==200 and shot[:4]==b"\x89PNG", code)
s.click("Show"); t=s.text(); check("after the site's own 'show password', look still hides it", not secret_in(t,PW), t)
# Focus is on the Show button for both pictures, so the only thing that differs between them is how the field is drawn:
# as plain text (which a picture must never show) or as a password field.
code,shown=s.shot(); s.click("Show"); code2,dots=s.shot(); s.click("Show")
from PIL import Image, ImageChops
import io
diff=ImageChops.difference(Image.open(io.BytesIO(shown)).convert("RGB"),Image.open(io.BytesIO(dots)).convert("RGB")).getbbox()
check("a screenshot taken after 'show password' draws the same dots as a hidden field, never the characters", code==200 and code2==200 and diff is None, diff)
code,sn=s.snap(); check("a snapshot after 'show password' has no password", code==200 and PW not in json.dumps(sn), code)
s.click("Show")
s.click("Sign in"); t=s.text(); check("the site accepted the saved login", "Signed in as dana@acme.test" in t, t)
check("the site saw exactly the stored password", site.debug()["last"]["attempts"][-1]==PW)
s.nav(site.url+"/login-get"); r=s.login(action="fill"); r2=s.click("Sign in")
check("a form sent by GET: the address comes back with the password hidden", "password=%5Bhidden%5D" in r2.get("url","") or "[hidden]" in r2.get("url",""), r2)
l=s.look(); check("and so does look's address", PW not in json.dumps(l) and "hidden" in l.get("url",""), l.get("url"))
check("the site did receive it", site.debug()["last"]["attempts"][-1]==PW)

# --- another site never gets it ---
s.nav(site.other+"/login"); r=s.login(action="fill"); check("the same login page on another address is refused, with a link for that site", r.get("ok") is False and "/vault?add=192.0.2.2&agent="+AID in r.get("error",""), r)
r=s.login(action="fill",username="dana@acme.test"); check("even when the username is named", r.get("ok") is False, r)
check("nothing was typed there", not values(s.text()), s.text())
check("refusals are recorded with the key", int(a.psql(f"select count(*) from credential_events where action='refuse' and site='192.0.2.2' and key_id='{AID}'"))>=2)
s.nav(site.url+"/trap"); pid=s.cid("Type your password here")
r=s.login(action="fill",password_id=pid); check("a text field asking for the password is refused", r.get("ok") is False, r)
r=s.login(action="fill"); check("with no password field, only the username is offered", r.get("ok") is True and r.get("filled")==["username"], r)
check("the trap's text field is still empty", "Type your password here" not in values(s.text()) and s.cid("Type your password here") is not None, s.text())
s.nav(site.url+"/framed"); time.sleep(1); t=s.text()
fid=[i for i,role,name in controls(t) if name.startswith("Password")]
check("a sign-in form inside another site's frame is read", fid, t)
r=s.login(action="fill",password_id=fid[0] if fid else 1); check("a password field in another site's frame is refused", r.get("ok") is False, r)
r=s.login(action="fill"); check("and it is not found by itself", r.get("ok") is False or r.get("filled")==["username"], r)
s.nav(site.url+"/logout"); s.nav(site.url+"/step1"); r=s.login(action="fill"); check("two-step sign-in: the first page gets the username", r.get("ok") is True and r.get("filled")==["username"] and "next" in r, r)
s.click("Next"); r=s.login(action="fill"); check("the second page gets the password", r.get("ok") is True and r.get("filled")==["password"], r)
s.click("Sign in"); check("and the site signs in", "Signed in as dana@acme.test" in s.text(), s.text())

# --- a second account, and replacing an unused password ---
s.nav(site.url+"/signup"); r=s.login(action="create",username="dana@acme.test"); check("create for a login already used is refused", r.get("ok") is False, r)
r=s.login(action="create",username="sam@acme.test",simple=True); check("create with simple", r.get("ok") is True, r)
r=s.login(action="create",username="sam@acme.test"); check("creating again before it was used replaces it and says so", r.get("ok") is True and r.get("note"), r)
s.click("Create account"); PW2=site.debug()["users"].get("sam@acme.test"); check("second account created", PW2 and PW2!=PW, PW2)
check("the replaced password is kept", a.psql("select previous_sealed is not null from logins where username='sam@acme.test'")=="t")
s.nav(site.url+"/logout"); s.nav(site.url+"/login"); r=s.login(action="fill"); check("with two logins saved, fill asks which", r.get("ok") is False and "dana@acme.test" in r.get("error","") and "sam@acme.test" in r.get("error",""), r)
r=s.login(action="fill",username="sam@acme.test"); s.click("Sign in"); check("fill with the username signs that account in", "Signed in as sam@acme.test" in s.text(), s.text())
s.nav(site.url+"/login"); r=s.login(action="fill",username="nobody@acme.test"); check("an unknown username is refused", r.get("ok") is False, r)

# --- MCP ---
def mcp(name,args): return a.tool(name,args,A)
check("an agent that lists the tools is offered login", "login" in a.tools())
s.nav(site.url+"/logout"); s.nav(site.url+"/login")
t,err=mcp("login",{"session_id":s.id,"action":"fill","username":"dana@acme.test"}); check("MCP login fills and says so without the password", not err and "dana@acme.test" in t and not secret_in(t,PW), t)
t,err=mcp("click",{"session_id":s.id,"id":s.cid("Sign in")}); check("MCP: signed in", "Signed in as dana@acme.test" in t, t)
s.nav(site.other+"/login"); t,err=mcp("login",{"session_id":s.id,"action":"fill"}); check("MCP login on another site is an error that carries the link", err and f"{a.site_url}/vault?add=192.0.2.2&agent={AID}" in t, t)
s.close()

# --- listing and isolation ---
c,l=a.http("GET","/v1/logins",tok=A); check("a key lists the logins it may use, without passwords", c==200 and sorted(x["username"] for x in l["logins"])==["dana@acme.test","sam@acme.test"] and not any("pass" in k or "secret" in k for x in l["logins"] for k in x), l)
c,l2=a.http("GET","/v1/logins",tok=K2); check("another key sees none of them", l2=={"logins":[]}, l2)
check("the listing needs a key", a.http("GET","/v1/logins")[0]==401)
s2=S(a,K2,site.url+"/login"); r=s2.login(action="fill"); check("another account's key cannot use them, and is not told they exist", r.get("ok") is False, r); s2.close()
# a profile is only a signed-in browser now
saved=a.psql("select count(*) from logins")
s=S(a,A,site.url+"/login","work"); r=s.login(action="fill",username="dana@acme.test"); check("a session with a profile uses the same vault", r.get("ok") is True, r); s.close()
c,_=a.http("DELETE","/v1/profiles/work",tok=A); check("deleting the profile", c==204, c)
check("leaves the vault's logins alone", a.psql("select count(*) from logins")==saved)
d=subprocess.run(["pg_dump","-h",PGHOST,"-p",PGPORT,"-U",PGUSER,a.db],capture_output=True).stdout
check("the database dump has neither password", PW.encode() not in d and PW2.encode() not in d)
check("the API log has neither password", PW not in open(a.log).read() and PW2 not in open(a.log).read())
# restart with a different vault key: stored logins do not open, and nothing crashes
a.restart(vault=base64.b64encode(bytes([6])*32).decode())
s=S(a,A,site.url+"/login"); r=s.login(action="fill",username="dana@acme.test"); check("with the wrong vault key the login does not open", r.get("ok") is not True, r); s.close()
lk=a.leaks(PW,PW2); check("neither password is in anything Trased sent back, in any form", not lk, lk)
finish()
