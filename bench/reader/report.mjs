// Tables from one run: `node report.mjs [results/runs/<stamp>]` (the latest run when left out).
// Writes report.md into the run's folder and prints it.

import { readdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const runsDir = join(here, 'results/runs');
const dir = process.argv[2] || join(runsDir, readdirSync(runsDir).sort().at(-1));
const run = JSON.parse(readFileSync(join(dir, 'run.json'), 'utf8'));
const pages = readdirSync(dir, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name).sort();
const readers = run.readers;
const runsOf = (page) => readdirSync(join(dir, page)).filter((d) => /^run-\d+$/.test(d)).sort((a, b) => a.slice(4) - b.slice(4));
/** Every run's result for one reader on one page. */
const results = (page, reader) =>
  runsOf(page)
    .map((r) => join(dir, page, r, reader + '.json'))
    .filter(existsSync)
    .map((f) => JSON.parse(readFileSync(f, 'utf8')));

const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length ? (s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2) : NaN;
};
const n = (x) => (Number.isFinite(x) ? Math.round(x).toLocaleString('en-GB') : '–');
const pct = (a, b) => (b ? Math.round((100 * a) / b) + '%' : '–');
const found = (xs) => xs.filter((x) => x.found).length;
/** A median with the lowest and highest beside it, when they differ. */
const spread = (xs) => {
  if (!xs.length) return '–';
  const lo = Math.min(...xs);
  const hi = Math.max(...xs);
  return lo === hi ? n(lo) : `${n(median(xs))} (${n(lo)}–${n(hi)})`;
};
/** A task counts as finished on a page when it finished in more than half of the runs. */
const finished = (xs) => xs.length > 0 && xs.filter((x) => x.task?.success).length * 2 > xs.length;
/** The median tokens of the runs that finished. */
const taskTokens = (xs) => median(xs.filter((x) => x.task?.success).map((x) => x.task.tokens));

const runCount = Math.max(...pages.map((p) => runsOf(p).length));
const out = [];
out.push(`# Reader benchmark: ${run.started}`, '');
const changed = (run.uncommitted ?? []).filter((l) => !l.startsWith('??'));
const untracked = (run.uncommitted ?? []).filter((l) => l.startsWith('??')).map((l) => l.slice(3));
out.push(`Chrome ${run.chrome.replace('Chrome/', '')}, tokens counted with ${run.tokenizer}. Trased built from ${run.commit?.slice(0, 7) ?? 'an unrecorded commit'}${changed.length ? ' with uncommitted changes' : ''}.${untracked.length ? ` Files present but not in the repository: ${untracked.join(', ')}.` : ''}`);
// Pages run again later, grouped by the run that replaced them.
const again = Object.groupBy(Object.entries(run.rerun ?? {}), ([, r]) => `${r.commit} ${r.started}`);
for (const group of Object.values(again)) {
  const names = group.map(([page]) => page);
  const r = group[0][1];
  const list = names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}` : names[0];
  out.push(`${list} ${names.length > 1 ? 'were' : 'was'} run again, every reader, on ${r.commit.slice(0, 7)} (${r.started}): ${r.why}`);
}
out.push(`${pages.length} pages, ${runCount} runs of each. In each run the readers go one at a time, and the first of them changes from run to run. A figure is the median of the runs, with the lowest and highest in brackets when they differ.`, '');

out.push('## First look and the whole page', '', 'First look: tokens to open the page and see it. Whole page: tokens to see all of it, scrolling where the reader can (for a reader that returns the whole page at once, the two are the same).', '');
out.push(`| Page | ${readers.join(' | ')} |`, `| --- | ${readers.map(() => '---').join(' | ')} |`);
for (const page of pages) {
  const cells = readers.map((r) => {
    const xs = results(page, r).map((x) => x.coverage).filter((c) => c && !c.error);
    return xs.length ? `${spread(xs.map((c) => c.firstLook))} / ${spread(xs.map((c) => c.tokens))}` : 'error';
  });
  out.push(`| ${page} | ${cells.join(' | ')} |`);
}
out.push('');

out.push('## Coverage', '', 'Facts and controls on the page that the reader showed without clicking, scrolling where it can, over all runs together.', '');
out.push(`| Page | ${readers.join(' | ')} |`, `| --- | ${readers.map(() => '---').join(' | ')} |`);
for (const page of pages) {
  const cells = readers.map((r) => {
    const xs = results(page, r).map((x) => x.coverage).filter((c) => c && !c.error);
    const facts = xs.flatMap((c) => c.facts || []);
    const ctls = xs.flatMap((c) => c.controls || []);
    return xs.length ? `${found(facts)}/${facts.length}f ${found(ctls)}/${ctls.length}c` : 'error';
  });
  out.push(`| ${page} | ${cells.join(' | ')} |`);
}
out.push('');

out.push('## Tasks', '', 'Runs finished, and the tokens of the runs that finished. A run that stopped shows the step it stopped at.', '');
out.push(`| Page | ${readers.join(' | ')} |`, `| --- | ${readers.map(() => '---').join(' | ')} |`);
for (const page of pages) {
  const cells = readers.map((r) => {
    const xs = results(page, r);
    if (!xs.length) return '–';
    const ok = xs.filter((x) => x.task?.success);
    const stops = xs.filter((x) => !x.task?.success).map((x) => {
      const at = (x.task?.steps || []).findIndex((s) => !s.ok);
      return at < 0 ? 'end' : String(at);
    });
    const tokens = ok.length ? ` · ${spread(ok.map((x) => x.task.tokens))}` : '';
    return `${ok.length}/${xs.length}${tokens}${stops.length ? ` · stopped at ${stops.join(', ')}` : ''}`;
  });
  out.push(`| ${page} | ${cells.join(' | ')} |`);
}
out.push('');

// Per reader.
out.push('## Per reader', '');
out.push('Medians over pages of each page\'s median. Later step: the tokens of each step after the first, over all runs.', '');
out.push('| Reader | Tools (tokens) | First look | Whole page | Later step | Facts | Controls | Tasks finished | Runs finished |', '| --- | --- | --- | --- | --- | --- | --- | --- | --- |');
for (const r of readers) {
  const per = pages.map((p) => results(p, r));
  const covs = per.map((xs) => xs.map((x) => x.coverage).filter((c) => c && !c.error));
  const firsts = covs.map((cs) => median(cs.map((c) => c.firstLook))).filter(Number.isFinite);
  const wholes = covs.map((cs) => median(cs.map((c) => c.tokens))).filter(Number.isFinite);
  const later = per.flat().flatMap((x) => {
    const steps = {};
    for (const c of x.task?.calls || []) if (c.step > 0) steps[c.step] = (steps[c.step] || 0) + c.tokens;
    return Object.values(steps);
  });
  const facts = covs.flat().flatMap((c) => c.facts || []);
  const ctls = covs.flat().flatMap((c) => c.controls || []);
  const all = per.flat();
  const def = run.definitions?.[r];
  out.push(
    `| ${r} | ${def ? `${def.tools} (${n(def.tokens)})` : '–'} | ${n(median(firsts))} | ${n(median(wholes))} | ${n(median(later))} | ${pct(found(facts), facts.length)} | ${pct(found(ctls), ctls.length)} | ${per.filter(finished).length}/${pages.length} | ${all.filter((x) => x.task?.success).length}/${all.length} |`,
  );
}
out.push('');

if (readers.includes('trased')) {
  // Trased answers an action on the same page with what changed, and a new page with its first screen.
  const steps = pages.flatMap((p) => results(p, 'trased')).flatMap((x) => {
    const per = {};
    for (const c of x.task?.calls || []) if (c.step > 0) (per[c.step] ??= []).push(c);
    return Object.values(per).map((cs) => ({ tokens: cs.reduce((s, c) => s + c.tokens, 0), fresh: cs.some((c) => /^url: /m.test(c.text || '')) }));
  });
  const same = steps.filter((x) => !x.fresh).map((x) => x.tokens);
  const fresh = steps.filter((x) => x.fresh).map((x) => x.tokens);
  out.push(`Trased's later steps: ${n(median(same))} tokens (median of ${same.length}) on the same page, ${n(median(fresh))} (median of ${fresh.length}) when the step opens a new page.`, '');

  out.push('## Trased against each reader, on the tasks both finished', '');
  out.push("Pages where both finished the task in most runs. Tokens: the sum over those pages of each page's median. Per page: the median of the pages' savings, with the lowest and highest.", '');
  out.push('| Reader | Pages | Its tokens | Trased | Fewer | Per page |', '| --- | --- | --- | --- | --- | --- |');
  for (const r of readers.filter((x) => x !== 'trased')) {
    const both = pages.filter((p) => finished(results(p, r)) && finished(results(p, 'trased')));
    const theirs = both.map((p) => taskTokens(results(p, r)));
    const ours = both.map((p) => taskTokens(results(p, 'trased')));
    const a = theirs.reduce((s, x) => s + x, 0);
    const t = ours.reduce((s, x) => s + x, 0);
    const saved = both.map((_, i) => Math.round(100 * (1 - ours[i] / theirs[i])));
    const per = saved.length ? `${median(saved)}% (${Math.min(...saved)}% to ${Math.max(...saved)}%)` : '–';
    out.push(`| ${r} | ${both.length} | ${n(a)} | ${n(t)} | ${a ? Math.round(100 * (1 - t / a)) + '%' : '–'} | ${per} |`);
  }
  out.push('');
  const behind = pages.filter((p) => !finished(results(p, 'trased')) && readers.some((r) => finished(results(p, r))));
  out.push(`Tasks another reader finished and Trased did not: ${behind.join(', ') || 'none'}.`, '');
}

const text = out.join('\n');
writeFileSync(join(dir, 'report.md'), text + '\n');
console.log(text);
