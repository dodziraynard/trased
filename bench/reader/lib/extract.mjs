// What a page contains, read from the page itself (not from any reader): the
// facts an agent should be able to read and the controls it should be able to
// target. Runs in the page. Items are spread evenly from top to bottom, so a
// reader that only ever sees the first screen covers only the top of the list.

/** Helpers made available to each page's `extract(h)`. Serialised into the page. */
export function helpers() {
  const words = (s, n) => s.replace(/\s+/g, ' ').trim().split(' ').slice(0, n).join(' ');
  const shown = (el) => {
    if (!(el instanceof Element)) return false;
    if (el.closest('[aria-hidden=true], [hidden]')) return false;
    const cs = getComputedStyle(el);
    if (cs.display === 'none' || cs.visibility === 'hidden' || Number(cs.opacity) === 0) return false;
    const r = el.getBoundingClientRect();
    return r.width > 2 && r.height > 2;
  };
  /** Every element under `root` matching `sel`, through open shadow roots, in document order. */
  const all = (sel, root = document) => {
    const out = [];
    const walk = (node) => {
      for (const el of node.querySelectorAll('*')) {
        if (el.matches(sel)) out.push(el);
        if (el.shadowRoot) walk(el.shadowRoot);
      }
    };
    walk(root);
    return out;
  };
  /** The accessible-ish name of a control: aria-label, else its text, else a title or image alt. */
  const nameOf = (el) => (el.getAttribute('aria-label') || el.innerText || el.value || el.getAttribute('title') || el.querySelector?.('img[alt]')?.alt || '').replace(/\s+/g, ' ').trim();
  /** A few words a nameless control can be told by: its title, an icon's title or alt, or where it goes. */
  const hintOf = (el) => {
    const t = el.getAttribute('title') || el.querySelector?.('[title]')?.getAttribute('title') || el.querySelector?.('svg title')?.textContent || el.querySelector?.('img[alt]')?.alt;
    if (t && t.trim()) return t.trim();
    const href = el.getAttribute('href');
    return href && !href.startsWith('#') && !href.startsWith('javascript') ? href : '';
  };
  /** Up to `n` items picked evenly through `list`. */
  const spread = (list, n) => (list.length <= n ? list : Array.from({ length: n }, (_, i) => list[Math.floor((i * list.length) / n)]));
  /** The first text node under `el` with at least `min` words, cut to `n` words. */
  const lead = (el, min = 4, n = 8) => {
    const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let t = w.nextNode(); t; t = w.nextNode()) {
      const s = t.nodeValue.replace(/\s+/g, ' ').trim();
      if (s.split(' ').length >= min && t.parentElement && shown(t.parentElement)) return words(s, n);
    }
    return null;
  };
  const top = (el) => el.getBoundingClientRect().top + scrollY;
  const root = () => document.querySelector('main, [role=main], #main, #content, article') || document.body;

  /** Headings, text and named controls of the main content, spread evenly. */
  const standard = ({ within = root(), facts = 30, controls = 30 } = {}) => {
    const heads = all('h1, h2, h3, h4, [role=heading]', within).filter(shown).map((h) => h.innerText.replace(/\s+/g, ' ').trim()).filter((s) => s && s.length <= 80);
    const texts = all('p, li, td, dd, blockquote, figcaption', within).filter(shown).map((el) => lead(el)).filter(Boolean);
    const named = all('a[href], button, [role=button], [role=link], [role=tab], input:not([type=hidden]), select, textarea, summary', within)
      .filter(shown)
      .map((el) => ({ el, name: nameOf(el) }));
    const seen = new Set();
    const ctl = [];
    for (const { el, name } of named) {
      const key = name ? 'n:' + name.toLowerCase() : 'h:' + hintOf(el);
      if (seen.has(key) || (!name && !hintOf(el))) continue;
      seen.add(key);
      ctl.push(name ? { name: words(name, 6), top: top(el) } : { hint: hintOf(el), top: top(el) });
    }
    const uniq = (xs) => [...new Set(xs)];
    return {
      facts: uniq([...spread(uniq(heads), Math.ceil(facts / 3)), ...spread(uniq(texts), facts - Math.ceil(facts / 3))]),
      controls: spread(ctl, controls).map(({ top: _, ...c }) => c),
    };
  };
  /** The lead of the first `sel` element after `el` in document order, outside `el`. */
  const after = (el, sel = 'p') => {
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT);
    w.currentNode = el;
    for (let n = w.nextNode(); n; n = w.nextNode()) if (n.matches(sel) && !el.contains(n) && lead(n)) return lead(n);
    return null;
  };
  /** Named links with at least `min` words, and where they sit: headlines, products, results. */
  const headlines = (min = 4, within = root()) =>
    all('a[href]', within)
      .filter(shown)
      .map((a) => ({ name: words(nameOf(a), 6), top: top(a) }))
      .filter((l) => l.name.split(' ').length >= min);
  return { words, shown, all, nameOf, hintOf, spread, lead, top, root, standard, headlines, after };
}
