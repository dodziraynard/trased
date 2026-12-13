import { getJsAsset, renderApiReference } from "@scalar/server-side-rendering";
import mcp from "~/lib/docs-mcp.md?raw";
import { API, openapi } from "~/lib/openapi";
import { OG_IMAGE, SITE } from "~/lib/site";

const SCRIPT = "/docs/api/scalar.js";
// The API on this machine, which the docs send requests to while developing.
const LOCAL = "http://localhost:2020";

type Page = { url: string; title: string; description: string; content: object; guide?: boolean };

/** A guide written in markdown, as a document the reference renders: each section an entry in its sidebar. */
function guide(title: string, markdown: string) {
	const [intro, ...sections] = markdown.split(/^## /m);
	const tags = sections.map((section) => {
		const [name, ...body] = section.split("\n");
		return { name, description: body.join("\n").trim() };
	});
	return { openapi: "3.1.0", info: { title, version: "", description: intro.trim() }, tags, paths: {} };
}

const PAGES: Page[] = [
	{
		url: "/docs/api",
		title: "Trased API Reference",
		description:
			"Drive a cloud browser from your own code: turn a URL into markdown or a screenshot with one call, or open a session and look, click and type.",
		content: openapi
	},
	{
		url: "/docs/mcp",
		title: "Browser MCP for Claude Code, Cursor and any MCP client",
		description:
			"Connect Claude Code, Claude Desktop, Cursor, VS Code or any MCP client to Trased and give your agent a real cloud browser.",
		content: guide("Browser MCP", mcp),
		guide: true
	}
];

// Trased's bar above the reference, in the reference's own colours.
const link = (page: Page, to: string, label: string) => `<a href="${to}"${page.url === to ? ' aria-current="page"' : ""}>${label}</a>`;
const header = (page: Page) => `<header class="trased-bar">
	<a href="/" class="trased-brand" aria-label="Trased home"><img src="/favicon.svg" alt="" width="22" height="22" />trased <span>Docs</span></a>
	<nav>
		${link(page, "/docs/api", "API reference")}
		${link(page, "/docs/mcp", "Browser MCP")}
		<a href="/pricing">Pricing</a>
		<a href="/openapi.json">OpenAPI</a>
		<a href="/dashboard" class="trased-cta">Get an API key</a>
	</nav>
</header>`;

// The site is black and white, so the reference is too, whatever the reader's system theme.
const CSS = `:root { --scalar-custom-header-height: 56px; --scalar-font: "IBM Plex Sans", ui-sans-serif, system-ui, sans-serif; --scalar-font-code: "Geist Mono", ui-monospace, SFMono-Regular, Menlo, monospace; --scalar-radius: 4px; --scalar-radius-lg: 4px; --scalar-radius-xl: 6px; }
.dark-mode { --scalar-background-1: #000; --scalar-background-2: #0a0a0a; --scalar-background-3: #171717; --scalar-background-accent: #171717; --scalar-border-color: #262626; --scalar-color-1: #fff; --scalar-color-2: #a3a3a3; --scalar-color-3: #737373; --scalar-color-accent: #fff; --scalar-button-1: #fff; --scalar-button-1-color: #000; --scalar-button-1-hover: #e5e5e5; }
.dark-mode .t-doc__sidebar, .dark-mode .sidebar { --scalar-sidebar-background-1: #000; --scalar-sidebar-item-hover-background: #171717; --scalar-sidebar-item-active-background: #171717; --scalar-sidebar-border-color: #262626; --scalar-sidebar-color-1: #fff; --scalar-sidebar-color-2: #a3a3a3; --scalar-sidebar-color-active: #fff; --scalar-sidebar-search-background: #0a0a0a; --scalar-sidebar-search-border-color: #262626; }
body { background: #000; }
.trased-bar { position: sticky; top: 0; z-index: 10; height: 56px; display: flex; align-items: center; justify-content: space-between; padding: 0 20px; font: 14px var(--scalar-font); background: var(--scalar-background-1); border-bottom: 1px solid var(--scalar-border-color); }
.trased-bar a { color: var(--scalar-color-2); text-decoration: none; cursor: pointer; }
.trased-bar a:hover, .trased-bar a[aria-current] { color: var(--scalar-color-1); }
.trased-bar nav { display: flex; align-items: center; gap: 24px; }
.trased-bar .trased-brand { display: flex; align-items: center; gap: 8px; font-size: 17px; font-weight: 600; letter-spacing: -0.2px; color: var(--scalar-color-1); }
.trased-bar .trased-brand span { font-size: 14px; font-weight: 400; color: var(--scalar-color-3); }
.trased-bar .trased-cta { padding: 6px 12px; border-radius: 4px; font-size: 13px; font-weight: 500; white-space: nowrap; background: var(--scalar-color-1); color: var(--scalar-background-1); }
.trased-bar .trased-cta:hover { color: var(--scalar-background-1); opacity: 0.9; }
@media (max-width: 720px) { .trased-bar nav a:not(.trased-cta) { display: none; } }`;
// A guide has no API to describe: no version badge, and nothing beside its text.
const GUIDE_CSS = `.introduction-section .badge, .section-columns > .section-column:nth-child(2) { display: none; }
.section-columns > .section-column { max-width: 760px; }
.scalar-app .markdown table { width: 100%; }
.scalar-app .markdown th:first-child { width: 140px; }
.scalar-app .markdown td:first-child code { white-space: nowrap; }`;

const FONTS = `<link rel="preconnect" href="https://fonts.googleapis.com" />
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin="anonymous" />
<link href="https://fonts.googleapis.com/css2?family=IBM+Plex+Sans:wght@400;500;600&family=Geist+Mono:wght@400;500&display=swap" rel="stylesheet" />`;

const attribute = (value: string) => value.replace(/&/g, "&amp;").replace(/"/g, "&quot;");
/** The link-preview tags and canonical every page of the site carries. */
const preview = (page: Page) => {
	const url = `${SITE}${page.url}`;
	const title = `${page.title} | Trased`;
	const tags: [string, string, string][] = [
		["property", "og:site_name", "Trased"],
		["property", "og:type", "website"],
		["property", "og:url", url],
		["property", "og:title", title],
		["property", "og:description", page.description],
		["property", "og:image", OG_IMAGE],
		["name", "twitter:card", "summary_large_image"],
		["name", "twitter:title", title],
		["name", "twitter:description", page.description],
		["name", "twitter:image", OG_IMAGE]
	];
	return [
		`<link rel="canonical" href="${url}" />`,
		`<meta name="theme-color" content="#000000" />`,
		...tags.map(([key, name, content]) => `<meta ${key}="${name}" content="${attribute(content)}" />`)
	].join("\n");
};

/** A docs page, rendered whole from its document, or the script that brings the pages to life. */
export async function loader({ request }: { request: Request }) {
	const { pathname } = new URL(request.url);
	if (pathname === SCRIPT) {
		return new Response(getJsAsset(), { headers: { "Content-Type": "text/javascript; charset=utf-8" } });
	}
	const page = PAGES.find((p) => pathname === `${p.url}/index.html`);
	if (!page) throw new Response("Not found", { status: 404 });
	const html = await renderApiReference({
		pageTitle: `${page.title} | Trased`,
		cdn: SCRIPT,
		config: {
			content: import.meta.env.DEV ? JSON.parse(JSON.stringify(page.content).replaceAll(API, LOCAL)) : page.content,
			favicon: "/favicon.svg",
			metaData: { description: page.description },
			customCss: page.guide ? CSS + GUIDE_CSS : CSS,
			withDefaultFonts: false,
			forceDarkModeState: "dark",
			hideDarkModeToggle: true,
			defaultHttpClient: { targetKey: "shell", clientKey: "curl" },
			// Every section is on the page as it loads, for readers and for search.
			defaultOpenAllTags: true,
			...(page.guide && { documentDownloadType: "none", hideModels: true }),
			// Nothing here calls out to Scalar: no usage pings, no hosted assistant, no API client of theirs.
			telemetry: false,
			agent: { disabled: true },
			hideClientButton: true,
			showDeveloperTools: "never"
		}
	});
	const whole = html.replace("</head>", `${preview(page)}\n${FONTS}</head>`).replace('<div id="app">', `${header(page)}<div id="app">`);
	return new Response(whole, { headers: { "Content-Type": "text/html; charset=utf-8" } });
}
