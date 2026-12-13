// Tables from one run: `node report.mjs [results/runs/<stamp>]` (the latest run when left out).
// Writes report.md into the run's folder and prints it.

import { readdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const runs = join(here, 'results/runs');
const dir = process.argv[2] || join(runs, readdirSync(runs).sort().at(-1));
const run = JSON.parse(readFileSync(join(dir, 'run.json'), 'utf8'));
const pages = readdirSync(dir, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name).sort();
const readers = run.readers;
const result = (page, reader) => {
  const f = join(dir, page, reader + '.json');
  return existsSync(f) ? JSON.parse(readFileSync(f, 'utf8')) : null;
};

const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length ? (s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2) : NaN;
};
const n = (x) => (Number.isFinite(x) ? Math.round(x).toLocaleString('en-GB') : '–');
const pct = (a, b) => (b ? Math.round((100 * a) / b) + '%' : '–');
const share = (xs) => xs.filter((x) => x.found).length;

const out = [];
out.push(`# Reader benchmark: ${run.started}`, '', `Chrome ${run.chrome.replace('Chrome/', '')}, tokens counted with ${run.tokenizer}.`, '');

// Per page.
out.push('## Per page', '', 'First look: tokens to open the page and see it. Coverage: facts and controls the reader showed without clicking (scrolling where it can). Task: the ten steps (open, then nine), and the tokens they took.', '');
out.push(`| Page | ${readers.join(' | ')} |`, `| --- | ${readers.map(() => '---').join(' | ')} |`);
for (const page of pages) {
  const cells = readers.map((r) => {
    const x = result(page, r);
    if (!x) return '–';
    const c = x.coverage || {};
    const t = x.task || {};
    const failed = (t.steps || []).findIndex((s) => !s.ok);
    const task = t.success ? `✓ ${n(t.tokens)}` : `✗ at ${failed < 0 ? 'end' : failed} (${n(t.tokens)})`;
    return c.error ? 'error' : `${n(c.firstLook)} · ${share(c.facts || [])}/${(c.facts || []).length}f ${share(c.controls || [])}/${(c.controls || []).length}c · ${task}`;
  });
  out.push(`| ${page} | ${cells.join(' | ')} |`);
}
out.push('');

// Per reader.
const all = Object.fromEntries(readers.map((r) => [r, pages.map((p) => result(p, r)).filter(Boolean)]));
out.push('## Per reader', '');
out.push('Later step: the tokens of each step after the first that needed a call.', '');
out.push('| Reader | Tools (tokens) | Median first look | Median later step | Facts | Controls | Tasks finished |', '| --- | --- | --- | --- | --- | --- | --- |');
for (const r of readers) {
  const xs = all[r];
  const firsts = xs.map((x) => x.coverage?.firstLook).filter(Number.isFinite);
  const later = xs.flatMap((x) => {
    const per = {};
    for (const c of x.task?.calls || []) if (c.step > 0) per[c.step] = (per[c.step] || 0) + c.tokens;
    return Object.values(per);
  });
  const facts = xs.flatMap((x) => x.coverage?.facts || []);
  const ctls = xs.flatMap((x) => x.coverage?.controls || []);
  const done = xs.filter((x) => x.task?.success).length;
  const def = run.definitions?.[r];
  out.push(
    `| ${r} | ${def ? `${def.tools} (${n(def.tokens)})` : '–'} | ${n(median(firsts))} | ${n(median(later))} | ${pct(share(facts), facts.length)} | ${pct(share(ctls), ctls.length)} | ${done}/${pages.length} |`,
  );
}
out.push('');
if (readers.includes('trased')) {
  // Trased answers an action on the same page with what changed, and a new page with its first screen.
  const steps = all.trased.flatMap((x) => {
    const per = {};
    for (const c of x.task?.calls || []) if (c.step > 0) (per[c.step] ??= []).push(c);
    return Object.values(per).map((cs) => ({ tokens: cs.reduce((s, c) => s + c.tokens, 0), fresh: cs.some((c) => /^url: /m.test(c.text || '')) }));
  });
  const same = steps.filter((x) => !x.fresh).map((x) => x.tokens);
  const fresh = steps.filter((x) => x.fresh).map((x) => x.tokens);
  out.push(`Trased's later steps: ${n(median(same))} tokens (median of ${same.length}) on the same page, ${n(median(fresh))} (median of ${fresh.length}) when the step opens a new page.`, '');
}

// Against the targets: each reader on the tasks both it and Trased finished.
const tokens = (p, r) => result(p, r)?.task?.tokens || 0;
if (readers.includes('trased')) {
  out.push('## Trased against each reader, on the tasks both finished', '', '| Reader | Tasks | Its tokens | Trased | Fewer | Median per task |', '| --- | --- | --- | --- | --- | --- |');
  for (const r of readers.filter((x) => x !== 'trased')) {
    const both = pages.filter((p) => result(p, r)?.task?.success && result(p, 'trased')?.task?.success);
    const a = both.reduce((s, p) => s + tokens(p, r), 0);
    const t = both.reduce((s, p) => s + tokens(p, 'trased'), 0);
    const fewer = (x, y) => Math.round(100 * (1 - x / y)) + '%';
    const per = median(both.map((p) => 1 - tokens(p, 'trased') / tokens(p, r)));
    out.push(`| ${r} | ${both.length} | ${n(a)} | ${n(t)} | ${a ? fewer(t, a) : '–'} | ${both.length ? Math.round(100 * per) + '%' : '–'} |`);
  }
  out.push('');
  const behind = pages.filter((p) => !result(p, 'trased')?.task?.success && readers.some((r) => result(p, r)?.task?.success));
  out.push(`Tasks another reader finished and Trased did not: ${behind.join(', ') || 'none'}.`, '');
}

const text = out.join('\n');
writeFileSync(join(dir, 'report.md'), text + '\n');
console.log(text);
