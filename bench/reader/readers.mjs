// The readers under test, each behind one interface. Every method returns
// `{ text, error, view }`: the text the agent receives, whether the reader
// refused, and whether the text shows the page (so refs and facts can be read
// from it) rather than only confirming the action.

import { execFile } from 'node:child_process';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js';

const here = dirname(fileURLToPath(import.meta.url));
const bin = (name) => join(here, 'node_modules/.bin', name);
export const TRASED_READER = process.env.TRASED_READER || join(here, '../../target/release/trased-reader');
// Another build to compare against, such as the reader before a change: `trased-before`.
export const TRASED_BEFORE = process.env.TRASED_BEFORE || join(here, '../../target/baseline/trased-reader');
const TIMEOUT = 120_000;

async function mcp(command, args, cwd) {
  const client = new Client({ name: 'reader-bench', version: '1' });
  await client.connect(new StdioClientTransport({ command, args, cwd, stderr: 'ignore' }));
  const { tools } = await client.listTools();
  return {
    tools,
    has: (name) => tools.some((t) => t.name === name),
    async call(name, args) {
      try {
        const r = await client.callTool({ name, arguments: args }, undefined, { timeout: TIMEOUT });
        return { text: r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n'), error: !!r.isError };
      } catch (e) {
        return { text: String(e.message || e), error: true };
      }
    },
    close: () => client.close(),
  };
}

// `full`: the text shows everything the reader shows of the page now, so looking again would add nothing.
const view = (r) => ({ ...r, view: !r.error, full: true });
const ack = (r) => ({ ...r, view: false });
// Trased after an action: the whole screen (with its url: header) on a new page, else what changed,
// which adds to what the agent saw before.
const changes = (r) => (r.error || /^url: /m.test(r.text) ? view(r) : { ...r, view: true, full: false, diff: true });

/** Trased's reader, through its MCP tools (`trased-reader`, the same code as the hosted service). */
function trased(bin = TRASED_READER, id = 'trased') {
  let m, session;
  const args = (extra) => ({ session_id: session, ...extra });
  return {
    id,
    label: 'Trased',
    format: 'trased',
    async start(chrome) {
      m = await mcp(bin, ['--browser', chrome.http]);
    },
    get canScroll() {
      return m.has('scroll');
    },
    get canFind() {
      return m.has('find');
    },
    tools: () => m.tools,
    async open(url) {
      const r = await m.call('open', { url });
      session = r.text.match(/session_id: (\S+)/)?.[1];
      return view(r);
    },
    observe: async () => view(await m.call('look', args())),
    click: async (ref) => changes(await m.call('click', args({ id: Number(ref) }))),
    type: async (ref, text, submit) => changes(await m.call('type', args({ id: Number(ref), text, submit }))),
    press: async (key) => changes(await m.call('press', args({ key }))),
    navigate: async (url) => view(await m.call('navigate', args({ url }))),
    scroll: async (direction) => view(await m.call('scroll', args({ direction }))),
    find: async (text) => ({ ...view(await m.call('find', args({ text }))), full: false }),
    canRead: true,
    // The whole page as markdown, no ids: what Trased's guide says to use for reading.
    readAll: async () => ({ ...view(await m.call('read', args())), full: false }),
    async stop() {
      if (session) await m.call('close', args());
      await m.close();
    },
  };
}

/**
 * Playwright MCP. `default`: as installed, plus the CDP endpoint. `tuned`:
 * `--snapshot-mode none`, so actions return no snapshot, and the agent finds
 * controls with `browser_find` rather than reading the whole tree.
 */
function playwright(variant) {
  let m, cwd;
  const tuned = variant === 'tuned';
  return {
    id: tuned ? 'playwright-tuned' : 'playwright',
    label: tuned ? 'Playwright MCP (tuned)' : 'Playwright MCP',
    format: 'tree',
    canScroll: false,
    canFind: tuned,
    async start(chrome) {
      cwd = await mkdtemp(join(tmpdir(), 'reader-bench-pw-'));
      const flags = ['--cdp-endpoint', chrome.http, ...(tuned ? ['--snapshot-mode', 'none'] : [])];
      m = await mcp('node', [join(here, 'node_modules/@playwright/mcp/cli.js'), ...flags], cwd);
    },
    tools: () => m.tools,
    // A reply carries the tree only when it changed: as "Snapshot changes", the rest goes to a file.
    open: async (url) => partial(await m.call('browser_navigate', { url })),
    observe: async () => view(await m.call('browser_snapshot', {})),
    click: async (ref, name) => partial(await m.call('browser_click', { target: ref, element: name || ref })),
    type: async (ref, text, submit) => partial(await m.call('browser_type', { target: ref, element: ref, text, submit })),
    press: async (key) => partial(await m.call('browser_press_key', { key })),
    navigate: async (url) => partial(await m.call('browser_navigate', { url })),
    find: async (text) => ({ ...view(await m.call('browser_find', { text })), full: false }),
    async stop() {
      await m.close();
      await rm(cwd, { recursive: true, force: true });
    },
  };
}

/** A Playwright reply shows part of the page when it carries snapshot changes. */
function partial(r) {
  return { ...r, view: !r.error && /### Snapshot changes|```yaml/.test(r.text), full: false, diff: /### Snapshot changes/.test(r.text), url: r.text.match(/Page URL: (\S+)/)?.[1] };
}

/** agent-browser's CLI, the way its own skill tells agents to use it. `interactive`: `snapshot -i`; `full`: `snapshot`. */
function agentBrowser(variant) {
  let port, session;
  const run = promisify(execFile);
  const ab = async (...a) => {
    try {
      const r = await run(bin('agent-browser'), ['--session', session, '--cdp', String(port), ...a], { maxBuffer: 256 << 20, timeout: TIMEOUT });
      return { text: r.stdout.trimEnd(), error: false };
    } catch (e) {
      return { text: ((e.stdout || '') + (e.stderr || '')).trimEnd() || String(e.message), error: true };
    }
  };
  const snapshot = variant === 'interactive' ? ['snapshot', '-i'] : ['snapshot'];
  return {
    id: variant === 'interactive' ? 'agent-browser-i' : 'agent-browser',
    label: variant === 'interactive' ? 'agent-browser (snapshot -i)' : 'agent-browser (snapshot)',
    format: 'tree',
    canScroll: false,
    canFind: false,
    async start(chrome) {
      port = chrome.port;
      session = `bench_${process.pid}_${Math.random().toString(36).slice(2, 8)}`;
    },
    tools: () => null,
    open: async (url) => ack(await ab('open', url)),
    observe: async () => view(await ab(...snapshot)),
    click: async (ref) => ack(await ab('click', '@' + ref)),
    async type(ref, text, submit) {
      const r = await ab('fill', '@' + ref, text);
      if (!submit || r.error) return ack(r);
      const p = await ab('press', 'Enter');
      return ack({ text: r.text + '\n' + p.text, error: p.error });
    },
    press: async (key) => ack(await ab('press', key)),
    navigate: async (url) => ack(await ab('open', url)),
    // Its guide: "Use `read` for documentation and other text pages."
    canRead: true,
    readAll: async () => ({ ...view(await ab('read')), full: false }),
    async stop() {
      await ab('close');
    },
  };
}

/** Chrome DevTools MCP. */
function devtools() {
  let m;
  return {
    id: 'devtools',
    label: 'Chrome DevTools MCP',
    format: 'devtools',
    canScroll: false,
    canFind: false,
    async start(chrome) {
      m = await mcp(bin('chrome-devtools-mcp'), ['--browserUrl', chrome.http, '--no-usage-statistics']);
    },
    tools: () => m.tools,
    open: async (url) => ack(await m.call('navigate_page', { pageId: 1, type: 'url', url })),
    observe: async () => view(await m.call('take_snapshot', { pageId: 1 })),
    click: async (ref) => ack(await m.call('click', { pageId: 1, uid: ref })),
    async type(ref, text, submit) {
      const r = await m.call('fill', { pageId: 1, uid: ref, value: text });
      if (!submit || r.error) return ack(r);
      const p = await m.call('press_key', { pageId: 1, key: 'Enter' });
      return ack({ text: r.text + '\n' + p.text, error: p.error });
    },
    press: async (key) => ack(await m.call('press_key', { pageId: 1, key })),
    navigate: async (url) => ack(await m.call('navigate_page', { pageId: 1, type: 'url', url })),
    stop: () => m.close(),
  };
}

export const READERS = {
  trased: () => trased(),
  'trased-before': () => trased(TRASED_BEFORE, 'trased-before'),
  playwright: () => playwright('default'),
  'playwright-tuned': () => playwright('tuned'),
  'agent-browser-i': () => agentBrowser('interactive'),
  'agent-browser': () => agentBrowser('full'),
  devtools: () => devtools(),
};
