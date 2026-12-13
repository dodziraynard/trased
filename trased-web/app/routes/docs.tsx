import type { MetaFunction } from "react-router";
import { Link } from "react-router";
import SitePage, { Code, H2, P, pageMeta } from "~/components/site-page";

const TITLE = "API docs: capture pages and drive a cloud browser with Trased";
const DESCRIPTION =
	"Trased's REST API: turn any URL into markdown or a screenshot with one call, or open a browser session and read, click and type. With curl examples.";
const API = "https://api.trased.dev";

export const meta: MetaFunction = () => pageMeta("/docs", TITLE, DESCRIPTION);

export default function Docs() {
	return (
		<SitePage
			eyebrow="Docs"
			title="The Trased API"
			lead="One call to read or picture a page. A session when your agent needs to sign in, click and type. Every request carries your API key."
		>
			<nav aria-label="On this page" className="mt-8 flex flex-wrap gap-x-6 gap-y-2 text-sm">
				{[
					["#key", "API key"],
					["#capture", "Capture a page"],
					["#sessions", "Sessions"],
					["#look", "Look and act"],
					["#outputs", "Markdown, screenshots, snapshots"],
					["#errors", "Errors and limits"]
				].map(([href, label]) => (
					<a key={href} href={href} className="text-neutral-400 underline hover:text-white">
						{label}
					</a>
				))}
			</nav>

			<H2 id="key">API key</H2>
			<P>
				<Link to="/login" className="underline">
					Sign in
				</Link>{" "}
				and create a key in the dashboard. Send it on every request:
			</P>
			<Code>{`Authorization: Bearer YOUR_API_KEY`}</Code>
			<P>
				Using an agent? The same browser is available over MCP:{" "}
				<Link to="/browser-mcp" className="underline">
					set up the browser MCP
				</Link>
				.
			</P>

			<H2 id="capture">Capture a page</H2>
			<P>One call opens a browser on the URL, takes what you ask for, and destroys the browser. Ask for markdown, a screenshot, or both.</P>
			<Code label="Read a page as markdown">{`curl -X POST ${API}/v1/capture \\
  -H "Authorization: Bearer YOUR_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"url": "https://example.com", "markdown": true}'`}</Code>
			<Code label="Response">{`{
  "url": "https://example.com/",
  "title": "Example Domain",
  "status": 200,
  "markdown": "This domain is for use in documentation examples…",
  "truncated": false
}`}</Code>
			<Code label="A full-page screenshot at a phone's width">{`curl -X POST ${API}/v1/capture \\
  -H "Authorization: Bearer YOUR_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"url": "https://example.com", "screenshot": true, "full_page": true,
       "viewport": {"width": 390, "height": 844}, "delay_ms": 1000}'`}</Code>
			<P>
				The screenshot comes back as base64 PNG in "screenshot.data". Options: "viewport" (width and height), "full_page", "delay_ms" (wait
				after load, up to 10 seconds), "max_chars" (cut the markdown), and "block_ads" (on unless you set it to false).
			</P>

			<H2 id="sessions">Sessions</H2>
			<P>
				A session is one browser that stays open while you work in it, so sign-ins and cookies carry from one step to the next. It closes
				when you delete it, after 5 minutes without a call, or at 20 minutes.
			</P>
			<Code label="Open">{`curl -X POST ${API}/v1/sessions \\
  -H "Authorization: Bearer YOUR_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"url": "https://example.com"}'

{ "id": "lHOceqX1yR7D3NEB", "url": "https://example.com/", "title": "Example Domain", … }`}</Code>
			<Code label="Go to another page, then close">{`curl -X POST ${API}/v1/sessions/SESSION_ID/navigate \\
  -H "Authorization: Bearer YOUR_API_KEY" -H "Content-Type: application/json" \\
  -d '{"url": "https://example.org"}'

curl -X DELETE ${API}/v1/sessions/SESSION_ID -H "Authorization: Bearer YOUR_API_KEY"`}</Code>

			<H2 id="look">Look and act</H2>
			<P>"look" returns what is on screen as text. Every control an agent can use has an id in brackets; pass that id to "act".</P>
			<Code label="GET /v1/sessions/SESSION_ID/look">{`{
  "title": "Sign in",
  "controls": 3,
  "text": "  heading \\"Sign in\\"\\n[3] textbox \\"Email\\"\\n[4] textbox \\"Password\\"\\n[6] button \\"Sign in\\""
}`}</Code>
			<Code label="POST /v1/sessions/SESSION_ID/act">{`{"action": "type",  "id": 3, "text": "dana@acme.com"}
{"action": "click", "id": 6}
{"action": "press", "key": "Enter"}`}</Code>
			<P>
				An action the page refuses answers with "ok": false and the reason, such as a dialog covering the button. Ids change when the page
				changes, so use the ones from the latest look.
			</P>

			<H2 id="outputs">Markdown, screenshots, snapshots</H2>
			<Code>{`GET  /v1/sessions/SESSION_ID/markdown            the whole page as markdown
GET  /v1/sessions/SESSION_ID/screenshot          PNG of the screen
GET  /v1/sessions/SESSION_ID/screenshot?full_page=true
POST /v1/sessions/SESSION_ID/snapshots           DOM with styles, accessibility tree and a screenshot`}</Code>
			<P>
				What is typed into password and one-time-code fields is removed from look, markdown and snapshots before they leave the browser.
			</P>

			<H2 id="errors">Errors and limits</H2>
			<dl className="mt-6 max-w-[820px] divide-y divide-neutral-900 border-y border-neutral-900">
				{[
					["400", "The request can't be done as written: a URL that isn't http or https, or a private network address."],
					["401", "The API key is missing, wrong or revoked."],
					["402", "Your plan's limit: all its browsers are in use, or this month's browser time is used up. The message says which."],
					["404", "No such session. It may have closed after sitting idle."],
					["503", "No browser is free right now. Try again shortly."]
				].map(([code, what]) => (
					<div key={code} className="grid gap-1 py-4 sm:grid-cols-[80px_1fr] sm:gap-6">
						<dt className="font-mono text-sm">{code}</dt>
						<dd className="text-neutral-400">{what}</dd>
					</div>
				))}
			</dl>
			<P>
				Every error has an "error" field in plain words. Browser time and browsers at a time depend on your plan:{" "}
				<Link to="/pricing" className="underline">
					see pricing
				</Link>
				.
			</P>
		</SitePage>
	);
}
