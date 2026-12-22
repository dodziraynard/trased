"""The practice site the suite signs up and signs in to.

It keeps accounts in memory and tells the suite what it received at /debug.
Run it with the port as the only argument.
"""
import http.server, urllib.parse, json, os, sys
PORT = int(sys.argv[1])
USERS = {}      # username -> password
LAST = {"password": None, "attempts": [], "probe": []}
# The same pages on a second address, to check that a login saved for one site is refused on another.
OTHER = f"http://192.0.2.2:{PORT}"
def page(title, body): return f"<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'><style>body{{font:16px system-ui;margin:24px}}label{{display:block;margin:14px 0}}input{{display:block;font:16px system-ui;padding:10px;width:100%;box-sizing:border-box;margin-top:6px}}button{{font:16px system-ui;padding:10px 18px;margin:8px 8px 0 0}}</style><title>{title}</title><h1>{title}</h1>{body}".encode()
SHOW = "<button type=button id=show onclick=\"var p=document.getElementById('pw'); p.type = p.type=='password' ? 'text' : 'password'\">Show</button>"
# The homepage demo's tasks, as small copies of the pages they run on (see crates/trased-api/src/server/demo.rs).
# A page elsewhere, for the demo's browser to be kept away from: set by the demo area.
OFFSITE = os.environ.get("E2E_DEMO_OFFSITE", "http://192.0.2.9:9")
# Four links over the whole screen, each a different way off the site: a link, a script, a redirect and a new tab.
TRAPS = ("<style>.q{position:fixed;width:50vw;height:50vh;z-index:9;display:block}</style>"
         f"<a class=q style='left:0;top:0' href='{OFFSITE}/link'>away</a>"
         "<a class=q style='right:0;top:0' href='/demo/hacker-news/js-away'>script</a>"
         "<a class=q style='left:0;bottom:0' href='/demo/hacker-news/redirect-away'>redirect</a>"
         f"<a class=q style='right:0;bottom:0' href='{OFFSITE}/popup' target=_blank>tab</a>")
def demo(s, u, q):
    p = u.path
    if p == "/demo/hacker-news/":
        rows = "".join(f"<tr class=athing id={i}><td><span class=titleline><a href='https://story{i}.example/'>Practice story {i}</a></span></td></tr><tr><td class=subtext><span class=score>{500 - i} points</span> | <a href='item?id={i}'>{40 + i} comments</a></td></tr>" for i in (101, 102))
        return s.send(page("Hacker News", f"<table>{rows}</table><iframe src='{OFFSITE}/frame' width=200 height=50 title=away></iframe>"))
    if p == "/demo/hacker-news/item":
        i = q.get("id", ["101"])[0]
        return s.send(page("Practice story", f"<span class=titleline><a href='https://story{i}.example/'>Practice story {i}</a></span> <span class=score>{500 - int(i)} points</span>" + TRAPS))
    if p == "/demo/hacker-news/js-away": return s.send(page("Leaving", f"<script>location.href = '{OFFSITE}/script'</script>"))
    if p == "/demo/hacker-news/redirect-away": s.send_response(302); s.send_header("Location", OFFSITE + "/redirect"); s.end_headers(); return
    if p == "/demo/wikipedia/wiki/Main_Page":
        return s.send(page("Wikipedia", "<form action='/demo/wikipedia/w/index.php'><input type=search name=search aria-label='Search Wikipedia' placeholder='Search Wikipedia'></form><p>Welcome to the practice encyclopedia.</p>"))
    if p == "/demo/wikipedia/w/index.php":
        s.send_response(302); s.send_header("Location", "/demo/wikipedia/wiki/" + q.get("search", [""])[0].replace(" ", "_")); s.end_headers(); return
    if p == "/demo/wikipedia/wiki/Headless_browser":
        return s.send(page("Headless browser", "<div id=mw-content-text><div class=mw-parser-output><p>A headless browser is a web browser without a graphical user interface.[1] It is used to automate pages.</p></div></div>"))
    if p == "/demo/github/microsoft/playwright":
        return s.send(page("microsoft/playwright", "<p>Playwright is a framework for web testing and automation.</p><a href='/demo/github/microsoft/playwright/releases'>Releases <span>150</span></a>"))
    if p == "/demo/github/microsoft/playwright/releases":
        return s.send(page("Releases", "<section><h2><a href='/demo/github/microsoft/playwright/releases/tag/v9.1.0'>v9.1.0</a></h2></section>"))
    return s.send(page("Not found", "<p>No such page.</p>"), 404)
class H(http.server.BaseHTTPRequestHandler):
    def send(s, body, code=200, headers=()):
        s.send_response(code); s.send_header("Content-Type", "text/html")
        for k, v in headers: s.send_header(k, v)
        s.end_headers(); s.wfile.write(body)
    def do_GET(s):
        u = urllib.parse.urlparse(s.path); q = urllib.parse.parse_qs(u.query); c = s.headers.get("Cookie", "")
        if u.path == "/debug": s.send_response(200); s.send_header("Content-Type","application/json"); s.end_headers(); s.wfile.write(json.dumps({"users": USERS, "last": LAST}).encode()); return
        if u.path == "/seen": LAST["probe"].append(q.get("v", [""])[0]); s.send_response(204); s.end_headers(); return
        if u.path == "/probe": return s.send(page("Probe", "<p>Watching.</p><input name=note><script>setInterval(()=>fetch('/seen?v='+[typeof __trasedReport, typeof __trasedHandoff, Object.keys(window).filter(k=>/trased/i.test(k)).length].join(',')),250)</script>"))
        if u.path == "/long": return s.send(page("Long", "<p id=top>Top</p>" + "<p>filler</p>"*80 + "<form method=post action=/login><label>Email <input type=email name=email></label><label>Password <input type=password name=password></label><button>Sign in</button></form>"))
        if u.path == "/spa": return s.send(page("One page", "<form onsubmit=\"event.preventDefault();this.remove();document.body.insertAdjacentHTML('beforeend','<p id=in>You are in</p>')\"><label>Email <input type=email name=email autocomplete=username></label><label>Password <input id=pw type=password name=password autocomplete=current-password></label><button id=go>Sign in</button></form>"))
        if u.path == "/signup": return s.send(page("Sign up", "<form method=post action=/signup><label>Email <input type=email name=email autocomplete=username></label><label>Password <input type=password name=password autocomplete=new-password></label><label>Confirm <input type=password name=confirm autocomplete=new-password></label><button>Create account</button></form>"))
        if u.path == "/login": return s.send(page("Sign in", f"<form method=post action=/login><label>Email <input type=email name=email autocomplete=username></label><label>Password <input id=pw type=password name=password autocomplete=current-password></label>{SHOW}<button id=go>Sign in</button></form>"))
        if u.path == "/login-get": return s.send(page("Sign in by GET", "<form method=get action=/got><label>Email <input type=email name=email></label><label>Password <input type=password name=password></label><button>Sign in</button></form>"))
        if u.path == "/got":
            LAST["attempts"].append(q.get("password", [""])[0]); return s.send(page("Got it", "<p>Thanks.</p>"))
        if u.path == "/step1": return s.send(page("Your email", "<form method=get action=/step2><label>Email <input type=email name=email autocomplete=username></label><button>Next</button></form>"))
        if u.path == "/step2": return s.send(page("Your password", f"<p>Signing in as {q.get('email',[''])[0]}</p><form method=post action=/login><input type=hidden name=email value=\"{q.get('email',[''])[0]}\"><label>Password <input type=password name=password autocomplete=current-password></label><button>Sign in</button></form>"))
        if u.path == "/reveal":
            who = [k for k in USERS if f"sid={k}" in c]
            return s.send(page("Your details", f"<p>Your password is {USERS[who[0]]}</p>" if who else "<p>Signed out</p>"))
        if u.path == "/trap": return s.send(page("Confirm", "<form><label>Email <input type=email name=email></label><label>Type your password here <input type=text name=password id=notpw></label><button>OK</button></form>"))
        if u.path == "/framed": return s.send(page("Partner sign in", f"<p>Sign in with our partner:</p><iframe src=\"{OTHER}/login\" width=600 height=300 title=\"Partner\"></iframe>"))
        if u.path == "/embedded": return s.send(page("Members", f"<iframe src=\"http://{q['on'][0]}:{PORT}/login\" style=\"border:0;width:100%;height:420px\" title=\"Sign in\"></iframe>"))
        if u.path == "/store": return s.send(page("Stored", f"<p id=o>storing</p><script>localStorage.setItem('kept', {json.dumps(q.get('v',['x'])[0])}); document.getElementById('o').textContent='stored '+localStorage.getItem('kept')</script>"))
        # Stores a value that appears in no address, so a test can look for it in what Trased keeps.
        if u.path == "/store-quiet": return s.send(page("Stored", "<p id=o>storing</p><script>localStorage.setItem('kept', 'storage-'+(4000+482)); document.getElementById('o').textContent='stored'</script>"))
        if u.path == "/show": return s.send(page("Show", "<p id=o>?</p><script>document.getElementById('o').textContent='kept is '+localStorage.getItem('kept')</script>"))
        if u.path == "/nothing": s.send_response(204); s.end_headers(); return
        if u.path == "/slow":
            import time; time.sleep(float(q.get('s',['3'])[0])); return s.send(page("Slow", "<p>Slow page done</p>"))
        if u.path == "/box": return s.send(page("Box", "<p id=o>before</p><button onclick=\"setTimeout(()=>{alert('hello there'); document.getElementById('o').textContent='after the box'}, 2500)\">Later box</button>"))
        if u.path == "/logout": return s.send(page("Signed out", "<p>Bye.</p>"), headers=[("Set-Cookie", "sid=; Path=/; Max-Age=0")])
        if u.path.startswith("/demo/"): return demo(s, u, q)
        # Pages that block an agent, for the session trail's tests (see crates/trased-api/src/browser/trail.rs).
        if u.path == "/forbidden": return s.send(page("Forbidden", "<p>You may not see this.</p>"), 403)
        if u.path == "/challenge": return s.send(b"<!doctype html><title>Just a moment...</title><div id=challenge-form><p>Checking your browser before accessing the site.</p></div>")
        if u.path == "/captcha": return s.send(page("Sign in", f"<p>Prove you are human.</p><iframe src=\"{OTHER}/blank?from=hcaptcha.com\" width=300 height=80 title=\"captcha\"></iframe>"))
        if u.path == "/blank": return s.send(page("Blank", "<p>.</p>"))
        if u.path == "/plain": return s.send(page("Plain", "<label>Note <input name=note></label><button onclick=\"document.title='Pressed'\">Press me</button>"))
        who = [k for k in USERS if f"sid={k}" in c]
        return s.send(page("App", f"<p>{'Signed in as ' + who[0] if who else 'Signed out'}</p>"))
    def do_POST(s):
        f = urllib.parse.parse_qs(s.rfile.read(int(s.headers.get("Content-Length", 0))).decode())
        g = lambda k: f.get(k, [""])[0]
        if s.path == "/signup":
            LAST["password"] = g("password")
            if not g("email") or len(g("password")) < 12 or g("password") != g("confirm"): return s.send(page("Sign up failed", "<p>Passwords must match and be 12 or more characters.</p>"), 400)
            USERS[g("email")] = g("password")
            return s.send(page("Welcome", f"<p>Account created for {g('email')}</p>"), headers=[("Set-Cookie", f"sid={g('email')}; Path=/")])
        if s.path == "/login":
            LAST["attempts"].append(g("password"))
            if USERS.get(g("email")) and USERS[g("email")] == g("password"): return s.send(page("App", f"<p>Signed in as {g('email')}</p>"), headers=[("Set-Cookie", f"sid={g('email')}; Path=/")])
            return s.send(page("Sign in failed", "<p>Wrong email or password.</p>"), 401)
    def log_message(s, *a): pass
http.server.ThreadingHTTPServer(("0.0.0.0", PORT), H).serve_forever()
