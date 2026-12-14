"""Who may use a saved login.

A login belongs to an account. Each one lists which of the account's API keys (its agents) may
use it, and a new one lists none. These checks cover the default, the owner's changes, what an
agent that may not use a login is told, and that one account never sees another's.
"""
import json, os, re, subprocess, sys, time, urllib.parse
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *

ensure_services(); build(); container(1); site = Site()
a = Api(fresh_db("trased_e2e_vault_access")).start()
HOST = HOST_FROM_CONTAINER
PW="Fixture-Pass-12345!&x"; PW2="Second#Fixture^Pass9"
def signs_in(k,who,expect=True):
    s=S(a,k,site.url+"/login"); r=s.login(action="fill"); out=None
    if r.get("ok"): s.click("Sign in"); out="Signed in as "+who in s.text()
    s.close(); return r,out
T=a.signin("owner@acme.test"); T2=a.signin("other@acme.test")
K1,ID1=a.user_key(T,"research"); K2,ID2=a.user_key(T,"support"); KX,IDX=a.user_key(T2,"theirs")
site.post("/signup",{"email":"mine@acme.test","password":PW,"confirm":PW})
body={"site":HOST,"username":"mine@acme.test","password":PW}
c,v=a.http("GET","/api/vault",tok=T); check("an empty vault lists the account's agents by key", c==200 and v["logins"]==[] and v["enabled"] is True and [(a["id"],a["name"],a["apps"]) for a in v["agents"]]==[(ID1,"research",[]),(ID2,"support",[])], v)
check("signed out: 401", a.http("GET","/api/vault")[0]==401 and a.http("POST","/api/vault/logins",body)[0]==401)
check("an API key cannot read or add to the vault page", a.http("GET","/api/vault",tok=K1)[0]==401 and a.http("POST","/api/vault/logins",body,K1)[0]==401)
check("a site typed as an http address is refused", a.http("POST","/api/vault/logins",{**body,"site":site.url+"/login"},T)[0]==400)
for bad,why in (({**body,"site":"not a site"},"site"),({**body,"username":"  "},"username"),({**body,"password":""},"password")):
    c,v=a.http("POST","/api/vault/logins",bad,T); check(f"a bad {why} is refused with a reason", c==400 and v.get("error"), v)

# default no
c,v=a.http("POST","/api/vault/logins",body,T); check("the owner saves a login, ticking no agent", c==201 and v=={"site":HOST,"username":"mine@acme.test"}, v)
c,v=a.http("GET","/api/vault",tok=T); l=v["logins"][0]
check("it is listed with no access, no password and nobody having used it", l["access"]==[] and l["source"]=="saved" and l["last_used_at"] is None and l["last_used_by"] is None and not any("pass" in k or "secret" in k for k in l), l)
r,_=signs_in(K1,"mine@acme.test"); e=r.get("error","")
check("an agent that was not ticked is refused, with a link to that login for that agent", r.get("ok") is False and f"{a.site_url}/vault?site={HOST}&agent={ID1}" in e, r)
check("and the link holds nothing but the site and the agent", urllib.parse.parse_qs(urllib.parse.urlparse(re.search(r"http\S+",e).group(0)).query)=={"site":[HOST],"agent":[ID1]}, e)
check("its listing shows it nothing", a.http("GET","/v1/logins",tok=K1)[1]=={"logins":[]})
s=S(a,K1,site.url+"/login"); r=s.login(action="fill",username="mine@acme.test"); check("naming the username does not get around it", r.get("ok") is False, r)
check("and nothing was typed", not values(s.text()), s.text())
s.nav(site.url+"/signup"); r=s.login(action="create",username="mine@acme.test"); check("nor can it replace the login by creating over it", r.get("ok") is False, r); s.close()
check("the password in the vault is still the owner's", a.psql("select source, previous_sealed is null from logins")=="saved|t")

# the owner ticks one agent
check("another account cannot change the list", a.http("PUT","/api/vault/logins/access",{"site":HOST,"username":"mine@acme.test","agents":[IDX]},T2)[0]==404)
c,_=a.http("PUT","/api/vault/logins/access",{"site":HOST,"username":"mine@acme.test","agents":[ID1,IDX,"nonsense"]},T); check("the owner ticks research", c==204, c)
check("only the account's own keys can be put on a list", a.http("GET","/api/vault",tok=T)[1]["logins"][0]["access"]==[ID1])
r,inn=signs_in(K1,"mine@acme.test"); check("research now signs in with it", r.get("ok") is True and inn, r)
check("the site saw the owner's password", site.debug()["last"]["attempts"][-1]==PW)
l=a.http("GET","/api/vault",tok=T)[1]["logins"][0]; check("the vault shows which agent last used it and when", l["last_used_by"]=={"id":ID1,"name":"research"} and l["last_used_at"], l)
r,_=signs_in(K2,"mine@acme.test"); check("support, same account, still cannot", r.get("ok") is False and f"agent={ID2}" in r.get("error",""), r)
check("research's own listing has it now", [x["username"] for x in a.http("GET","/v1/logins",tok=K1)[1]["logins"]]==["mine@acme.test"])
s=S(a,K1,site.url+"/signup"); r=s.login(action="create",username="mine@acme.test"); check("an agent with access still cannot overwrite a login its owner typed in", r.get("ok") is False, r); s.close()
c,_=a.http("PUT","/api/vault/logins/access",{"site":HOST,"username":"mine@acme.test","agents":[]},T)
r,_=signs_in(K1,"mine@acme.test"); check("unticked again, research is refused again", c==204 and r.get("ok") is False, r)

# added with agents ticked; replaced when the password changes
site.post("/signup",{"email":"mine@acme.test","password":PW2,"confirm":PW2})
c,v=a.http("POST","/api/vault/logins",{**body,"password":PW2,"agents":[ID2]},T); check("saving again with support ticked replaces the password", c==201, v)
check("one row, the old password kept as previous", a.psql("select count(*), bool_and(previous_sealed is not null) from logins")=="1|t")
r,inn=signs_in(K2,"mine@acme.test"); check("support signs in with the new one", r.get("ok") is True and inn and site.debug()["last"]["attempts"][-1]==PW2, r)

# a login an agent makes
s=S(a,K1,site.url+"/signup"); r=s.login(action="create",username="bot@acme.test"); s.click("Create account"); s.close()
BOT=site.debug()["users"].get("bot@acme.test")
v=a.http("GET","/api/vault",tok=T)[1]; made=[x for x in v["logins"] if x["username"]=="bot@acme.test"]
check("a login an agent creates lands in the owner's vault, open to that agent alone", r.get("ok") is True and BOT and made and made[0]["access"]==[ID1] and made[0]["source"]=="generated", v)
s=S(a,K2,site.url+"/login"); r=s.login(action="fill",username="bot@acme.test"); check("the other agent cannot use it until ticked", r.get("ok") is False, r); s.close()
check("the other account sees an empty vault", a.http("GET","/api/vault",tok=T2)[1]["logins"]==[])
s=S(a,KX,site.url+"/login"); r=s.login(action="fill"); check("and its agent is told nothing is saved, with a link to add one", r.get("ok") is False and f"/vault?add={HOST}&agent={IDX}" in r.get("error",""), r); s.close()

# apps connected through a key, and revoking
a.psql("insert into oauth_clients (id,name,redirect_uris) values ('c1','Claude','[]')"); cols=a.psql("select string_agg(column_name,',') from information_schema.columns where table_name='sessions'")
uid=a.psql("select id from users where email='owner@acme.test'")
a.psql(f"insert into sessions (token_hash,api_key_id,client_id,user_id,expires_at) values ('h1','{ID1}','c1','{uid}',now()+interval '1 day'),('h2','{ID1}','c1','{uid}',now()+interval '1 day')")
v=a.http("GET","/api/vault",tok=T)[1]; check("an agent shows the app connected through its key, once", [a["apps"] for a in v["agents"]]==[["Claude"],[]], (v["agents"],cols))
a.http("DELETE",f"/api/keys/{ID1}",tok=T); v=a.http("GET","/api/vault",tok=T)[1]
check("a revoked key leaves the agents and every access list", [a["id"] for a in v["agents"]]==[ID2] and all(ID1 not in x["access"] for x in v["logins"]), v)

# profiles and deletion
q=f"?site={HOST}&username="+urllib.parse.quote("mine@acme.test")
check("another account cannot delete it", a.http("DELETE","/api/vault/logins"+q,tok=T2)[0]==404)
check("the owner deletes it", a.http("DELETE","/api/vault/logins"+q,tok=T)[0]==204 and a.http("DELETE","/api/vault/logins"+q,tok=T)[0]==404)
r,_=signs_in(K2,"mine@acme.test"); check("a deleted login is gone for its agents too", r.get("ok") is False, r)
check("its access rows went with it", a.psql("select count(*) from login_access where username='mine@acme.test'")=="0")
ev=a.psql("select string_agg(distinct action,',' order by action) from credential_events"); check("saves, access changes, fills, refusals and deletions are each recorded", {"access","delete","fill","refuse","save"}<=set(ev.split(",")), ev)
d=subprocess.run(["pg_dump","-h",PGHOST,"-p",PGPORT,"-U",PGUSER,a.db],capture_output=True).stdout; log=open(a.log).read()
check("no password is in the database dump or the log", all(p.encode() not in d and p not in log for p in (PW,PW2,BOT)))
lk=a.leaks(PW,PW2,BOT); check("nor in anything Trased sent back, in any form", not lk, lk)
a.restart(vault=None)
c,v=a.http("GET","/api/vault",tok=T); check("without a vault key the page is told so, and saving is refused", v.get("enabled") is False and a.http("POST","/api/vault/logins",body,T)[0]==503, v)
finish()
