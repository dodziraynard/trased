"""What every area of the suite shares: the services a run needs, the API under test,
a browser session, the practice site, and the checks themselves.

An area script imports this, asks for what it needs, and calls `finish()` at the end.
Nothing here is specific to one area.
"""
import asyncio, atexit, base64, hashlib, html, http.server, json, mimetypes, os, re, signal, socket, subprocess, sys, threading, time
import urllib.error, urllib.parse, urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BIN = ROOT / "target" / "debug" / "trased-api"
BROWSERD = ROOT / "target" / "debug" / "browserd"
LAUNCHER_BIN = ROOT / "target" / "debug" / "trased-launcher"
# E2E_LAUNCHER=1 runs every area with each session in a browser container of its own, from
# trased-launcher, in place of the fixed browser containers.
LAUNCHER = os.environ.get("E2E_LAUNCHER") == "1"
LAUNCHER_NET = os.environ.get("E2E_LAUNCHER_NET", "trased-e2e-net")
LAUNCHER_TOKEN = "e2e-launcher-token-" + "0" * 24
WORK = Path(os.environ.get("E2E_WORK", "/tmp/trased-e2e"))
WORK.mkdir(parents=True, exist_ok=True)
(WORK / "shots").mkdir(exist_ok=True)

PGHOST = os.environ.get("E2E_PGHOST", "127.0.0.1")
PGPORT = os.environ.get("E2E_PGPORT", "5544")
PGUSER = os.environ.get("E2E_PGUSER", "postgres")
# How a browser container reaches a server on this machine: Docker's default bridge.
HOST_FROM_CONTAINER = os.environ.get("E2E_HOST_FROM_CONTAINER", "172.17.0.1")
VAULT_KEY = base64.b64encode(bytes([9]) * 32).decode()
ANALYTICS = re.compile(r"https?://[^/]*(karioai\.com|posthog\.com)/")

plain = urllib.request.build_opener(urllib.request.ProxyHandler({}))
_no_redirect = urllib.request.build_opener(urllib.request.ProxyHandler({}), type("N", (urllib.request.HTTPRedirectHandler,), {"redirect_request": lambda *a, **k: None}))
_cleanup = []


def _run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, **kw)


def up(port, host="127.0.0.1"):
    s = socket.socket(); s.settimeout(0.3)
    try:
        s.connect((host, int(port))); return True
    except Exception:
        return False
    finally:
        s.close()


def free_port():
    """A port nothing is listening on. Never assume a fixed one is free."""
    s = socket.socket(); s.bind(("127.0.0.1", 0)); p = s.getsockname()[1]; s.close(); return p


def port_for(name):
    """The port the runner chose for this run, or a free one when a script is run by itself."""
    v = os.environ.get(name)
    if not v:
        # The site is built against the API's address, so the API keeps its usual port when that
        # port is free and the build can be reused. Every other port is whatever is free.
        usual = 23917 if name == "E2E_API_PORT" else None
        v = str(usual if usual and not up(usual) else free_port()); os.environ[name] = v
    return int(v)


# ---- the services a run needs

def ensure_services():
    """Starts Docker and Postgres when they are not running. Never stops either."""
    if _run(["docker", "info"]).returncode != 0:
        subprocess.Popen(["dockerd"], stdout=open(WORK / "dockerd.log", "a"), stderr=subprocess.STDOUT, start_new_session=True)
        for _ in range(60):
            if _run(["docker", "info"]).returncode == 0: break
            time.sleep(1)
        else:
            raise SystemExit("Docker is not running and could not be started. Start it and run the suite again.")
    if _run(["pg_isready", "-h", PGHOST, "-p", PGPORT]).returncode != 0:
        data = Path(os.environ.get("E2E_PGDATA", "/tmp/pg"))
        pgbin = sorted(Path("/usr/lib/postgresql").glob("*/bin"))
        if not pgbin:
            raise SystemExit(f"Postgres is not answering on {PGHOST}:{PGPORT}. Start it, or set E2E_PGHOST and E2E_PGPORT.")
        if not (data / "PG_VERSION").exists():
            data.mkdir(parents=True, exist_ok=True); _run(["chown", "postgres", str(data)])
            _run(["su", "postgres", "-c", f"{pgbin[-1]}/initdb -D {data} -A trust"])
        _run(["su", "postgres", "-c", f"{pgbin[-1]}/pg_ctl -D {data} -o '-p {PGPORT} -c listen_addresses=127.0.0.1' -l {WORK}/pg.log start"])
        for _ in range(30):
            if _run(["pg_isready", "-h", PGHOST, "-p", PGPORT]).returncode == 0: break
            time.sleep(1)
        else:
            raise SystemExit(f"Postgres did not start on port {PGPORT}; see {WORK}/pg.log")


def build():
    """Builds the API and browserd from this checkout."""
    r = subprocess.run(["cargo", "build", "-q", "-p", "trased-api", "-p", "browserd", "-p", "trased-launcher"], cwd=ROOT)
    if r.returncode != 0:
        raise SystemExit("cargo build failed")


def _tree_hash(*paths):
    h = hashlib.sha256()
    for p in paths:
        p = ROOT / p
        for f in sorted([p] if p.is_file() else [x for x in p.rglob("*") if x.is_file()]):
            h.update(str(f.relative_to(ROOT)).encode()); h.update(f.read_bytes())
    return h.hexdigest()[:12]


def browser_image():
    """The browser image for this checkout: Chrome plus the browserd built from these sources.

    The tag carries a hash of browserd's sources and the image's files, so a change to either
    builds a new image and an unchanged checkout reuses the one it has.

    A full build downloads Chrome and a Linux base. Where that is slow or not possible, set
    E2E_BROWSER_BASE to any earlier Trased browser image: this checkout's browserd is then
    built here and put on top of it, which is all that differs unless the Dockerfile changed.
    """
    if os.environ.get("E2E_BROWSER_IMAGE"):
        return os.environ["E2E_BROWSER_IMAGE"]
    tag = "trased-browser:e2e-" + _tree_hash("crates/browserd", "crates/trased-cdp", "docker/trased-browser", "Cargo.lock")
    if _run(["docker", "image", "inspect", tag]).returncode != 0:
        base = os.environ.get("E2E_BROWSER_BASE")
        if base:
            build()
            ctx = WORK / "image"; ctx.mkdir(exist_ok=True)
            (ctx / "browserd").write_bytes(BROWSERD.read_bytes())
            (ctx / "Dockerfile").write_text(f"FROM {base}\nUSER root\nCOPY browserd /usr/local/bin/browserd\nRUN chmod +x /usr/local/bin/browserd\nUSER 1001:1001\n")
            r = _run(["docker", "build", "-q", "-t", tag, str(ctx)])
        else:
            r = _run(["docker", "build", "-q", "-f", str(ROOT / "docker/trased-browser/Dockerfile"), "-t", tag, str(ROOT)])
        if r.returncode != 0:
            raise SystemExit("The browser image did not build:\n" + r.stderr[-1500:])
    os.environ["E2E_BROWSER_IMAGE"] = tag
    return tag


def container(n=1, grace=None, token=None, allow=(), egress=None, hosts=()):
    if LAUNCHER:
        # The launcher starts the browsers; what a test asks of them becomes the launcher's settings.
        # A shared token means nothing there: every browser has its own.
        return launcher(grace=grace, allow=allow, egress=egress, hosts=hosts).url
    return _fixed_container(n, grace, token, allow, egress, hosts)


def _fixed_container(n=1, grace=None, token=None, allow=(), egress=None, hosts=()):
    """Starts browser container `n` afresh, the way production runs it, and returns its address.
    `grace` is how long the browser keeps a session whose server has gone away; `token` is the
    shared secret its daemon asks callers for.

    Its pages reach the public internet and the practice site, and nothing else on this machine
    or its networks: production's rule, with the one exception a test needs. `allow` names more
    `host:port` pairs to let through; `egress="open"` runs it with no rule at all, as a browser
    image from before the rule did. `hosts` are `name:address` pairs the container resolves itself."""
    port = port_for(f"E2E_BROWSER_PORT_{n}"); name = f"trased-e2e-browser-{port}"
    _run(["docker", "rm", "-f", name])
    cmd = ["docker", "run", "-d", "--name", name]
    if grace is not None: cmd += ["-e", f"BROWSERD_ORPHAN_SECONDS={grace}"]
    if token: cmd += ["-e", f"BROWSERD_TOKEN={token}"]
    cmd += ["-e", "BROWSERD_EGRESS_ALLOW=" + ",".join([f"{HOST_FROM_CONTAINER}:{port_for('E2E_SITE_PORT')}", *allow])]
    if egress: cmd += ["-e", f"BROWSERD_EGRESS={egress}"]
    for pair in hosts: cmd += ["--add-host", pair]
    cmd += ["--security-opt", f"seccomp={ROOT}/docker/trased-browser/chrome-seccomp.json", "--security-opt", "no-new-privileges:true",
            "--cap-drop", "ALL", "--read-only", "--tmpfs", "/tmp", "--shm-size", "1g", "-p", f"127.0.0.1:{port}:7400", browser_image()]
    r = _run(cmd)
    if r.returncode != 0:
        raise SystemExit("The browser container did not start:\n" + r.stderr[-800:])
    if name not in [c for c, _ in _cleanup]:
        _cleanup.append((name, lambda name=name: _run(["docker", "rm", "-f", name])))
    for _ in range(150):
        try:
            plain.open(f"http://127.0.0.1:{port}/health", timeout=2).read(); return f"http://127.0.0.1:{port}"
        except Exception:
            time.sleep(0.2)
    raise SystemExit("The browser container did not answer")


def remove_container(n=1):
    if LAUNCHER: return
    _run(["docker", "rm", "-f", f"trased-e2e-browser-{port_for(f'E2E_BROWSER_PORT_{n}')}"])


def browser_health(n=1):
    if LAUNCHER:
        return health_or_none(browser_url(n)) or {}
    return json.loads(plain.open(browser_url(n) + "/health", timeout=5).read())


def connected_clients():
    """How many DevTools connections the browsers have open, in either mode."""
    urls = [b["url"] for b in launched()] if LAUNCHER else [browser_url(1), browser_url(2)]
    return sum((health_or_none(u) or {}).get("connected", 0) for u in urls)


def remove_browser_at(url):
    """Takes away the browser container at `url`, as if it crashed or was replaced. Launcher mode."""
    for b in launched():
        if b["url"] == url.rstrip("/"):
            _run(["docker", "rm", "-f", b["info"]["Id"]])


def browser_url(n=1):
    if LAUNCHER:
        found = launched()
        return found[n - 1]["url"] if len(found) >= n else "http://127.0.0.1:9"
    return f"http://127.0.0.1:{port_for(f'E2E_BROWSER_PORT_{n}')}"


def leased_browsers():
    """How many browsers have a session's Chrome running, in either mode."""
    if LAUNCHER:
        return sum(1 for b in launched() if health_or_none(b["url"]) and health_or_none(b["url"]).get("leased"))
    return sum(1 for n in (1, 2) if health_or_none(browser_url(n)) and browser_health(n).get("leased"))


def health_or_none(url):
    try: return health_at(url)
    except Exception: return None


# ---- the launcher

class Launcher:
    """trased-launcher on this machine, starting browser containers on the local Docker."""

    def __init__(self, pool="e2e", min_idle=2, max=None, grace=None, allow=(), port=None, log="launcher.log", image=None):
        self.pool = pool; self.min_idle = min_idle; self.max = max; self.grace = grace; self.allow = tuple(allow)
        self.port = port or port_for("E2E_LAUNCHER_PORT"); self.url = f"http://127.0.0.1:{self.port}"
        self.log = str(WORK / log); self.p = None; self.image = image
        _cleanup.append(("launcher", self.stop))

    def env(self):
        e = {k: v for k, v in os.environ.items() if not k.lower().endswith("_proxy")}
        e.update(LAUNCHER_TOKEN=LAUNCHER_TOKEN, LAUNCHER_IMAGE=self.image or browser_image(), LAUNCHER_NETWORK=LAUNCHER_NET, LAUNCHER_ADDRESS="ip",
                 LAUNCHER_POOL=self.pool, LAUNCHER_PORT=str(self.port), LAUNCHER_MIN_IDLE=str(self.min_idle), LAUNCHER_MAX="" if self.max is None else str(self.max),
                 LAUNCHER_MEMORY_MB="1536", LAUNCHER_START_TIMEOUT_SECONDS="40",
                 LAUNCHER_EGRESS_ALLOW=",".join([f"{HOST_FROM_CONTAINER}:{port_for('E2E_SITE_PORT')}", *self.allow]))
        if self.grace is not None: e["LAUNCHER_ORPHAN_SECONDS"] = str(self.grace)
        # E2E_LAUNCHER_DOCKER_HOST runs the launcher through a socket proxy, as production does.
        if os.environ.get("E2E_LAUNCHER_DOCKER_HOST"): e["DOCKER_HOST"] = os.environ["E2E_LAUNCHER_DOCKER_HOST"]
        return e

    def start(self, wait_idle=True):
        if _run(["docker", "network", "inspect", LAUNCHER_NET]).returncode != 0:
            _run(["docker", "network", "create", LAUNCHER_NET])
        self.p = subprocess.Popen([str(LAUNCHER_BIN)], env=self.env(), stdout=open(self.log, "a"), stderr=subprocess.STDOUT)
        for _ in range(200):
            if self.p.poll() is not None:
                raise SystemExit("the launcher exited: " + open(self.log).read()[-800:])
            try:
                plain.open(self.url + "/health", timeout=1).read(); break
            except Exception:
                time.sleep(0.1)
        if wait_idle:
            until(lambda: self.status().get("idle", 0) >= min(self.min_idle, self.max or self.min_idle), 60, 0.2)
        return self

    def alive(self):
        return self.p is not None and self.p.poll() is None

    def kill(self):
        self.p.kill(); self.p.wait(5)

    def stop(self):
        if self.alive():
            self.p.send_signal(signal.SIGTERM)
            try: self.p.wait(10)
            except Exception: self.p.kill()

    def call(self, m, p, body=None, tok=LAUNCHER_TOKEN):
        r = urllib.request.Request(self.url + p, method=m, data=json.dumps(body).encode() if body is not None else (b"" if m == "POST" else None),
                                   headers={"Content-Type": "application/json", **({"Authorization": "Bearer " + tok} if tok else {})})
        try:
            with plain.open(r, timeout=90) as res:
                raw = res.read(); return res.status, (json.loads(raw) if raw else None)
        except urllib.error.HTTPError as e:
            raw = e.read()
            try: return e.code, json.loads(raw)
            except Exception: return e.code, raw

    def status(self):
        try: return self.call("GET", "/status")[1] or {}
        except Exception: return {}

    def remove_all(self):
        for c in _run(["docker", "ps", "-aq", "--filter", f"label=trased.launcher.pool={self.pool}"]).stdout.split():
            _run(["docker", "rm", "-f", c])


_launcher = [None]


def launcher(grace=None, allow=(), egress=None, hosts=(), max=None, keep=False):
    """The launcher every area shares in launcher mode, (re)started with these browser settings.
    New browser settings start every browser afresh, as `container` does in fixed mode; a new
    maximum alone (`keep`) restarts only the launcher, which takes its containers over."""
    if egress or hosts:
        print("NOTE launcher mode: the launcher has no setting for egress=open or extra hosts; the browsers start guarded as in production", flush=True)
    cur = _launcher[0]
    if keep and cur:
        grace, allow = cur.grace, cur.allow
    if cur and cur.alive() and cur.grace == grace and cur.allow == tuple(allow) and cur.max == max:
        return cur
    if cur:
        cur.stop()
        if not keep: cur.remove_all()
    # Registered before the launcher, so the containers go after it has stopped and can start no more.
    if not any(n == "launcher-containers" for n, _ in _cleanup):
        _cleanup.append(("launcher-containers", lambda: Launcher.remove_all(_launcher[0])))
    L = Launcher(grace=grace, allow=allow, max=max)
    if not keep: L.remove_all()
    _launcher[0] = L.start()
    return L


def launched(pool="e2e"):
    """The pool's browser containers, oldest first: their address, id and whether a session has them."""
    out = []
    for c in _run(["docker", "ps", "-q", "--filter", f"label=trased.launcher.pool={pool}"]).stdout.split():
        info = json.loads(_run(["docker", "inspect", c]).stdout)[0]
        ip = info["NetworkSettings"]["Networks"].get(LAUNCHER_NET, {}).get("IPAddress")
        out.append({"id": info["Config"]["Labels"].get("trased.lease"), "url": f"http://{ip}:7400", "created": info["Created"], "info": info})
    return sorted(out, key=lambda b: b["created"])


def health_at(url):
    """The health of the browser at `url` (a slot address the server wrote down)."""
    return json.loads(plain.open(url.rstrip("/") + "/health", timeout=5).read())


def slots(count=1):
    return ",".join(f"headless:http://127.0.0.1:{port_for(f'E2E_BROWSER_PORT_{n}')}" for n in range(1, count + 1))


# ---- the database

def psql(q, db):
    return _run(["psql", "-qtA", "-h", PGHOST, "-p", PGPORT, "-U", PGUSER, db, "-c", q]).stdout.strip()


def fresh_db(name):
    # Two checkouts running the suite at once on one Postgres each set a prefix of their own.
    name = os.environ.get("E2E_DB_PREFIX", "") + name
    psql(f"drop database if exists {name} with (force)", "postgres"); psql(f"create database {name}", "postgres")
    _cleanup.append((name, lambda name=name: psql(f"drop database if exists {name} with (force)", "postgres")))
    return name


# ---- the practice site

class Site:
    """The practice site, started for this area and stopped with it."""

    def __init__(self):
        self.port = port_for("E2E_SITE_PORT")
        if up(self.port):
            raise SystemExit(f"port {self.port} is taken; the practice site can't start")
        self.p = subprocess.Popen([sys.executable, str(Path(__file__).with_name("site.py")), str(self.port)], stdout=open(WORK / "site.log", "a"), stderr=subprocess.STDOUT)
        _cleanup.append(("site", self.stop))
        for _ in range(50):
            if up(self.port): break
            time.sleep(0.1)
        self.url = f"http://{HOST_FROM_CONTAINER}:{self.port}"     # as the browser container sees it
        self.host = f"{HOST_FROM_CONTAINER}:{self.port}"
        self.local = f"http://127.0.0.1:{self.port}"                # as this script sees it
        self.other = f"http://192.0.2.2:{self.port}"                # the same pages, a different site

    def debug(self):
        return json.loads(plain.open(self.local + "/debug").read())

    def post(self, path, form):
        return plain.open(urllib.request.Request(self.local + path, data=urllib.parse.urlencode(form).encode()), timeout=10).status

    def stop(self):
        if self.p.poll() is None:
            self.p.terminate()


# ---- the API under test

_seen = []   # every response body any run of the server gave, for `leaks`


class Api:
    """One run of the server. Start a second one on the same database to act out a restart."""

    def __init__(self, db, port=None, browsers=1, log="api.log", **env):
        self.db = db; self.port = port or port_for("E2E_API_PORT"); self.browsers = browsers; self.env = env
        self.B = f"http://127.0.0.1:{self.port}"; self.WS = f"ws://127.0.0.1:{self.port}"
        self.log = str(WORK / log); self.p = None; self.seen = _seen; self.hd = {}
        self.site_url = f"http://127.0.0.1:{port_for('E2E_WEB_PORT')}"
        _cleanup.append(("api", self.stop))

    def start(self, wait=True, vault=VAULT_KEY, binary=None, **more):
        if up(self.port):
            raise SystemExit(f"port {self.port} is taken; the API can't start")
        e = {k: v for k, v in os.environ.items() if not k.lower().endswith("_proxy")}
        e.update(DATABASE_URL=f"postgres://{PGUSER}@{PGHOST}:{PGPORT}/{self.db}", TRASED_PORT=str(self.port), TRASED_PUBLIC_URL=self.B,
                 TRASED_SITE_URL=self.site_url, TRASED_BROWSER_SLOTS=slots(self.browsers), TRASED_ALLOW_PRIVATE="on", NO_PROXY="*")
        # Nothing a test does may send an email, take a payment, or use a production secret.
        for k in ("TRASED_VAULT_KEY", "TRASED_BROWSERD_TOKEN", "RESEND_API_KEY", "STRIPE_SECRET_KEY", "TRASED_LAUNCHER_URL", "TRASED_LAUNCHER_TOKEN"):
            e.pop(k, None)
        if vault: e["TRASED_VAULT_KEY"] = vault
        if LAUNCHER and "TRASED_LAUNCHER_URL" not in more and "TRASED_LAUNCHER_URL" not in self.env:
            # As many browsers in use at once as the fixed mode would have containers.
            e.update(TRASED_LAUNCHER_URL=launcher(max=self.browsers, keep=True).url, TRASED_LAUNCHER_TOKEN=LAUNCHER_TOKEN)
        e.update(self.env); e.update(more)
        e = {k: v for k, v in e.items() if v is not None}
        self.p = subprocess.Popen([str(binary or BIN)], env=e, stdout=open(self.log, "a"), stderr=subprocess.STDOUT)
        self._env = e
        if wait: self.wait_up()
        return self

    def wait_up(self, secs=40):
        t = time.time()
        while time.time() - t < secs:
            if self.p.poll() is not None:
                raise SystemExit("the API exited: " + open(self.log).read()[-800:])
            try:
                if self.http("GET", "/health", timeout=2)[0] == 200: return time.time() - t
            except Exception:
                pass
            time.sleep(0.05)
        raise SystemExit("the API did not start: " + open(self.log).read()[-800:])

    def alive(self):
        return self.p is not None and self.p.poll() is None

    def term(self, wait=True):
        """A polite stop, as a deploy does. Returns how long it took to exit."""
        t = time.time(); self.p.send_signal(signal.SIGTERM)
        if wait:
            self.p.wait(40); return time.time() - t

    def kill(self):
        """A crash."""
        self.p.kill(); self.p.wait(5)

    def stop(self):
        if self.alive():
            self.p.send_signal(signal.SIGTERM)
            try: self.p.wait(20)
            except Exception: self.p.kill()

    def restart(self, **more):
        self.stop(); return self.start(**more)

    def psql(self, q):
        return psql(q, self.db)

    def http(self, m, p, body=None, tok=None, raw=False, timeout=90, headers=None):
        """One request. Returns (status, body); the response headers are left in `self.hd`.
        Every body is kept in `self.seen`, which is what `leaks` searches."""
        h = {"Content-Type": "application/json", "Accept": "application/json, text/event-stream"}
        if tok: h["Authorization"] = "Bearer " + tok
        h.update(headers or {})
        r = urllib.request.Request(self.B + p, method=m, data=json.dumps(body).encode() if body is not None else None, headers=h)
        try:
            x = _no_redirect.open(r, timeout=timeout); d = x.read(); code = x.status; self.hd = dict(x.headers)
        except urllib.error.HTTPError as e:
            d = e.read(); code = e.code; self.hd = dict(e.headers)
        self.seen.append(d)
        if raw: return code, d
        return code, (json.loads(d) if d[:1] in (b"{", b"[") else d.decode(errors="replace"))

    def http3(self, m, p, body=None, tok=None, timeout=90):
        """As `http`, returning the headers too: (status, headers, body)."""
        code, v = self.http(m, p, body, tok, timeout=timeout); return code, self.hd, v

    def header(self, name):
        return next((v for k, v in self.hd.items() if k.lower() == name.lower()), "")

    def signin(self, email):
        """Signs in by email link, reading the link from the server's log as a person would from their inbox."""
        before = len(re.findall(r"verify\?token=", open(self.log).read()))
        self.psql("delete from login_links")   # a second link for the same address is refused for a moment
        self.http("POST", "/api/auth/email/request-link", {"email": email})
        for _ in range(60):
            t = re.findall(r"verify\?token=([A-Za-z0-9]+)", open(self.log).read())
            if len(t) > before: break
            time.sleep(0.1)
        else:
            raise SystemExit("no sign-in link appeared in the API's log")
        self.http("GET", "/api/auth/email/verify?token=" + t[-1])
        return self.header("location").split("#token=")[1]

    def user_key(self, tok, name="agent"):
        """An API key made in the dashboard. Returns (key, id)."""
        v = self.http("POST", "/api/keys", {"name": name}, tok)[1]; return v["key"], v["id"]

    def cli_key(self, name):
        """An API key with no account behind it, made on the command line. Returns (key, id)."""
        out = _run([str(BIN), "keys", "create", name], env=self._env).stdout
        k = re.search(r"trsd_[A-Za-z0-9]+", out).group(0)
        return k, self.psql(f"select id from api_keys where name='{name}' and user_id is null order by created_at desc limit 1")

    def mcp(self, method, params=None, tok=None, ui=False, session=None, raw=False):
        """One MCP request. `ui` says the client can show in-chat views."""
        if ui and not session:
            session = self.mcp_session(tok, ui=True)
        body = {"jsonrpc": "2.0", "id": 1, "method": method}
        if params is not None: body["params"] = params
        code, v = self.http("POST", "/mcp", body, tok, headers={"Mcp-Session-Id": session} if session else None)
        return (code, v) if raw else v

    def mcp_session(self, tok, ui=False):
        caps = {"extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}}} if ui else {}
        self.http("POST", "/mcp", {"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": caps, "clientInfo": {"name": "e2e", "version": "0"}}}, tok)
        return self.header("mcp-session-id")

    def tool(self, name, args, tok, **kw):
        """Calls an MCP tool. Returns (text, is_error)."""
        v = self.mcp("tools/call", {"name": name, "arguments": args}, tok, **kw)
        if "result" not in v: return json.dumps(v), True
        r = v["result"]; return "\n".join(c.get("text", "") for c in r.get("content", [])), bool(r.get("isError"))

    def tools(self, tok=None, **kw):
        """The tools the server lists, by name."""
        return {t["name"]: t for t in self.mcp("tools/list", None, tok, **kw)["result"]["tools"]}

    def leaks(self, *secrets):
        """Which responses so far contain any of `secrets`, in any form a page or a reply could carry it."""
        return [i for i, b in enumerate(self.seen) if secret_in(b, *secrets)]


def secret_forms(secret):
    """Every way a secret could turn up in something an agent reads: as it is, percent-encoded,
    as HTML entities, with markdown's backslashes, and inside JSON."""
    forms = {secret, urllib.parse.quote(secret, safe=""), urllib.parse.quote_plus(secret), html.escape(secret), html.escape(secret, quote=False),
             "".join(f"&#{ord(c)};" for c in secret), re.sub(r"([\\`*_{}\[\]()#+\-.!|<>~])", r"\\\1", secret), json.dumps(secret)[1:-1]}
    return {f for f in forms if f}


def secret_in(blob, *secrets):
    """Whether `blob` (bytes or text) gives away any of `secrets`.

    Besides the forms above, the longest run of letters and digits in a secret must not
    appear either: that catches an encoding nobody thought of."""
    if isinstance(blob, str): blob = blob.encode()
    for s in secrets:
        if any(f.encode() in blob for f in secret_forms(s)): return True
        run = max(re.findall(r"[A-Za-z0-9]+", s), key=len)
        if len(run) >= 5 and run.encode() in blob: return True
    return False


# ---- a browser session, driven through the REST API

# How one control reads in a page's text. This is the only place that knows the format:
# a change to how pages are written is a change here and nowhere else.
# A control is `[id role name (states) = "value"]`: a link, or a clickable thing with no role of its own,
# carries no role word; states and value are there only when it has them. Names hold no brackets.
CONTROL = re.compile(r'\[(\d+)(?: ([^\[\]]*))?\]')
ROLES = {"button", "link", "textbox", "combobox", "checkbox", "radio", "menuitem", "tab", "searchbox", "switch", "slider", "option",
         "menuitemcheckbox", "menuitemradio", "spinbutton", "treeitem"}
STATES = {"focused", "disabled", "expanded", "checked", "selected"}


def _control(i, inner):
    """(id, role, name, states, value) of one control; value is None when it shows none."""
    inner = inner or ""
    value = None
    m = re.search(r' = "((?:[^"\\]|\\.)*)"$', inner) or re.match(r'= "((?:[^"\\]|\\.)*)"$', inner)
    if m:
        value, inner = m.group(1), inner[:m.start()]
    states = []
    m = re.search(r'(?:^| )\(([a-z, ]+)\)$', inner)
    if m and all(w.strip() in STATES for w in m.group(1).split(",")):
        states, inner = [w.strip() for w in m.group(1).split(",")], inner[:m.start()]
    first, _, rest = inner.partition(" ")
    role, name = (first, rest) if first in ROLES else ("link", inner)
    return int(i), role, name.strip(), states, value


def controls(text):
    """Every control in a page's text, as (id, role, name)."""
    return [_control(i, inner)[:3] for i, inner in CONTROL.findall(text)]


def control_id(text, label, role=None):
    """The id of the first control whose name starts with `label`."""
    return next((i for i, r, name in controls(text) if name.strip().startswith(label) and (role is None or r == role)), None)


def values(text):
    """What each field on the page shows as its value: {name: value}. A field with no value is left out."""
    out = {}
    for i, inner in CONTROL.findall(text):
        _, _, name, _, value = _control(i, inner)
        if value is not None:
            out.setdefault(name, value)
    return out


# What a field holding something the agent may not see shows in place of its value.
MASK = "••••"
# What page text shows in place of words the agent may not see.
HIDDEN = "[hidden]"


def new_notes(reply, earlier=None):
    """The notes on a reply that an earlier reply did not carry."""
    old = (earlier or {}).get("notes", []) if isinstance(earlier, dict) else []
    return [n for n in (reply.get("notes", []) if isinstance(reply, dict) else []) if n not in old]


class S:
    """A browser session."""

    def __init__(self, api, key, url=None, profile=None, sid=None):
        self.a = api; self.k = key
        if sid:
            self.id = sid; return
        self.code, self.v = api.http("POST", "/v1/sessions", {"url": url, **({"profile": profile} if profile else {})}, key)
        self.id = self.v.get("id") if isinstance(self.v, dict) else None
        assert self.id, (self.code, self.v)

    def on(self, api):
        """The same session, asked of another run of the server."""
        self.a = api; return self

    def look_full(self, timeout=90): return self.a.http("GET", f"/v1/sessions/{self.id}/look", tok=self.k, timeout=timeout)
    def look(self): return self.look_full()[1]
    def text(self):
        v = self.look(); return v.get("text", "") if isinstance(v, dict) else str(v)
    def md(self): return self.a.http("GET", f"/v1/sessions/{self.id}/markdown", tok=self.k)[1]
    def nav(self, url): return self.a.http("POST", f"/v1/sessions/{self.id}/navigate", {"url": url}, self.k)[1]
    def act(self, **b): return self.a.http("POST", f"/v1/sessions/{self.id}/act", b, self.k)[1]
    def login(self, **b): return self.a.http("POST", f"/v1/sessions/{self.id}/login", b, self.k)[1]
    def shot(self): return self.a.http("GET", f"/v1/sessions/{self.id}/screenshot", tok=self.k, raw=True)
    def snap(self): return self.a.http("POST", f"/v1/sessions/{self.id}/snapshots", {}, self.k)
    def info(self): return self.a.http("GET", f"/v1/sessions/{self.id}", tok=self.k)
    def cid(self, label, text=None): return control_id(text if text is not None else self.text(), label)
    def click(self, label): return self.act(action="click", id=self.cid(label))
    def type(self, label, text): return self.act(action="type", id=self.cid(label), text=text)
    def close(self): return self.a.http("DELETE", f"/v1/sessions/{self.id}", tok=self.k)[0]


# ---- the person's side of a hand-off

class View:
    """The person's page during a hand-off: connects, says hello, and collects what it is sent."""

    SCREEN = {"w": 390, "h": 700, "scale": 2, "touch": True}

    def __init__(self, api, path, hello):
        self.api = api; self.path = path; self.hello = hello; self.msgs = []; self.frames = 0; self.closed = False

    async def __aenter__(self):
        import websockets
        self.ws = await websockets.connect(self.api.WS + self.path, proxy=None, max_size=None)
        await self.ws.send(json.dumps(self.hello))

        async def pump():
            try:
                async for m in self.ws:
                    if isinstance(m, bytes): self.frames += 1
                    else: self.msgs.append(json.loads(m))
            except Exception:
                pass
            self.closed = True
        self.task = asyncio.create_task(pump()); return self

    async def __aexit__(self, *a):
        self.task.cancel()
        try: await self.ws.close()
        except Exception: pass

    async def send(self, **m):
        await self.ws.send(json.dumps(m))

    async def tap(self, field):
        x, y = field["x"] + field["w"] / 2, field["y"] + field["h"] / 2
        await self.send(t="touch", p="start", x=x, y=y); await self.send(t="touch", p="end", x=x, y=y)

    async def heard(self, pred, secs=10):
        """Waits for a message matching `pred`."""
        t = time.time()
        while time.time() - t < secs:
            for m in self.msgs:
                if pred(m): return m
            await asyncio.sleep(0.05)
        return None


# ---- the website, built from this checkout and served as production serves it

def build_site(api_url):
    """Builds trased-web against `api_url`. Rebuilt only when the address or the sources changed."""
    web = ROOT / "trased-web"
    if not (web / "node_modules").exists():
        r = _run(["pnpm", "install", "--frozen-lockfile"], cwd=ROOT)
        if r.returncode != 0: raise SystemExit("pnpm install failed:\n" + r.stderr[-800:])
    stamp = web / "build" / ".e2e"
    want = api_url + " " + _tree_hash("trased-web/app", "trased-web/package.json", "trased-web/vite.config.ts")
    if not (stamp.exists() and stamp.read_text() == want):
        r = _run(["npm", "run", "build"], cwd=web, env={**os.environ, "VITE_API_URL": api_url})
        if r.returncode != 0: raise SystemExit("the site did not build:\n" + (r.stdout + r.stderr)[-1500:])
        stamp.write_text(want)
    return web / "build" / "client"


def serve_site(api):
    """Serves the built site the way trased-web/nginx/default.conf does. Returns its address."""
    root = str(build_site(api.B)); port = port_for("E2E_WEB_PORT")

    class H(http.server.BaseHTTPRequestHandler):
        def do_GET(s):
            p = s.path.split("?")[0].split("#")[0]; code, extra = 200, []
            if p.startswith("/handoff/"):
                f = root + "/__spa-fallback.html"; extra = [("Referrer-Policy", "no-referrer"), ("X-Robots-Tag", "noindex, nofollow"), ("Cache-Control", "no-store")]
            else:
                f = next((c for c in (root + p, root + p + ".html", root + p.rstrip("/") + "/index.html") if os.path.isfile(c)), None)
                if not f: f, code = root + "/__spa-fallback.html", 404
            d = open(f, "rb").read()
            s.send_response(code); s.send_header("Content-Type", mimetypes.guess_type(f)[0] or "application/octet-stream"); s.send_header("Content-Length", str(len(d)))
            for k, v in extra: s.send_header(k, v)
            s.end_headers(); s.wfile.write(d)

        def log_message(s, *a): pass

    if up(port): raise SystemExit(f"port {port} is taken; the site can't be served")
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", port), H); threading.Thread(target=srv.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{port}"


# ---- a stand-in chat app, for the view that shows inside a conversation

def chat_host(api, key):
    """Builds and starts e2e/host: a page that mounts an MCP App the way a chat app does, with
    the official host bridge and a sandbox on a second origin. Returns (host address, sandbox page)."""
    d = ROOT / "e2e" / "host"
    if not (d / "node_modules").exists():
        r = _run(["npm", "ci", "--no-audit", "--no-fund"], cwd=d)
        if r.returncode != 0: raise SystemExit("npm ci failed in e2e/host:\n" + r.stderr[-800:])
    stamp = d / "dist" / ".e2e"; want = _tree_hash("e2e/host/src", "e2e/host/index.html", "e2e/host/sandbox.html", "e2e/host/package-lock.json")
    if not (stamp.exists() and stamp.read_text() == want):
        r = _run(["npx", "vite", "build"], cwd=d)
        if r.returncode != 0: raise SystemExit("the test host did not build:\n" + (r.stdout + r.stderr)[-1500:])
        stamp.write_text(want)
    hp, sp = port_for("E2E_HOST_PORT"), port_for("E2E_SANDBOX_PORT")
    for x in (hp, sp):
        if up(x): raise SystemExit(f"port {x} is taken; the test host can't start")
    p = subprocess.Popen(["node", str(d / "serve.mjs")], env={**os.environ, "API": api.B, "KEY": key, "HOST_PORT": str(hp), "SANDBOX_PORT": str(sp)},
                         stdout=open(WORK / "host.log", "a"), stderr=subprocess.STDOUT)
    _cleanup.append(("host", p.terminate))
    for _ in range(50):
        if up(hp) and up(sp): break
        time.sleep(0.1)
    return f"http://localhost:{hp}", f"http://localhost:{sp}/sandbox.html"


# ---- a real browser for the pages people use

analytics_attempts = []
_guarded = [0]


def guard(context):
    """Call on every browser context a test opens. Requests to the analytics hosts are stopped
    and counted, and the run fails if there were any: a test must never report as a visitor."""
    _guarded[0] += 1

    def stop(route):
        analytics_attempts.append(route.request.url); route.abort()
    context.route(ANALYTICS, stop)
    # The tests visit as someone who has already answered the cookie notice, so it does not sit over the page.
    context.add_init_script("try { localStorage.setItem('trased_cookie_consent', 'granted') } catch (e) {}")
    # Web fonts are decoration; without the network they would only slow each page down.
    context.route(re.compile(r"https://fonts\.(googleapis|gstatic)\.com/"), lambda r: r.abort())
    return context


def shot(page, name):
    """Saves a screenshot for a person to look at after the run."""
    path = str(WORK / "shots" / f"{name}.png"); page.screenshot(path=path); return path


# ---- checks

passed = 0
failed = []


def check(name, ok, detail=""):
    """One thing a user relies on. `name` says what they would lose if it failed."""
    global passed
    if ok: passed += 1
    else: failed.append(name)
    print(("PASS " if ok else "FAIL ") + name, "" if ok else str(detail)[:500], flush=True)
    return bool(ok)


def until(cond, secs=10, every=0.1):
    """Waits for `cond()` to be true; returns its last value."""
    t = time.time(); v = cond()
    while not v and time.time() - t < secs:
        time.sleep(every); v = cond()
    return v


def finish():
    if _guarded[0]:
        check("no page the suite opened tried to reach analytics", not analytics_attempts, analytics_attempts[:3])
    print(f"{passed} passed, {len(failed)} failed")
    for n in failed: print("  failed: " + n)
    _teardown()
    sys.exit(1 if failed else 0)


def _teardown():
    while _cleanup:
        _, f = _cleanup.pop()
        try: f()
        except Exception: pass


atexit.register(_teardown)
