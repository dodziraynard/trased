// One fresh Chrome per reader per run: the same binary and flags for every
// reader (the flags trased-browser's browserd uses), a profile of its own, and
// a free DevTools port. Readers connect to it over CDP.
//
// Chrome runs headed, each on a virtual display of its own (windows that share
// one cover each other, and a covered window drops clicks): headless Chrome names itself
// "HeadlessChrome" in its user agent and client hints, and some sites turn
// it away. Headed, every reader's browser is the Chrome a person would use.
// Its password manager is off: after a sign-in it opens a dialog over the tab
// ("Save password?", or a data-breach warning) that swallows every click.

import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export const CHROME = process.env.BENCH_CHROME || '/usr/bin/google-chrome';

const FLAGS = [
  '--no-first-run',
  '--no-default-browser-check',
  '--disable-gpu',
  '--disable-sync',
  '--disable-extensions',
  '--disable-component-update',
  '--disable-background-networking',
  '--metrics-recording-only',
  '--password-store=basic',
  '--window-size=1280,900',
];

let next = 90;
const running = new Set();
process.on('exit', () => running.forEach((stop) => stop()));

/** A virtual X display of its own for one Chrome: windows on a shared display cover each other. */
async function xvfb() {
  let n = next++;
  while (existsSync(`/tmp/.X11-unix/X${n}`)) n = next++;
  const x = spawn('Xvfb', [`:${n}`, '-screen', '0', '1920x1080x24', '-nolisten', 'tcp'], { stdio: 'ignore', detached: true });
  x.unref();
  const stop = () => {
    running.delete(stop);
    try {
      process.kill(-x.pid, 'SIGKILL');
    } catch {}
  };
  running.add(stop);
  for (let i = 0; i < 50 && !existsSync(`/tmp/.X11-unix/X${n}`); i++) await new Promise((r) => setTimeout(r, 100));
  return { display: `:${n}`, stop };
}

function freePort() {
  return new Promise((resolve, reject) => {
    const s = createServer();
    s.listen(0, '127.0.0.1', () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
    s.on('error', reject);
  });
}

async function version(port) {
  const res = await fetch(`http://127.0.0.1:${port}/json/version`);
  return res.json();
}

/** Starts Chrome and waits for its DevTools port. */
export async function launch() {
  const port = await freePort();
  const profile = await mkdtemp(join(tmpdir(), 'reader-bench-'));
  await mkdir(join(profile, 'Default'));
  const prefs = { credentials_enable_service: false, profile: { password_manager_enabled: false, password_manager_leak_detection: false } };
  await writeFile(join(profile, 'Default', 'Preferences'), JSON.stringify(prefs));
  const x = await xvfb();
  const child = spawn(CHROME, [...FLAGS, `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, 'about:blank'], {
    stdio: 'ignore',
    detached: true,
    env: { ...process.env, DISPLAY: x.display },
  });
  const deadline = Date.now() + 20_000;
  let info;
  while (!info) {
    try {
      info = await version(port);
    } catch {
      if (Date.now() > deadline) throw new Error('Chrome did not open its DevTools port');
      await new Promise((r) => setTimeout(r, 100));
    }
  }
  return {
    port,
    http: `http://127.0.0.1:${port}`,
    ws: info.webSocketDebuggerUrl,
    browser: info.Browser,
    userAgent: info['User-Agent'],
    async close() {
      try {
        process.kill(-child.pid, 'SIGKILL');
      } catch {}
      await new Promise((r) => setTimeout(r, 200));
      x.stop();
      await rm(profile, { recursive: true, force: true });
    },
  };
}
