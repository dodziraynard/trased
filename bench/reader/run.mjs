// Runs the benchmark: for each page, several runs of a reference capture (what
// the page holds, with its network traffic recorded), then every reader in turn
// on the same URL, each in its own fresh Chrome, then a second reference
// capture. The readers' order turns by one each run. Writes everything to
// results/runs/<time>/<page>/run-<n>/.
//
//   node run.mjs                       all pages, all readers, three runs
//   node run.mjs --pages hacker-news --readers trased,playwright --runs 1

import { execSync } from 'node:child_process';
import { mkdir, writeFile } from 'node:fs/promises';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { launch } from './lib/chrome.mjs';
import { helpers } from './lib/extract.mjs';
import { serveFixtures } from './lib/fixtures.mjs';
import { findControl, hasFact } from './lib/parse.mjs';
import { tokens, TOKENIZER } from './lib/tokens.mjs';
import { PAGES } from './pages.mjs';
import { READERS } from './readers.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const arg = (name) => {
  const i = process.argv.indexOf('--' + name);
  return i > 0 ? process.argv[i + 1] : undefined;
};
const MAX_SCROLLS = 40;
// Seeing the whole page scrolls to its end: far enough for the longest page here.
const MAX_PAGE_SCROLLS = 200;
const git = (args) => execSync(`git ${args}`, { cwd: here, encoding: 'utf8' }).trim();

/** The words an agent would type into a find for a name or a fact: the text, or each alternative of a pattern that is only words. */
const words = (x) => (typeof x === 'string' ? [x] : x instanceof RegExp && /^[\w ]+(\|[\w ]+)*$/.test(x.source) ? x.source.split('|') : []);
const CONSENT = /^(accept( all| additional| optional)?( cookies)?|accept the use of cookies( and other data for the purposes described)?|allow all( cookies)?|i agree|agree( and continue)?|yes,? i['’]m happy|accept (and|&) (continue|close)|got it|ok)\.?$/i;

/** Waits until the page stops adding elements: the count holds for half a second, or 6 s pass. */
async function settle(page) {
  let last = -1;
  let still = 0;
  for (let i = 0; i < 24 && still < 2; i++) {
    const n = await page.evaluate(() => document.getElementsByTagName('*').length).catch(() => -1);
    still = n === last ? still + 1 : 0;
    last = n;
    await page.waitForTimeout(250);
  }
}

/** What the page holds now, read in the page, with the traffic recorded to `har`. */
async function reference(url, extract, har) {
  const chrome = await launch();
  try {
    const browser = await chromium.connectOverCDP(chrome.http);
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, recordHar: { path: har, content: 'attach' } });
    const page = await context.newPage();
    await page.goto(url, { waitUntil: 'load', timeout: 45_000 }).catch(() => {});
    await settle(page);
    const truth = await page.evaluate(`(() => { const h = (${helpers})(); return (${extract})(h); })()`).catch((e) => ({ error: String(e) }));
    truth.url = page.url();
    truth.title = await page.title().catch(() => '');
    await context.close();
    await browser.close();
    return truth;
  } finally {
    await chrome.close();
  }
}

/** One reader on one page: every call, what it returned and what it cost. */
function transcript(reader) {
  const calls = [];
  return {
    calls,
    async call(step, tool, fn) {
      const started = Date.now();
      const r = await fn();
      calls.push({ step, tool, tokens: tokens(r.text), ms: Date.now() - started, error: !!r.error, view: !!r.view, text: r.text });
      return r;
    },
  };
}

/** The browser's tabs now, asked of Chrome itself: `{ url, title }` each. */
async function pagesOpen(chrome) {
  const list = await fetch(chrome.http + '/json/list').then((r) => r.json(), () => []);
  return list.filter((t) => t.type === 'page').map((t) => ({ url: t.url, title: t.title }));
}

/** Evaluates `expression` in the tab the reader works in, asked of Chrome itself. Null when there is none or it does not answer. */
async function inPage(chrome, expression) {
  const list = await fetch(chrome.http + '/json/list').then((r) => r.json(), () => []);
  const tab = list.find((t) => t.type === 'page' && /^https?:/.test(t.url));
  if (!tab) return null;
  const ws = new WebSocket(tab.webSocketDebuggerUrl);
  try {
    return await new Promise((ok) => {
      setTimeout(() => ok(null), 1000);
      ws.onerror = () => ok(null);
      ws.onopen = () => ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression, returnByValue: true } }));
      ws.onmessage = (m) => ok(JSON.parse(m.data).result?.result?.value ?? null);
    });
  } finally {
    ws.close();
  }
}

/**
 * Waits, up to 8 s, until that tab has loaded and stopped adding elements. Accepting a consent
 * prompt can reload the page after the reader has answered; an agent's next call comes seconds
 * later, the driver's at once. Returns the document's start time, to tell whether it was reloaded.
 */
async function pageSettled(chrome) {
  let last = null;
  let still = 0;
  for (const deadline = Date.now() + 8000; Date.now() < deadline && still < 2; ) {
    const n = await inPage(chrome, "document.readyState === 'complete' ? document.getElementsByTagName('*').length : null");
    still = n != null && n === last ? still + 1 : 0;
    last = n;
    await new Promise((r) => setTimeout(r, 250));
  }
  return inPage(chrome, 'performance.timeOrigin');
}

/** The URLs the browser's tabs are on now. */
async function tabs(chrome) {
  return (await pagesOpen(chrome)).map((t) => t.url);
}

/** First look and coverage: open the page, then everything the reader shows of it without clicking. */
async function coverage(make, url, truth) {
  const chrome = await launch();
  const reader = make();
  const t = transcript(reader);
  try {
    await reader.start(chrome);
    const opened = await t.call(0, 'open', () => reader.open(url));
    const views = [];
    if (opened.view && opened.full !== false) views.push(opened.text);
    else views.push((await t.call(0, 'observe', () => reader.observe())).text);
    const firstLook = t.calls.reduce((n, c) => n + c.tokens, 0);
    // What the browser was served, as Chrome reports it: a block page or an empty one shows here.
    const served = await pagesOpen(chrome);
    if (reader.canScroll) {
      for (let i = 0; i < MAX_PAGE_SCROLLS; i++) {
        const s = await t.call(1, 'scroll', () => reader.scroll('down'));
        if (s.error || s.text === views[views.length - 1] || /\bend of the page\b|nothing more below/i.test(s.text)) break;
        views.push(s.text);
      }
    }
    const all = views.join('\n');
    const facts = (truth.facts || []).map((f) => ({ fact: f, found: hasFact(all, f) }));
    // Shown, by its words: a control named with the start of a headline counts if the headline is there.
    const ctls = (truth.controls || []).map((c) => ({ control: c, found: views.some((v) => findControl(reader.format, v, c, { loose: true })) }));
    // `tokens`: everything the reader returned to show the whole page, scrolling where it can.
    return { firstLook, served, facts, controls: ctls, tokens: t.calls.reduce((n, c) => n + c.tokens, 0), calls: t.calls };
  } catch (e) {
    return { error: String(e.stack || e), calls: t.calls };
  } finally {
    await reader.stop().catch(() => {});
    await chrome.close();
  }
}

/** The ten-step task, driven the way an agent would: act on what it has seen, look again or scroll when the thing it needs is not there. */
async function task(make, page, url, steps) {
  const chrome = await launch();
  const reader = make();
  const t = transcript(reader);
  const outcome = { steps: [], success: false };
  // What the agent has seen of the page since it last changed, and whether that is the whole of what the reader shows.
  // A reply that tells only what changed, on the same page, adds to what was seen; anything else replaces it.
  let seen = [];
  let whole = false;
  let at = null;
  const saw = (r) => {
    const same = r.diff && (!r.url || !at || r.url === at);
    if (r.url) at = r.url;
    if (same) {
      seen.push(r.text);
      return;
    }
    seen = r.view ? [r.text] : [];
    whole = !!r.view && r.full !== false;
  };
  // `anchors`: the words to find it by, as an agent would type them.
  const search = async (i, test, anchors, reading) => {
    for (const text of [...seen].reverse()) if (test(text)) return text;
    for (const anchor of reader.canFind ? anchors : []) {
      const f = await t.call(i, 'find', () => reader.find(anchor));
      if (!f.error && test(f.text)) return f.text;
    }
    // Not in view: look (again, if the last look was already whole: the page may have been mid-change).
    for (let n = whole ? 1 : 2; n > 0; n--) {
      const o = await t.call(i, 'observe', () => reader.observe());
      saw(o);
      if (test(o.text)) return o.text;
    }
    if (reading && reader.canRead) {
      const r = await t.call(i, 'read', () => reader.readAll());
      if (!r.error && test(r.text)) return r.text;
    }
    if (reader.canScroll) {
      for (const direction of ['down', 'up']) {
        let last = seen[0];
        for (let n = 0; n < MAX_SCROLLS; n++) {
          const s = await t.call(i, 'scroll', () => reader.scroll(direction));
          if (s.error || s.text === last) break;
          saw(s);
          last = s.text;
          if (test(s.text)) return s.text;
          if (/\b(end|top) of the page\b|nothing more (below|above)/i.test(s.text)) break;
        }
      }
    }
    return null;
  };
  // A control named exactly as wanted, wherever the agent can get it to show: what it has seen, a
  // find, a look, a scroll. Only when none says it exactly, one whose name holds the words.
  const locate = async (i, target) => {
    let found = null;
    const viewed = [];
    await search(
      i,
      (text) => {
        viewed.push(text);
        return (found = findControl(reader.format, text, target));
      },
      target.after ? [target.after] : words(target.name),
    );
    for (const text of viewed.reverse()) found ??= findControl(reader.format, text, target, { loose: true });
    return found;
  };
  try {
    await reader.start(chrome);
    saw(await t.call(0, 'open', () => reader.open(url)));
    outcome.steps.push({ step: 'open', ok: true });
    for (const [n, step] of steps.entries()) {
      const i = n + 1;
      let ok = false;
      let note = '';
      if (step.read !== undefined) {
        // With no anchor, the words looked for are the fact itself: what an agent would type into a find.
        const anchors = step.anchor ? [step.anchor] : words(step.read);
        ok = step.read != null && !!(await search(i, (text) => hasFact(text, step.read), anchors, true));
      } else if (step.consent) {
        if (!whole && !seen.length) saw(await t.call(i, 'observe', () => reader.observe()));
        const prompt = seen.map((text) => findControl(reader.format, text, { name: CONSENT, role: ['button', 'link'] })).find(Boolean);
        if (prompt) {
          const before = await inPage(chrome, 'performance.timeOrigin');
          const r = await t.call(i, 'click', () => reader.click(prompt.ref, prompt.name));
          saw(r);
          ok = !r.error;
          note = 'accepted ' + prompt.name;
          // The page reloaded: what the agent saw of it is gone, and it looks again.
          if ((await pageSettled(chrome)) !== before) {
            seen = [];
            whole = false;
          }
        } else ok = true;
      } else if (step.click) {
        const c = await locate(i, step.click);
        if (c) {
          const r = await t.call(i, 'click', () => reader.click(c.ref, c.name));
          saw(r);
          ok = !r.error;
        } else note = 'not found';
      } else if (step.type) {
        const c = await locate(i, step.type);
        if (c) {
          const r = await t.call(i, 'type', () => reader.type(c.ref, step.text, !!step.submit));
          saw(r);
          ok = !r.error;
        } else note = 'not found';
      } else if (step.state) {
        const c = await locate(i, step.state);
        ok = !!c && step.has.test(c.context);
        if (!c) note = 'not found';
      } else if (step.navigate) {
        const r = await t.call(i, 'navigate', () => reader.navigate(step.navigate));
        saw(r);
        ok = !r.error;
      }
      outcome.steps.push({ step: Object.keys(step)[0], ok, note, tokens: t.calls.filter((c) => c.step === i).reduce((s, c) => s + c.tokens, 0) });
      if (!ok) break;
    }
    // A reader may answer a click before the page has moved: give the browser a few seconds to arrive.
    const allOk = outcome.steps.length === steps.length + 1 && outcome.steps.every((s) => s.ok);
    let urls = await tabs(chrome);
    for (let n = 0; allOk && n < 40 && !urls.some((u) => page.done.test(u)); n++) {
      await new Promise((r) => setTimeout(r, 200));
      urls = await tabs(chrome);
    }
    outcome.finalUrls = urls;
    outcome.success = allOk && urls.some((u) => page.done.test(u));
  } catch (e) {
    outcome.error = String(e.stack || e);
  } finally {
    await reader.stop().catch(() => {});
    await chrome.close();
  }
  outcome.tokens = t.calls.reduce((n, c) => n + c.tokens, 0);
  outcome.calls = t.calls;
  return outcome;
}

/** Facts and controls both captures agree on: what the page held for the whole run. */
function agreed(before, after) {
  const key = (x) => JSON.stringify(x);
  const inAfter = (list, xs) => new Set((xs || []).map(key));
  const facts = (before.facts || []).filter((f) => inAfter(null, after.facts).has(key(f)));
  const ctls = (before.controls || []).filter((c) => inAfter(null, after.controls).has(key(c)));
  return { facts, controls: ctls, values: before.values, stable: key(before.values) === key(after.values) };
}

async function main() {
  const pageIds = arg('pages')?.split(',');
  const readerIds = arg('readers')?.split(',') || Object.keys(READERS);
  const runs = Number(arg('runs') || 3);
  const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
  const out = join(here, 'results/runs', stamp);
  const recordings = join(here, 'results/recordings', stamp);
  await mkdir(out, { recursive: true });
  await mkdir(recordings, { recursive: true });
  const fixtures = await serveFixtures();

  // Each reader's tool definitions, measured once.
  const defs = {};
  for (const id of readerIds) {
    const chrome = await launch();
    const r = READERS[id]();
    await r.start(chrome);
    const tools = await r.tools();
    defs[id] = tools ? { tools: tools.length, tokens: tokens(JSON.stringify(tools)) } : null;
    await r.stop().catch(() => {});
    await chrome.close();
  }
  const chromeVersion = await launch().then(async (c) => {
    await c.close();
    return c.browser;
  });
  await writeFile(join(out, 'run.json'), JSON.stringify({ started: new Date().toISOString(), chrome: chromeVersion, tokenizer: TOKENIZER, readers: readerIds, runs, definitions: defs, commit: git('rev-parse HEAD'), uncommitted: git('status --porcelain -- ../../crates ../reader').split('\n').filter((l) => l && !/ \S*_\S*\.mjs$| \S*results\//.test(l)) }, null, 2));

  for (const page of PAGES.filter((p) => !pageIds || pageIds.includes(p.id))) {
    const url = page.url.replace('{port}', fixtures.port);
    for (let n = 1; n <= runs; n++) {
      const started = Date.now();
      const before = await reference(url, page.extract, join(recordings, `${page.id}-${n}-before.har.zip`));
      const truth0 = before;
      const steps = page.task(truth0.values || {});
      // One reader at a time, so none shares the site's attention with another; who goes first turns each run.
      const order = readerIds.map((_, i) => readerIds[(i + n - 1) % readerIds.length]);
      const results = [];
      for (const id of order) {
        const make = READERS[id];
        const cov = await coverage(make, url, truth0);
        const run = await task(make, page, url, steps);
        results.push([id, { coverage: cov, task: run }]);
      }
      const after = await reference(url, page.extract, join(recordings, `${page.id}-${n}-after.har.zip`));
      const truth = agreed(truth0, after);
      // Score coverage against what both captures agree on.
      for (const [, r] of results) {
        if (!r.coverage.facts) continue;
        const keep = new Set(truth.facts.map((f) => JSON.stringify(f)));
        const keepC = new Set(truth.controls.map((c) => JSON.stringify(c)));
        r.coverage.facts = r.coverage.facts.filter((f) => keep.has(JSON.stringify(f.fact)));
        r.coverage.controls = r.coverage.controls.filter((c) => keepC.has(JSON.stringify(c.control)));
      }
      const dir = join(out, page.id, `run-${n}`);
      await mkdir(dir, { recursive: true });
      await writeFile(join(dir, 'truth.json'), JSON.stringify({ url, order, before, after, agreed: truth, steps: steps.map((s) => JSON.parse(JSON.stringify(s, (k, v) => (v instanceof RegExp ? String(v) : v)))) }, null, 2));
      for (const [id, r] of results) await writeFile(join(dir, `${id}.json`), JSON.stringify(r, null, 2));
      const line = readerIds.map((id) => {
        const r = Object.fromEntries(results)[id];
        const c = r.coverage;
        const f = c.facts ? `${c.facts.filter((x) => x.found).length}/${c.facts.length}f ${c.controls.filter((x) => x.found).length}/${c.controls.length}c first=${c.firstLook} whole=${c.tokens}` : 'ERR';
        return `${id}: ${f} task=${r.task.success ? 'ok' : 'FAIL@' + (r.task.steps.length - 1)} ${r.task.tokens}t`;
      });
      console.log(`${page.id} run ${n} (${Math.round((Date.now() - started) / 1000)}s, values ${truth.stable ? 'stable' : 'CHANGED'})\n  ${line.join('\n  ')}`);
    }
  }
  await fixtures.close();
  console.log('results in', out);
}

await main();
