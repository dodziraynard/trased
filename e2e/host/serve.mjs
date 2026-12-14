// A stand-in for a chat app that shows MCP Apps, for the end-to-end suite.
// Two origins, as the spec requires: the host page (and a proxy to the MCP server that adds the connector's key),
// and the sandbox, served with the CSP built from what the resource declared.
// Settings come from the environment: API, KEY, HOST_PORT, SANDBOX_PORT.
import http from "node:http";
import { readFileSync, existsSync } from "node:fs";
import { join, extname } from "node:path";
const DIST = new URL("./dist/", import.meta.url).pathname;
const { API, KEY, HOST_PORT, SANDBOX_PORT } = process.env;
if (!API || !KEY || !HOST_PORT || !SANDBOX_PORT) { console.error("set API, KEY, HOST_PORT and SANDBOX_PORT"); process.exit(2); }
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const clean = (d) => (d ?? []).filter((x) => typeof x === "string" && !/[;\r\n'" ]/.test(x)).join(" ");
function cspHeader(csp) {
	const res = clean(csp?.resourceDomains), con = clean(csp?.connectDomains), fr = clean(csp?.frameDomains), base = clean(csp?.baseUriDomains);
	return [
		"default-src 'none'",
		`script-src 'self' 'unsafe-inline' ${res}`.trim(),
		`style-src 'self' 'unsafe-inline' ${res}`.trim(),
		`img-src 'self' data: blob: ${res}`.trim(),
		`font-src 'self' data: ${res}`.trim(),
		`media-src 'self' data: ${res}`.trim(),
		`connect-src 'self' ${con}`.trim(),
		`worker-src 'self' blob:`,
		fr ? `frame-src ${fr}` : "frame-src 'none'",
		"object-src 'none'",
		base ? `base-uri ${base}` : "base-uri 'self'"
	].join("; ");
}
const file = (res, name, headers = {}) => {
	const p = join(DIST, name);
	if (!existsSync(p)) { res.writeHead(404); res.end("no"); return; }
	res.writeHead(200, { "Content-Type": types[extname(p)] ?? "application/octet-stream", "Cache-Control": "no-store", ...headers });
	res.end(readFileSync(p));
};
http.createServer((req, res) => {
	const u = new URL(req.url, "http://x");
	if (u.pathname === "/mcp") {
		const chunks = [];
		req.on("data", (c) => chunks.push(c));
		req.on("end", async () => {
			const headers = { Authorization: "Bearer " + KEY };
			for (const h of ["content-type", "accept", "mcp-session-id", "mcp-protocol-version"]) if (req.headers[h]) headers[h] = req.headers[h];
			const r = await fetch(API + "/mcp", { method: req.method, headers, body: ["GET", "HEAD", "DELETE"].includes(req.method) ? undefined : Buffer.concat(chunks) });
			const out = { "Content-Type": r.headers.get("content-type") ?? "application/json" };
			for (const h of ["mcp-session-id", "allow", "www-authenticate"]) if (r.headers.get(h)) out[h] = r.headers.get(h);
			res.writeHead(r.status, out); res.end(Buffer.from(await r.arrayBuffer()));
		});
		return;
	}
	if (u.pathname === "/favicon.ico") { res.writeHead(204); res.end(); return; }
	if (u.pathname === "/sandbox.html") { res.writeHead(404); res.end("served on the other port"); return; }
	file(res, u.pathname === "/" ? "index.html" : u.pathname.slice(1));
}).listen(Number(HOST_PORT), "127.0.0.1");
http.createServer((req, res) => {
	const u = new URL(req.url, "http://x");
	if (u.pathname === "/" || u.pathname === "/sandbox.html") {
		let csp; try { csp = JSON.parse(u.searchParams.get("csp") ?? "null"); } catch {}
		return file(res, "sandbox.html", { "Content-Security-Policy": cspHeader(csp) });
	}
	if (u.pathname === "/favicon.ico") { res.writeHead(204); res.end(); return; }
	if (u.pathname.startsWith("/assets/")) return file(res, u.pathname.slice(1));
	res.writeHead(404); res.end("no");
}).listen(Number(SANDBOX_PORT), "127.0.0.1");
console.log(`host ${HOST_PORT}, sandbox ${SANDBOX_PORT}`);
