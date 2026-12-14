"""Browser time is counted from when a browser is taken, so loading a page is paid for.

A capture opens a page, reads it and closes. If the clock started after the page had
loaded, captures would cost nothing however long their pages took.
"""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "lib")); from trased import *

ensure_services(); build(); container(1); site = Site()
a = Api(fresh_db("trased_e2e_usage")).start()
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
finish()
