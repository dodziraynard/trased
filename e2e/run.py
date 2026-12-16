#!/usr/bin/env python3
"""Runs the end-to-end suite.

    python3 e2e/run.py              every area
    python3 e2e/run.py vault        one area (or several)
    python3 e2e/run.py --list       the areas

    E2E_LAUNCHER=1 python3 e2e/run.py   every area with browsers from trased-launcher

Each area is a script under e2e/areas that starts its own API, database, browser
containers and practice site, and takes them down again. See e2e/README.md.
"""
import os, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "lib"))
import trased

# In the order they are run: the cheapest and most basic first, so a broken build fails early.
AREAS = ["usage", "encryption", "vault", "vault_access", "handoff_api", "handoff_guest", "handoff_page", "handoff_view", "dashboard", "connect", "direct", "survival", "launcher", "demo", "outcomes"]


def main():
    args = [x for x in sys.argv[1:] if not x.startswith("-")]
    if "--list" in sys.argv:
        print("\n".join(AREAS)); return 0
    unknown = [x for x in args if x not in AREAS]
    if unknown:
        print("No such area: " + ", ".join(unknown) + ". Areas: " + ", ".join(AREAS)); return 2
    todo = args or AREAS
    trased.ensure_services(); trased.build(); trased.browser_image()
    # One set of ports for the run, each checked free now; every area reuses them in turn.
    for name in ("E2E_API_PORT", "E2E_WEB_PORT", "E2E_SITE_PORT", "E2E_BROWSER_PORT_1", "E2E_BROWSER_PORT_2", "E2E_HOST_PORT", "E2E_SANDBOX_PORT", "E2E_LAUNCHER_PORT"):
        trased.port_for(name)
    (trased.WORK / "logs").mkdir(exist_ok=True)
    results = []; t0 = time.time()
    for area in todo:
        log = trased.WORK / "logs" / f"{area}.log"; t = time.time()
        print(f"\n== {area}", flush=True)
        with open(log, "w") as out:
            p = subprocess.Popen([sys.executable, "-u", str(HERE / "areas" / f"{area}.py")], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            lines = []
            for line in p.stdout:
                out.write(line); lines.append(line.rstrip("\n"))
                if line.startswith("FAIL "): print("  " + line.rstrip("\n"), flush=True)
            code = p.wait()
        ok = sum(1 for l in lines if l.startswith("PASS ")); bad = [l[5:] for l in lines if l.startswith("FAIL ")]
        crashed = code != 0 and not bad
        if crashed:
            print("  stopped before finishing; the end of its output:"); print("\n".join("    " + l for l in lines[-12:]))
        print(f"  {ok} passed, {len(bad)} failed{', and it stopped early' if crashed else ''}  ({time.time() - t:.0f}s)  log: {log}", flush=True)
        results.append((area, ok, bad, crashed))
    total = sum(r[1] for r in results); bad = [(a, n) for a, _, names, _ in results for n in names]; crashed = [a for a, _, _, c in results if c]
    print(f"\n{total} passed, {len(bad)} failed, in {time.time() - t0:.0f}s")
    for a, n in bad: print(f"  failed in {a}: {n}")
    for a in crashed: print(f"  {a} stopped before finishing")
    return 1 if bad or crashed else 0


if __name__ == "__main__":
    sys.exit(main())
