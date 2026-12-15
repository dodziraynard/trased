"""Browser time is counted from when a browser is taken, so loading a page is paid for.

A capture opens a page, reads it and closes. If the clock started after the page had
loaded, captures would cost nothing however long their pages took.
"""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *

ensure_services(); build(); container(1); site = Site()
a = Api(fresh_db("trased_e2e_usage"), TRASED_ADMIN_EMAILS="owner@acme.test").start()
T = a.signin("owner@acme.test"); KEY, _ = a.user_key(T)

def last_length():
    return float(a.psql("select extract(epoch from (ended_at-started_at)) from browser_sessions order by started_at desc limit 1"))

code, v = a.http("POST", "/v1/capture", {"url": site.url + "/slow?s=2", "markdown": True}, KEY)
check("a capture returns the page", code == 200 and "Slow page done" in v.get("markdown", ""), (code, str(v)[:200]))
check("a capture of a page that took two seconds to load is counted as at least two seconds", last_length() >= 2, last_length())

s = S(a, KEY, site.url + "/slow?s=2"); s.close()
check("a session opened on a slow page and closed at once is counted from before the page loaded", last_length() >= 2, last_length())

code, me = a.http("GET", "/api/auth/me", tok=T)
check("the account's usage shows the time those two took", code == 200 and me["usage"]["minutes_used"] > 0, me.get("usage"))

# ---- how each session was asked for, as the admin sessions list shows it
def admin_via():
    code, o = a.http("GET", "/api/admin/overview", tok=T)
    return code, {r["id"]: r.get("via") for r in o.get("sessions", [])}
latest = lambda: a.psql("select id from browser_sessions order by started_at desc limit 1")

s = S(a, KEY, site.url + "/"); rest_id = latest(); s.close()
_, err = a.tool("open", {"url": site.url + "/"}, KEY); mcp_id = latest()
check("a session opens over MCP", not err and mcp_id != rest_id, mcp_id)
a.tool("close", {"session_id": mcp_id}, KEY)
code, _ = a.http("POST", "/v1/capture", {"url": site.url + "/", "markdown": True}, KEY); cap_id = latest()
check("a capture runs after the MCP session closed", code == 200 and cap_id not in (rest_id, mcp_id), (code, cap_id))
a.psql(f"update browser_sessions set via = null where id = '{cap_id}'")   # as a capture from before this was kept
code, via = admin_via()
check("the admin list says a REST session came from the API", code == 200 and via.get(rest_id) == "api", via.get(rest_id))
check("the admin list says an MCP session came from MCP", via.get(mcp_id) == "mcp", via.get(mcp_id))
check("an older capture with nothing kept still shows as the API", via.get(cap_id) == "api", via.get(cap_id))
code, act = a.http("GET", "/api/activity", tok=T)
mine = {r["id"]: r.get("via") for r in act.get("sessions", [])} if code == 200 else {}
check("an account's own sessions list carries the same answer", mine.get(rest_id) == "api" and mine.get(mcp_id) == "mcp", (code, mine.get(rest_id), mine.get(mcp_id)))
finish()
