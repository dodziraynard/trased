import type { MetaFunction } from "react-router";
import { Link } from "react-router";
import SitePage, { Code, H2, P, pageMeta } from "~/components/site-page";
import { MCP_CLIENTS, MCP_URL } from "~/lib/plans";

const TITLE = "Browser MCP server for Claude Code, Cursor and any MCP client: Trased";
const DESCRIPTION =
	"Give your agent a real cloud browser over MCP. One address works in Claude Code, Claude Desktop, Cursor, VS Code and other MCP clients: open pages, read them, click, type and take screenshots.";

const TOOLS = [
	[
		"open",
		"Start a browser on a URL. Returns the page as text, with an id before each control. Give it a profile name to start signed in."
	],
	["look", "What is on screen now: headings, text and the controls you can act on."],
	["read", "The whole page as markdown, below the fold included."],
	["click", "A real mouse click on a control, by id. Refused with a reason if something covers it."],
	["hover", "Move the mouse over a control, to open a menu or show hidden actions."],
	["drag", "Drag a control onto another, for sortable lists and boards."],
	["type", "Replace a field's contents, optionally pressing Enter after."],
	["select", "Choose an option in a dropdown by the words it shows."],
	["upload", "Give a file field a file from a URL."],
	["press", "Enter, Tab or Escape."],
	["navigate", "Go to another URL in the same session, keeping its cookies."],
	["tab", "List the tabs a link or sign-in popup opened, or switch to one."],
	["screenshot", "A PNG of the screen, or of the whole page."],
	["close", "End the session. The browser and everything in it is destroyed."]
] as const;

export const meta: MetaFunction = () => pageMeta("/browser-mcp", TITLE, DESCRIPTION);

export default function BrowserMcp() {
	return (
		<SitePage
			eyebrow="Browser MCP"
			title="A browser your agent can use, in every MCP client."
			lead="Add one address and your agent can open a page in a real Chrome, read it, click through it, type into it and bring back what it finds."
		>
			<ul aria-label="Works with" className="mt-8 flex flex-wrap gap-2">
				{MCP_CLIENTS.map((c) => (
					<li key={c} className="border border-neutral-800 bg-neutral-950 px-3 py-1.5 text-sm">
						{c}
					</li>
				))}
				<li className="px-1 py-1.5 text-sm text-neutral-400">and any MCP client</li>
			</ul>
			<Code label="The address">{MCP_URL}</Code>
			<P>
				The first time a client connects, it opens a Trased page where you sign in with Google or an email link and press Allow. The tools
				appear straight after.{" "}
				<Link to="/pricing" className="underline">
					The free plan covers 100 browser minutes a month
				</Link>
				.
			</P>

			<H2 id="claude-code">Claude Code</H2>
			<Code label="Terminal">{`claude mcp add --transport http trased ${MCP_URL}`}</Code>

			<H2 id="claude">Claude Desktop and claude.ai</H2>
			<P>Open Settings, then Connectors, choose "Add custom connector" and paste the address.</P>

			<H2 id="cursor">Cursor</H2>
			<Code label="~/.cursor/mcp.json">{`{
  "mcpServers": {
    "trased": { "url": "${MCP_URL}" }
  }
}`}</Code>

			<H2 id="vscode">VS Code</H2>
			<Code label=".vscode/mcp.json">{`{
  "servers": {
    "trased": { "type": "http", "url": "${MCP_URL}" }
  }
}`}</Code>

			<H2 id="others">Codex, Windsurf, Gemini CLI, Zed, Hermes and others</H2>
			<P>
				Add a remote MCP server over HTTP with the address above; each client has a setting for it. For a client that only runs local
				commands, this bridge connects it:
			</P>
			<Code label="Command">{`npx mcp-remote ${MCP_URL}`}</Code>
			<P>A client that can't open a sign-in page can send an API key instead, as the header "Authorization: Bearer YOUR_API_KEY".</P>

			<H2 id="tools">What your agent can do</H2>
			<dl className="mt-6 max-w-[820px] divide-y divide-neutral-900 border-y border-neutral-900">
				{TOOLS.map(([name, what]) => (
					<div key={name} className="grid gap-1 py-4 sm:grid-cols-[140px_1fr] sm:gap-6">
						<dt className="font-mono text-sm">{name}</dt>
						<dd className="text-neutral-400">{what}</dd>
					</div>
				))}
			</dl>
			<P>
				The full guide, with examples and limits, is in the{" "}
				<a href="/docs/mcp" className="underline">
					Browser MCP docs
				</a>
				. Calling the browser from code? See the{" "}
				<a href="/docs/api" className="underline">
					API reference
				</a>
				.
			</P>
			<P>
				Cookie banners are accepted for the agent as pages load, passwords typed into a page never come back in what the agent reads, and
				private network addresses are refused.
			</P>
		</SitePage>
	);
}
