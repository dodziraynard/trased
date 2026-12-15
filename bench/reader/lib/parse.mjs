// Reading each reader's output the way an agent would: which controls it can
// target (and by what ref), and what text it can read.

/** Lowercase, one kind of quote and dash, single spaces. */
export function norm(s) {
  return String(s)
    .toLowerCase()
    .replace(/[‘’‛′]/g, "'")
    .replace(/[“”″]/g, '"')
    .replace(/[‐-―−]/g, '-')
    .replace(/ /g, ' ')
    .replace(/\\"/g, '"')
    .replace(/\s+/g, ' ')
    .trim();
}

/** A line Playwright's diff of a snapshot marks as removed: `-   - button "Cart, empty" [ref=e32]`. */
const REMOVED = /^-\s+- /;

/**
 * Controls in one output, in reading order: `{ ref, role, name, context }`.
 * `context` is the control's line and, for the tree formats, the lines nested
 * under it (a link's URL, an icon's hint): what an agent sees about it.
 */
export function controls(format, text) {
  const lines = text.split('\n');
  const out = [];
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    let m;
    if (format === 'trased') {
      // Before December 2026: one control a line, `[123] role "name" value="…" checked`.
      m = line.match(/^\s*\[(\d+)\] (\S+)(?: "(.*?)")?(?=\s|$)(.*)$/);
      if (m && INTERACTIVE.has(m[2])) {
        out.push({ ref: m[1], role: m[2], name: m[3] ?? '', context: line });
        continue;
      }
      // Now: any number a line, `[12 Sign in]`, `[5 searchbox Search = "x"]`, `[7 checkbox Keep (checked)]`;
      // no role word for a link; a bare `[3]` is something clickable whose text follows it.
      for (const c of line.matchAll(/\[(\d+)(?: ([^\]]*))?\]/g)) {
        const inner = (c[2] ?? '').replace(/ → \S+$/, '').replace(/ = ".*"$/, '').replace(/ \((?:focused|disabled|expanded|checked|selected)(?:, \w+)*\)$/, '');
        const word = inner.split(' ')[0];
        const role = TRASED_ROLES.has(word) ? word : c[2] === undefined ? 'generic' : 'link';
        const name = TRASED_ROLES.has(word) ? inner.slice(word.length + 1) : c[2] === undefined ? line.slice(c.index + c[0].length).split('[')[0].trim() : inner;
        // What the agent reads about this control: its brackets (several controls can share a line).
        out.push({ ref: c[1], role, name, context: c[2] === undefined ? line.slice(c.index) : c[0], clickable: c[2] === undefined });
      }
      continue;
    }
    if (format === 'tree') {
      // Playwright and agent-browser: `- role "name" [ref=e12]` or `[level=1, ref=e12]`, children indented below.
      // In Playwright's diff of a snapshot an added line starts with `+`; a removed one is no longer on the page.
      if (REMOVED.test(line)) continue;
      m = line.match(/^\+?(\s*)- ([^\s:"]+)(?: "((?:[^"\\]|\\.)*)")?(.*)$/);
      const ref = m?.[4].match(/\[(?:[^\]]*[ ,])?ref=([\w-]+)/);
      if (m && ref) {
        const indent = m[1].length;
        const ctx = [line];
        for (let j = i + 1; j < lines.length && j < i + 8; j++) {
          if (REMOVED.test(lines[j])) continue;
          const ind = lines[j].match(/^\+?(\s*)/)[1].length;
          if (ind <= indent) break;
          ctx.push(lines[j]);
        }
        out.push({ ref: ref[1], role: m[2], name: (m[3] ?? '').replace(/\\"/g, '"'), context: ctx.join('\n') });
      }
      continue;
    }
    if (format === 'devtools') {
      // `uid=1_4 link "Hacker News" url="..."`
      m = line.match(/uid=(\S+) (\S+)(?: "((?:[^"\\]|\\.)*)")?(.*)$/);
      if (m) out.push({ ref: m[1], role: m[2], name: (m[3] ?? '').replace(/\\"/g, '"'), context: line });
    }
  }
  return out;
}

const TRASED_ROLES = new Set(['button', 'textbox', 'combobox', 'checkbox', 'radio', 'menuitem', 'tab', 'searchbox', 'switch', 'slider', 'option', 'menuitemcheckbox', 'menuitemradio', 'spinbutton', 'treeitem']);
const INTERACTIVE = new Set(['button', 'link', 'textbox', 'combobox', 'checkbox', 'radio', 'menuitem', 'tab', 'searchbox', 'switch', 'slider', 'option', 'listbox', 'menuitemcheckbox', 'menuitemradio', 'treeitem', 'spinbutton']);

// Spacing is compared loosely: pages put "Full report" and a headline in adjacent spans, and
// readers differ on whether a space comes between them.
const tight = (s) => norm(s).replace(/\s+/g, '');
function matches(want, got) {
  if (want instanceof RegExp) return want.test(got);
  return tight(got) === tight(want);
}
function contains(want, got) {
  if (want instanceof RegExp) return want.test(got);
  return tight(got).includes(tight(want));
}

/**
 * The control a target describes in an output. A target is `{ name, role?,
 * after?, hint? }`: `name` matched exactly, or with `loose` as a substring
 * too; `hint` against what the agent sees around a control (its URL, a
 * title), for controls without a usable name; `after` takes the first match
 * below the line where `after` appears, the way an agent reads "the comments
 * link of that story".
 */
export function findControl(format, text, target, { loose = false } = {}) {
  if (target.after) {
    const i = lineIndex(text, target.after);
    if (i < 0) return null;
    text = text.split('\n').slice(i + 1).join('\n');
  }
  // A tree reader gives a ref to anything clickable; one with the pointer cursor is a control too.
  let pool = controls(format, text).filter((c) => INTERACTIVE.has(c.role) || c.clickable || /cursor=pointer|\bclickable\b/.test(c.context.split('\n')[0]));
  if (target.role) {
    const roles = Array.isArray(target.role) ? target.role : [target.role];
    pool = pool.filter((c) => roles.includes(c.role));
  }
  const hints = target.hint === undefined ? [] : [].concat(target.hint);
  const hinted = (c) => hints.some((h) => contains(h, c.context));
  let found = [];
  if (target.name !== undefined) {
    // Playwright leaves a link's name out when the text inside it says it: read what is nested under it.
    const nested = (c) => plain(c.context.split('\n').filter((l) => !/^\s*- \/url:/.test(l)).join('\n'));
    found = pool.filter((c) => matches(target.name, c.name) || (!c.name && matches(target.name, nested(c))));
    if (!found.length && loose) found = pool.filter((c) => (c.name ? contains(target.name, c.name) : contains(target.name, plain(c.context))));
  }
  if (!found.length && hints.length) found = pool.filter(hinted);
  if (target.name === undefined && !hints.length) found = pool;
  return found[target.nth ?? 0] || null;
}

/** The first line of `text` where `needle` appears, ignoring case and spacing. */
function lineIndex(text, needle) {
  const lines = text.split('\n');
  return lines.findIndex((l) => (needle instanceof RegExp ? needle.test(l) : norm(l).includes(norm(needle))));
}

/**
 * The words of an output with the format taken out (roles, refs, brackets,
 * quotes) and lines run together, so text the page splits across nodes
 * ("<b>11</b> results") still reads as one phrase.
 */
export function plain(text) {
  return text
    .split('\n')
    .filter((l) => !REMOVED.test(l))
    .map((l) => {
      // A line that starts with a role word: a tree reader's, DevTools', or Trased's before December 2026.
      const tree = /^[-+]?\s*- /.test(l) || /uid=\S+/.test(l) || /^\s*(?:\[\d+\] )?[a-zA-Z]+ "/.test(l);
      // Trased's `[12 role name = "value" (state)]`: the name and value are what the agent reads.
      let x = l
        .replace(/\[(\d+)(?: ([^\]]*))?\]/g, (_, id, inner = '') => {
          const word = inner.split(' ')[0];
          return (TRASED_ROLES.has(word) ? inner.slice(word.length + 1) : inner).replace(/ = "(.*)"/, ' $1').replace(/ \((?:focused|disabled|expanded|checked|selected)(?:, \w+)*\)$/, '');
        })
        .replace(/uid=\S+\s*/, '');
      if (tree) x = x.replace(/^[-+]?\s*-?\s*/, '').replace(/^(?:[\w/]+)(?=[\s:"]|$):?/, '');
      return x
        .replace(/\[[^\]]*\]/g, '')
        .replace(/"((?:[^"\\]|\\.)*)"/g, '$1')
        .trim();
    })
    .filter(Boolean)
    .join(' ');
}

/** Whether `fact` (a string or RegExp) can be read in `text`. */
export function hasFact(text, fact) {
  text = text.split('\n').filter((l) => !REMOVED.test(l)).join('\n');
  if (fact instanceof RegExp) return fact.test(text) || fact.test(plain(text));
  const f = tight(fact);
  return tight(text).includes(f) || tight(plain(text)).includes(f);
}
