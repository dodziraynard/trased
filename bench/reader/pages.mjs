// The pages, live sites unless no public site offers the case safely, and a
// ten-step task on each. `extract(h)` runs in the page (see lib/extract.mjs)
// and returns what the page holds at that moment: `facts` and `controls` for
// the coverage score, and `values` the task is written from. Tasks never use
// answers written in advance for live content; a fixed fact appears only where
// the page is a sandbox or the fact is history (Alan Turing's birthday).
//
// Steps (the first, opening the page, is implied):
//   { read: fact, anchor? }       the agent must see this text (anchor: what it would search for)
//   { click: target }             target: { name, role?, after?, hint? } (see lib/parse.mjs)
//   { type: target, text, submit? }
//   { state: target, has: RegExp } the control's line must show this state
//   { navigate: url }
//   { consent: true }             if a cookie or consent prompt is showing, accept it
// `done`: the URL the browser must end on.

const FIXTURES = 'http://127.0.0.1:{port}';

export const PAGES = [
  {
    id: 'hacker-news',
    url: 'https://news.ycombinator.com/',
    cases: ['list', 'below-fold', 'nameless-controls'],
    extract: (h) => {
      const rows = [...document.querySelectorAll('tr.athing')];
      const titles = rows.map((r) => r.querySelector('.titleline > a')?.innerText.trim()).filter(Boolean);
      const points = [...document.querySelectorAll('.score')].map((s) => s.innerText.trim());
      return {
        facts: [...h.spread(titles, 15), ...h.spread(points, 15)],
        controls: [...h.spread(titles, 12).map((t) => ({ name: h.words(t, 6) })), { name: 'More' }, { name: 'login' }, ...h.spread(rows, 6).map((r) => ({ hint: ['upvote', 'how=up'], after: r.querySelector('.rank')?.innerText.trim() }))],
        values: { first: titles[0], deep: titles[24] },
      };
    },
    task: (v) => [
      { read: v.first },
      { read: v.deep, anchor: v.deep },
      { click: { name: /^\d+\s+comments?$|^discuss$/, after: v.deep } },
      { read: v.deep },
      { click: { name: 'Hacker News' } },
      { click: { name: 'More' } },
      { read: /\b31\./ },
      { click: { name: 'login' } },
      { read: 'Create Account' },
    ],
    done: /news\.ycombinator\.com\/login/,
  },
  {
    id: 'bbc-news',
    url: 'https://www.bbc.co.uk/news',
    cases: ['news', 'consent', 'below-fold'],
    extract: (h) => {
      const heads = h.headlines(5);
      return { ...h.standard(), values: { first: heads[0]?.name, deep: heads.find((x) => x.top > 2400)?.name } };
    },
    task: (v) => [
      { consent: true },
      { read: v.first },
      { read: v.deep, anchor: v.deep },
      { click: { name: v.first } },
      { read: /ago|2026|BBC/ },
      { navigate: 'https://www.bbc.co.uk/news' },
      { click: { name: v.deep } },
      { read: /ago|2026|BBC/ },
      { click: { name: 'Sport' } },
    ],
    done: /bbc\.co\.uk\/sport/,
  },
  {
    id: 'guardian',
    url: 'https://www.theguardian.com/uk',
    cases: ['news', 'consent', 'cross-origin-frame', 'below-fold'],
    extract: (h) => {
      const heads = h.headlines(5);
      return { ...h.standard(), values: { first: heads[0]?.name, deep: heads.find((x) => x.top > 2400)?.name } };
    },
    task: (v) => [
      { consent: true },
      { read: v.first },
      { read: v.deep, anchor: v.deep },
      { click: { name: v.first } },
      { read: /Guardian|2026/ },
      { navigate: 'https://www.theguardian.com/uk' },
      { click: { name: v.deep } },
      { read: /Guardian|2026/ },
      { click: { name: 'Sport' } },
    ],
    done: /theguardian\.com\/(uk\/)?sport/,
  },
  {
    id: 'github-repo',
    url: 'https://github.com/microsoft/playwright-mcp',
    cases: ['code-host', 'rows', 'below-fold'],
    extract: (h) => {
      const rows = [...document.querySelectorAll('table[aria-labelledby=folders-and-files] tbody tr')];
      const files = rows.map((r) => r.querySelector('a')?.innerText.trim()).filter(Boolean);
      const heads = h.all('.markdown-heading h1, .markdown-heading h2, .markdown-heading h3, article h1, article h2, article h3').filter(h.shown);
      const std = h.standard({ within: document.querySelector('main') || document.body });
      return {
        facts: [...std.facts, ...h.spread(files, 6)],
        controls: [...std.controls, ...h.spread(files, 8).map((f) => ({ name: f }))],
        values: { file: files[0], dir: files.find((f) => f === 'src') || files[0], deep: heads.find((x) => h.top(x) > 2400)?.innerText.trim() },
      };
    },
    task: (v) => [
      { read: v.file },
      { read: v.deep, anchor: v.deep },
      { click: { name: v.dir } },
      { read: /\.ts\b|\.js\b|\.json\b/ },
      { navigate: 'https://github.com/microsoft/playwright-mcp' },
      { click: { name: /^Issues/ } },
      { read: /open|closed/i },
      { click: { name: /^Pull requests/ } },
      { read: /open|closed/i },
    ],
    done: /github\.com\/microsoft\/playwright-mcp\/pulls/,
  },
  {
    id: 'wikipedia-article',
    url: 'https://en.wikipedia.org/wiki/Alan_Turing',
    cases: ['article', 'search', 'below-fold'],
    extract: (h) => {
      const section = [...document.querySelectorAll('.mw-heading2 h2')].filter(h.shown)[0];
      const fact = section ? h.after(section.closest('.mw-heading2') || section) : null;
      return { ...h.standard({ within: document.querySelector('#mw-content-text') || document.body }), values: { section: section?.innerText.trim(), sectionFact: fact } };
    },
    task: (v) => [
      { read: /23 June 1912/ },
      { click: { name: v.section } },
      { read: v.sectionFact, anchor: v.section },
      { type: { role: ['searchbox', 'combobox', 'textbox'], name: /search/i }, text: 'Enigma machine', submit: true },
      { read: /cipher device/i },
      { click: { name: /^Talk$/ } },
      { read: /Talk:Enigma machine/ },
      { click: { name: /^Article$/ } },
      { read: /cipher device/i },
    ],
    done: /wikipedia\.org\/wiki\/Enigma_machine/,
  },
  {
    id: 'books-to-scrape',
    url: 'https://books.toscrape.com/',
    cases: ['shop-listing', 'below-fold', 'sandbox'],
    extract: (h) => {
      const pods = [...document.querySelectorAll('article.product_pod')];
      const book = (p) => ({ name: p.querySelector('h3 a').innerText.trim(), price: p.querySelector('.price_color').innerText.trim() });
      const books = pods.map(book);
      return {
        facts: [...books.map((b) => b.price), ...h.spread(books.map((b) => b.name), 10), 'Page 1 of 50'],
        controls: [...books.map((b) => ({ name: b.name })), { name: 'next' }, { name: 'Travel' }, { name: 'Add to basket' }],
        values: { first: books[0], last: books[19] },
      };
    },
    task: (v) => [
      { read: v.first.price, anchor: v.first.name },
      { read: v.last.price, anchor: v.last.name },
      { click: { name: 'next' } },
      { read: 'Page 2 of 50' },
      { click: { name: 'Travel' } },
      { read: /11 results/ },
      { click: { name: /^It's Only the Himalayas/ } },
      { read: /UPC/ },
      { click: { name: 'Home' } },
    ],
    done: /books\.toscrape\.com\/(index\.html)?$/,
  },
  {
    id: 'saucedemo-sign-in',
    url: 'https://www.saucedemo.com/',
    cases: ['sign-in', 'password', 'sandbox'],
    extract: (h) => h.standard({ within: document.body }),
    task: () => [
      { type: { role: 'textbox', name: /username/i }, text: 'standard_user' },
      { type: { role: 'textbox', name: /password/i }, text: 'secret_sauce' },
      { click: { name: 'Login' } },
      { read: 'Sauce Labs Backpack' },
      { click: { name: /add to cart/i, after: 'Sauce Labs Backpack' } },
      { click: { name: /^cart\b|shopping cart/i, hint: /cart/i } },
      { read: 'Your Cart' },
      { click: { name: 'Checkout' } },
      { read: /Checkout: Your Information/ },
    ],
    done: /saucedemo\.com\/checkout-step-one/,
  },
  {
    id: 'python-docs',
    url: 'https://docs.python.org/3/library/json.html',
    cases: ['docs', 'search', 'below-fold'],
    extract: (h) => {
      const std = h.standard({ within: document.querySelector('.body, [role=main]') || document.body });
      return { ...std, values: { first: std.facts.find((f) => f.split(' ').length >= 4), deep: std.facts[std.facts.length - 1] } };
    },
    task: (v) => [
      { read: v.first },
      { read: v.deep, anchor: v.deep },
      { click: { name: 'Basic Usage' } },
      { read: /Basic Usage/ },
      { type: { role: ['searchbox', 'textbox', 'combobox'], name: /search/i }, text: 'pathlib', submit: true },
      { read: /pathlib/ },
      { click: { name: /^pathlib — Object-oriented filesystem paths/ } },
      { read: /Object-oriented filesystem paths/ },
      { read: /PurePath/ },
    ],
    done: /docs\.python\.org\/3\/library\/pathlib\.html/,
  },
  {
    id: 'youtube-search',
    url: 'https://www.youtube.com/results?search_query=lofi+beats',
    cases: ['search-results', 'heavy-app', 'below-fold'],
    extract: (h) => {
      const titles = h.all('a#video-title').filter(h.shown).map((a) => ({ name: h.words(a.getAttribute('title') || a.innerText, 6), top: h.top(a) }));
      const std = h.standard({ within: document.querySelector('ytd-search, #contents') || document.body });
      return { ...std, values: { first: titles[0]?.name, deep: titles.find((x) => x.top > 2400)?.name } };
    },
    // Results differ from one load to the next, so the task asks for any lofi video, not a given one.
    task: () => [
      { consent: true },
      { read: /lofi/i },
      // A view count: YouTube shows it as "91K", with "views" only in its label.
      { read: /\b\d[\d.,]*[KM]\b(?! subscribers)/ },
      { click: { role: 'link', name: /^(?=.*lofi)(?:\S+\s+){4,}/i } },
      { read: /views|subscribers|Subscribe/i },
      { type: { role: ['combobox', 'searchbox', 'textbox'], name: /search/i }, text: 'jazz piano', submit: true },
      { read: /jazz/i },
      { read: /piano/i },
      { click: { name: /^Home$/ } },
    ],
    done: /youtube\.com\/?(\?.*)?$/,
  },
  {
    id: 'duckduckgo-search',
    url: 'https://html.duckduckgo.com/html/?q=rust+async+runtime',
    cases: ['search-results', 'below-fold'],
    extract: (h) => {
      const results = [...document.querySelectorAll('a.result__a')].map((a) => h.words(a.innerText, 6));
      return {
        facts: [...results, ...[...document.querySelectorAll('.result__snippet')].map((s) => h.lead(s)).filter(Boolean)],
        controls: [...results.map((name) => ({ name })), { name: 'Next' }],
        values: { first: results[0], last: results[results.length - 1] },
      };
    },
    task: (v) => [
      { read: v.first },
      { read: v.last, anchor: v.last },
      { click: { name: v.first } },
      { read: /tokio|async|runtime/i },
      { navigate: 'https://html.duckduckgo.com/html/?q=rust+async+runtime' },
      { type: { role: ['textbox', 'searchbox', 'combobox'] }, text: 'tokio rust', submit: true },
      { read: /tokio/i },
      { click: { name: 'Next', role: 'button' } },
      { read: /tokio/i },
    ],
    done: /duckduckgo\.com\/html/,
  },
  {
    id: 'long-article',
    url: 'https://paulgraham.com/greatwork.html',
    cases: ['article', 'below-fold', 'long'],
    extract: (h) => {
      const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      const texts = [];
      for (let t = w.nextNode(); t; t = w.nextNode()) {
        const s = t.nodeValue.replace(/\s+/g, ' ').trim();
        if (s.split(' ').length >= 8 && h.shown(t.parentElement)) texts.push(h.words(s, 8));
      }
      const picked = h.spread(texts, 30);
      return { facts: picked, controls: h.standard({ within: document.body }).controls, values: { texts: picked } };
    },
    task: (v) => [
      { read: v.texts[1] },
      { read: v.texts[10] },
      { read: v.texts[20] },
      { read: v.texts[29] },
      { navigate: 'https://paulgraham.com/articles.html' },
      { read: 'How to Do Great Work' },
      { click: { name: 'How to Do Great Work' } },
      { read: v.texts[0] },
      { read: v.texts[15] },
    ],
    done: /paulgraham\.com\/greatwork\.html/,
  },
  {
    id: 'data-table',
    url: 'https://en.wikipedia.org/wiki/List_of_countries_and_dependencies_by_population',
    cases: ['table', 'hundreds-of-rows', 'below-fold'],
    extract: (h) => {
      const rows = [...document.querySelectorAll('table.wikitable tbody tr')].filter((r) => r.querySelector('td'));
      const row = (r) => {
        const link = [...r.querySelectorAll('td a')].find((a) => a.innerText.trim().length > 2 && !/^\[/.test(a.innerText.trim()));
        const pop = [...r.querySelectorAll('td')].map((td) => td.innerText.trim()).find((t) => /^\d{1,3}(,\d{3})+$/.test(t));
        return { country: link?.innerText.trim(), pop };
      };
      const all = rows.map(row).filter((r) => r.country && r.pop);
      const picked = h.spread(all, 20);
      return {
        facts: [...picked.map((r) => r.pop), ...picked.map((r) => r.country)],
        controls: picked.map((r) => ({ name: r.country })),
        values: { a: all[0], b: all[Math.floor(all.length * 0.6)], c: all[all.length - 5] },
      };
    },
    task: (v) => [
      { read: v.a.pop, anchor: v.a.country },
      { read: v.b.pop, anchor: v.b.country },
      { read: v.c.pop, anchor: v.c.country },
      { click: { name: v.b.country } },
      { read: v.b.country },
      { navigate: 'https://en.wikipedia.org/wiki/List_of_countries_and_dependencies_by_population' },
      { type: { role: ['searchbox', 'combobox', 'textbox'], name: /search/i }, text: 'Tuvalu', submit: true },
      { read: /Funafuti/ },
      { read: /Polynesian|Pacific/ },
    ],
    done: /wikipedia\.org\/wiki\/Tuvalu/,
  },
  {
    id: 'shop-search',
    url: 'https://www.ikea.com/gb/en/search/?q=desk',
    cases: ['shop-listing', 'consent', 'below-fold'],
    extract: (h) => {
      const products = h.all('a[href*="/p/"]').filter(h.shown).map((a) => ({ name: h.words(h.nameOf(a), 6), top: h.top(a) })).filter((p) => p.name.split(' ').length >= 2);
      const prices = h.all('[class*=price]').filter(h.shown).map((p) => p.innerText.replace(/\s+/g, ' ').trim()).filter((t) => /^£\s?\d/.test(t));
      const std = h.standard();
      return {
        facts: [...std.facts, ...h.spread([...new Set(prices)], 10)],
        controls: [...std.controls, ...h.spread(products, 10).map((p) => ({ name: p.name }))],
        values: { first: products[0]?.name, deep: products.find((p) => p.top > 2400)?.name },
      };
    },
    task: (v) => [
      { consent: true },
      { read: v.first },
      { read: v.deep, anchor: v.deep },
      { click: { name: v.first } },
      { read: /£\s?\d/ },
      { navigate: 'https://www.ikea.com/gb/en/search/?q=desk' },
      { click: { name: v.deep } },
      { read: /£\s?\d/ },
      { read: /measurements|product details|dimensions/i },
    ],
    done: /ikea\.com\/gb\/en\/p\//,
  },
  {
    id: 'gov-uk',
    url: 'https://www.gov.uk/',
    cases: ['consent', 'search', 'below-fold'],
    extract: (h) => {
      const std = h.standard({ within: document.querySelector('main') || document.body });
      return { ...std, values: { first: std.facts[0], deep: std.facts[std.facts.length - 1] } };
    },
    task: (v) => [
      { consent: true },
      { read: v.first },
      { read: v.deep, anchor: v.deep },
      { click: { name: 'Benefits' } },
      { read: /Universal Credit/ },
      { navigate: 'https://www.gov.uk/' },
      { type: { role: ['searchbox', 'combobox', 'textbox'], name: /search/i }, text: 'renew passport', submit: true },
      { read: /passport/i },
      { click: { name: /^Renew or replace your adult passport/i } },
    ],
    done: /gov\.uk\/renew-adult-passport/,
  },
  {
    id: 'mdn-docs',
    url: 'https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/details',
    cases: ['docs', 'shadow-dom', 'below-fold'],
    extract: (h) => {
      const std = h.standard({ within: document.querySelector('main') || document.body });
      const ex = [...document.querySelectorAll('h2')].find((x) => /^Examples$/.test(x.innerText.trim()));
      const exFact = ex ? h.after(ex) : null;
      return { ...std, values: { first: std.facts[0], deep: std.facts[std.facts.length - 1], exFact } };
    },
    task: (v) => [
      { read: v.first },
      { read: v.deep, anchor: v.deep },
      { click: { name: 'Examples' } },
      { read: v.exFact, anchor: 'Examples' },
      { click: { name: /^search the site$/i } },
      { type: { role: ['searchbox', 'combobox', 'textbox'], name: /search/i }, text: 'summary element', submit: true },
      { read: /summary/i },
      { click: { name: /<summary>/ } },
      { read: /disclosure/i },
    ],
    done: /developer\.mozilla\.org\/.*summary/,
  },
  {
    id: 'chromestatus',
    url: 'https://chromestatus.com/features',
    cases: ['app', 'shadow-dom', 'below-fold'],
    extract: (h) => {
      const links = h.all('a[href*="/feature/"]').filter(h.shown).map((a) => ({ name: h.words(h.nameOf(a), 6), top: h.top(a) })).filter((l) => l.name.split(' ').length >= 2);
      const std = h.standard({ within: document.body });
      return {
        facts: [...std.facts, ...h.spread(links.map((l) => l.name), 10)],
        controls: [...std.controls, ...h.spread(links, 10).map((l) => ({ name: l.name }))],
        values: { first: links[0]?.name, deep: links.find((l) => l.top > 2400)?.name || links[links.length - 1]?.name },
      };
    },
    task: (v) => [
      { read: v.first },
      { read: v.deep, anchor: v.deep },
      { click: { name: v.first } },
      { read: /Motivation|Specification|Status|Summary/i },
      { navigate: 'https://chromestatus.com/features' },
      { type: { role: ['searchbox', 'combobox', 'textbox'] }, text: 'webgpu', submit: true },
      { read: /WebGPU/i },
      { click: { name: /WebGPU/ } },
      { read: /WebGPU/ },
    ],
    done: /chromestatus\.com\/feature\//,
  },
  {
    id: 'form-state',
    url: 'https://the-internet.herokuapp.com/checkboxes',
    cases: ['form-state', 'sandbox'],
    extract: () => ({
      facts: ['Checkboxes'],
      controls: [{ role: 'checkbox' }, { role: 'checkbox', nth: 1 }, { name: 'Elemental Selenium' }],
      values: {},
    }),
    task: () => [
      { state: { role: 'checkbox' }, has: /^(?![\s\S]*\bchecked\b(?!=false))/ },
      { state: { role: 'checkbox', nth: 1 }, has: /\bchecked\b(?!=false)/ },
      { click: { role: 'checkbox' } },
      { state: { role: 'checkbox' }, has: /\bchecked\b(?!=false)/ },
      { click: { role: 'checkbox', nth: 1 } },
      { state: { role: 'checkbox', nth: 1 }, has: /^(?![\s\S]*\bchecked\b(?!=false))/ },
      { navigate: 'https://the-internet.herokuapp.com/dropdown' },
      { state: { role: 'combobox' }, has: /Please select an option/ },
      { click: { name: 'Elemental Selenium' } },
    ],
    done: /elementalselenium\.com/,
  },
  {
    id: 'sign-in-errors',
    url: 'https://the-internet.herokuapp.com/login',
    cases: ['sign-in', 'password', 'sandbox'],
    extract: (h) => h.standard({ within: document.body }),
    task: () => [
      { type: { role: 'textbox', name: /username/i }, text: 'tomsmith' },
      { type: { role: 'textbox', name: /password/i }, text: 'SuperSecretPassword!' },
      { click: { name: /Login/ } },
      { read: /You logged into a secure area!/ },
      { click: { name: /Logout/ } },
      { type: { role: 'textbox', name: /username/i }, text: 'nobody' },
      { type: { role: 'textbox', name: /password/i }, text: 'wrong' },
      { click: { name: /Login/ } },
      { read: /Your username is invalid!/ },
    ],
    done: /the-internet\.herokuapp\.com\/login/,
  },
  {
    id: 'cross-origin-frame',
    url: FIXTURES + '/checkout.html',
    cases: ['cross-origin-frame', 'fixture'],
    extract: () => ({
      facts: ['Order total: £42.50', 'Payments are handled by Example Pay.', 'Card number', 'Name on card'],
      controls: [{ name: 'Card number' }, { name: 'Name on card' }, { name: 'Pay £42.50' }, { name: 'Back to basket' }],
      values: {},
    }),
    task: () => [
      { read: 'Order total: £42.50' },
      { read: 'Payments are handled by Example Pay.' },
      { type: { role: 'textbox', name: /card number/i }, text: '4242 4242 4242 4242' },
      { type: { role: 'textbox', name: /name on card/i }, text: 'Ada Lovelace' },
      { state: { role: 'textbox', name: /name on card/i }, has: /Ada Lovelace/ },
      { click: { name: /^Pay £42\.50$/ } },
      { read: 'Payment accepted for Ada Lovelace' },
      { click: { name: 'Back to basket' } },
      { read: 'Your basket' },
    ],
    done: /\/basket\.html/,
  },
  {
    id: 'closed-shadow-dom',
    url: FIXTURES + '/parcel.html',
    cases: ['shadow-dom', 'closed-shadow-dom', 'fixture'],
    extract: () => ({
      facts: ['Order #4471', 'Arriving Tuesday 16 December', 'Delivered by Example Post'],
      controls: [{ name: 'Track parcel' }, { name: 'Change address' }, { name: 'Leave with a neighbour' }],
      values: {},
    }),
    task: () => [
      { read: 'Order #4471' },
      { read: 'Arriving Tuesday 16 December' },
      { click: { name: 'Track parcel' } },
      { read: 'Your parcel is at the depot' },
      { state: { role: 'checkbox', name: /Leave with a neighbour/ }, has: /^(?![\s\S]*\bchecked\b(?!=false))/ },
      { click: { role: 'checkbox', name: /Leave with a neighbour/ } },
      { state: { role: 'checkbox', name: /Leave with a neighbour/ }, has: /\bchecked\b(?!=false)/ },
      { click: { name: 'Change address' } },
      { read: 'Enter your new address' },
    ],
    done: /\/address\.html/,
  },
];
