#!/usr/bin/env python3
"""A rough measure of what a launched browser costs, to size LAUNCHER_MIN_IDLE and LAUNCHER_MAX.

    python3 e2e/capacity.py [sessions]

Opens sessions through the API on browsers from trased-launcher and reports how long a session
takes to open with no ready browser (cold) and with one waiting (warm), and the memory and CPU
each browser container uses idle and with a page open. The numbers are this machine's, not the
production server's.
"""
import os, statistics, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "lib")); from trased import *
import trased

N = int(sys.argv[1]) if len(sys.argv) > 1 else 10
POOL = "e2e-cap"
ensure_services(); build(); site = Site()
L = Launcher(pool=POOL, min_idle=0, log="launcher-cap.log"); L.remove_all()
trased._cleanup.insert(0, ("cap-containers", L.remove_all))
L.start(wait_idle=False)
a = Api(fresh_db("trased_e2e_capacity"), TRASED_LAUNCHER_URL=L.url, TRASED_LAUNCHER_TOKEN=LAUNCHER_TOKEN).start()
KEYS = [a.cli_key(f"cap-{i}")[0] for i in range(N)]


def timed_open(key, path="/login"):
    t = time.time(); s = S(a, key, site.url + path); return s, time.time() - t


def stats():
    """Memory in MB and CPU % of each of the pool's containers, as `docker stats` has them now."""
    ids = [b["info"]["Id"] for b in launched(POOL)]
    if not ids: return {}
    out = trased._run(["docker", "stats", "--no-stream", "--format", "{{.ID}} {{.MemUsage}} {{.CPUPerc}}", *ids]).stdout
    res = {}
    for line in out.splitlines():
        cid, mem, _, _, cpu = line.split()[:5]
        n = float(re.match(r"[\d.]+", mem).group(0)); mb = n * (1024 if mem.endswith("GiB") else 1 if mem.endswith("MiB") else 1 / 1024)
        res[cid] = (mb, float(cpu.rstrip("%")))
    return res


cold = []
for i in range(3):
    s, t = timed_open(KEYS[0]); cold.append(t); s.close(); until(lambda: not launched(POOL), 15)
L.stop()
L = Launcher(pool=POOL, min_idle=3, log="launcher-cap.log").start()
idle_mem = [m for m, _ in stats().values()]
warm = []
for i in range(3):
    until(lambda: L.status().get("idle") == 3, 30)
    s, t = timed_open(KEYS[0]); warm.append(t); s.close()
L.stop()
L = Launcher(pool=POOL, min_idle=0, log="launcher-cap.log").start(wait_idle=False)
sessions = [timed_open(KEYS[i], "/long")[0] for i in range(N)]
time.sleep(5)
busy = stats()
mem = [m for m, _ in busy.values()]; cpu = [c for _, c in busy.values()]
for s in sessions: s.close()

mb = lambda xs: f"{statistics.mean(xs):.0f} MB average, {max(xs):.0f} MB most" if xs else "n/a"
print(f"machine: {os.cpu_count()} CPUs, {int(open('/proc/meminfo').read().split()[1]) // 1024} MB memory (this workspace, not the production server)")
print(f"session open, cold (a container started for it): {statistics.median(cold):.2f}s median of {[round(x, 2) for x in cold]}")
print(f"session open, warm (a ready browser waiting):     {statistics.median(warm):.2f}s median of {[round(x, 2) for x in warm]}")
print(f"an idle ready container: {mb(idle_mem)}")
print(f"{len(busy)} containers each with a session on a simple page: {mb(mem)}; CPU at rest {statistics.mean(cpu):.1f}% average")
finish()
