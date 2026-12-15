// Serves bench/reader/fixtures on a free local port. Pages are reached at
// http://127.0.0.1:<port> and embed frames from http://localhost:<port>: two
// different sites, so Chrome puts those frames in a process of their own, as
// it does a payment form or a consent dialog from another company.

import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { join, dirname, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = join(dirname(fileURLToPath(import.meta.url)), '../fixtures');

export async function serveFixtures() {
  const server = createServer(async (req, res) => {
    const path = normalize(new URL(req.url, 'http://x').pathname).replace(/^(\.\.[/\\])+/, '');
    try {
      const body = (await readFile(join(dir, path))).toString().replaceAll('{port}', String(server.address().port));
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(body);
    } catch {
      res.writeHead(404).end('not found');
    }
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  return { port: server.address().port, close: () => new Promise((r) => server.close(r)) };
}
