// The pages written for one search each. A page answers its query in the first lines,
// shows the call that does it, and ends with the questions people ask next.
// Every claim here is something the API does today: see app/lib/openapi.ts.

import { API } from "./openapi";

export interface LandingSection {
	heading: string;
	body?: string[];
	bullets?: string[];
	steps?: { title: string; body: string }[];
	code?: { label?: string; text: string };
	table?: { columns: string[]; rows: string[][]; note?: string };
}

export interface LandingPage {
	path: string;
	/** Breadcrumb label and the link text used elsewhere on the site. */
	name: string;
	title: string;
	description: string;
	eyebrow: string;
	h1: string;
	/** Answers the query in the first lines of the page. */
	answer: string;
	sections: LandingSection[];
	faq: { q: string; a: string }[];
	related: string[];
	updated: string;
}

const UPDATED = "2026-12-13";
const MCP = `${API}/mcp`;

const PRICE_FAQ = {
	q: "What does it cost?",
	a: "Free includes 100 browser minutes a month with no card. Starter is $19 a month for 100 browser hours and Pro is $79 for 500. You pay for the time a browser is open, counted to the second."
};
const LOGIN_FAQ = {
	q: "Can it get through a sign-in?",
	a: "Yes. Open a session, and your agent types into the sign-in form and clicks through it like a person. The session keeps its cookies until it closes, so every later step is signed in. What is typed into password and one-time-code fields never comes back in what the agent reads."
};

const CURL_MARKDOWN = `curl ${API}/v1/capture \\
  -H "Authorization: Bearer $TRASED_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"url": "https://example.com", "markdown": true}'`;

const CURL_SCREENSHOT = `curl ${API}/v1/capture \\
  -H "Authorization: Bearer $TRASED_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"url": "https://example.com", "screenshot": true, "full_page": true}' \\
  | jq -r .screenshot.data | base64 -d > page.png`;

export const landingPages: LandingPage[] = [
	{
		path: "/cloud-browser-for-ai-agents",
		name: "Cloud browser for AI agents",
		title: "Cloud browser for AI agents: a real Chrome over an API | Trased",
		description:
			"Give your AI agent a real Chrome in the cloud. Open a page, read it as text with numbered controls, click, type, and take screenshots or markdown. Free to start.",
		eyebrow: "Cloud browser",
		h1: "A cloud browser built for AI agents.",
		answer:
			"Trased runs a real Chrome for your agent and gives it the page as short text with a number on every control. The agent reads, picks a number, and clicks or types. One API call opens the browser, and it is destroyed when the agent is done.",
		sections: [
			{
				heading: "How an agent uses it",
				steps: [
					{ title: "Open a session", body: "POST a URL to /v1/sessions. A new Chrome loads the page and you get a session id back." },
					{
						title: "Look",
						body: "GET /look returns what is on screen in reading order: headings, text, and each control with an id in brackets."
					},
					{
						title: "Act",
						body: "POST /act with an id to click it or type into it. Trased uses a real mouse click and tells the agent if something is covering the control."
					},
					{
						title: "Take what you need",
						body: "Read the whole page as markdown, take a screenshot, or snapshot the DOM. Then close the session."
					}
				]
			},
			{
				heading: "What the agent reads",
				body: ["A page comes back as text an agent can act on. A sign-in form looks like this:"],
				code: {
					label: "GET /v1/sessions/{id}/look",
					text: `  heading "Sign in"\n[3] textbox "Email"\n[4] textbox "Password"\n[6] button "Sign in"`
				}
			},
			{
				heading: "Handled for your agent",
				bullets: [
					"Cookie banners are accepted as pages load, in the page and in its frames.",
					"Alert and confirm boxes are accepted, and the agent is told.",
					"Typed passwords and one-time codes are removed from everything the agent reads.",
					"Ads and trackers can be blocked so pages load faster and read cleaner.",
					"Private network addresses are refused, so an agent can't be steered at your internal systems."
				]
			},
			{
				heading: "Two ways in",
				table: {
					columns: ["", "REST API", "MCP server"],
					rows: [
						["For", "Your own code and agent frameworks", "Claude Code, Cursor, Claude Desktop and other MCP clients"],
						["Start with", "An API key in a header", `One address: ${MCP}`],
						["Reference", "/docs/api", "/docs/mcp"]
					]
				}
			}
		],
		faq: [
			{
				q: "Is it a real browser?",
				a: "Yes. Each session is its own Chrome, a pinned Chrome for Testing build, running with Chrome's sandbox on. Pages see a normal browser and run their JavaScript as usual."
			},
			LOGIN_FAQ,
			{
				q: "How long can a session stay open?",
				a: "Up to 20 minutes. A session with no calls for 5 minutes is closed, and browser time stops counting when it closes."
			},
			PRICE_FAQ
		],
		related: ["/browser-mcp", "/url-to-markdown-api", "/browserbase-alternative"],
		updated: UPDATED
	},
	{
		path: "/playwright-mcp-alternative",
		name: "Playwright MCP alternative",
		title: "Playwright MCP alternative: a hosted browser MCP at one URL | Trased",
		description:
			"A hosted alternative to Playwright MCP. Nothing to install or keep running: add one URL and your agent has a cloud browser, from Claude Code, Cursor, or Claude on the web.",
		eyebrow: "Browser MCP",
		h1: "A hosted alternative to Playwright MCP.",
		answer:
			"Playwright MCP runs a browser on your own machine, started with npx. Trased is a browser MCP server at a URL: add the address to your client and the browser runs in the cloud, so it works where there is no machine to run one, such as Claude on the web, scheduled agents and CI.",
		sections: [
			{
				heading: "Add it in one line",
				code: { label: "Claude Code", text: `claude mcp add --transport http trased ${MCP}` },
				body: [
					"Other clients take the same address as a remote MCP server. The first connection opens a Trased page where you paste an API key once."
				]
			},
			{
				heading: "Side by side",
				table: {
					columns: ["", "Playwright MCP", "Trased"],
					rows: [
						["Where the browser runs", "Your machine", "Trased's cloud"],
						["Setup", "Node.js, npx and a browser download", "One URL"],
						["Works from Claude on the web or a phone", "No, it needs a local process", "Yes"],
						["Tools", "25+ across several capability groups", "9: open, look, read, click, type, press, navigate, screenshot, close"],
						["Cookie banners", "The agent clicks them away", "Accepted for the agent"],
						["Price", "Free and open source", "Free for 100 minutes a month, then from $19"]
					],
					note: "Playwright MCP details from its documentation, December 2026."
				}
			},
			{
				heading: "When Playwright MCP is the better fit",
				body: [
					"If your agent runs on your laptop and needs your local dev server, your own Chrome profile, or browsers other than Chrome, a local server is the direct route. Trased is for agents that need a browser they can reach over the network."
				]
			},
			{
				heading: "What your agent gets",
				bullets: [
					"The page as short text, with an id on each control it can use.",
					"The whole page as markdown when it wants to read.",
					"Real mouse clicks, with a reason when something covers the target.",
					"Screenshots of the screen or the full page.",
					"A new browser for every session, destroyed when it closes."
				]
			}
		],
		faq: [
			{
				q: "Do I need to install anything?",
				a: `No. Add ${MCP} to your MCP client. A client that only runs local commands can connect through "npx mcp-remote" with the same address.`
			},
			{
				q: "Can it open my localhost?",
				a: "No. The browser runs in Trased's cloud and private addresses are refused. To test a local app, expose it at a public URL or use a staging site."
			},
			LOGIN_FAQ,
			PRICE_FAQ
		],
		related: ["/browser-mcp", "/cloud-browser-for-ai-agents", "/browserbase-alternative"],
		updated: UPDATED
	},
	{
		path: "/browserbase-alternative",
		name: "Browserbase alternative",
		title: "Browserbase alternative for AI agents: pricing and API compared | Trased",
		description:
			"Trased is a simpler Browserbase alternative for AI agents: a cloud Chrome your agent reads as text and drives by id, with a built-in MCP server. 100 hours for $19.",
		eyebrow: "Compare",
		h1: "A Browserbase alternative your agent can use without a framework.",
		answer:
			"Browserbase gives you a remote Chrome to drive with Playwright, Puppeteer or Stagehand. Trased gives your agent the page itself, as text with a number on every control, and takes clicks and typing by number. There is no automation library to write against, and the same browser is an MCP server.",
		sections: [
			{
				heading: "Plans compared",
				table: {
					columns: ["", "Browserbase", "Trased"],
					rows: [
						["Free", "1 browser hour", "100 browser minutes a month"],
						["First paid plan", "$20 a month, 100 hours", "$19 a month, 100 hours"],
						["Next plan", "$99 a month, 500 hours", "$79 a month, 500 hours"],
						["Browsers at once", "3 free, 25 and 100 on paid plans", "1 free, 2 and 5 on paid plans"],
						["How you drive it", "Playwright, Puppeteer or Stagehand", "REST calls by control id, or MCP tools at one URL"]
					],
					note: "Browserbase figures from browserbase.com/pricing, December 2026."
				}
			},
			{
				heading: "The difference in practice",
				body: [
					"With a remote Chrome you connect a library, find elements with selectors, and decide what to send the model. With Trased the agent asks what is on screen and gets a few hundred bytes it can act on:"
				],
				code: {
					label: "GET /v1/sessions/{id}/look",
					text: `  heading "Reports"\n[24] button "Export CSV"\n  row "Churn by plan"\n[96] button "Delete"`
				}
			},
			{
				heading: "When Browserbase is the better fit",
				body: [
					"Browserbase suits teams with existing Playwright or Puppeteer code, large parallel runs, or a need for its proxy network and session recordings. Trased suits an agent that needs to read and operate pages with as little code and as few tokens as possible."
				]
			},
			{
				heading: "Also one call",
				body: ["For a page you only want to read or picture, skip the session:"],
				code: { label: "Read a page as markdown", text: CURL_MARKDOWN }
			}
		],
		faq: [
			{
				q: "Can I use Playwright or Puppeteer with Trased?",
				a: "No. Trased is driven through its own API and MCP tools: look, click, type, press, navigate. That is what keeps an agent's instructions short."
			},
			{
				q: "Does Trased have an MCP server?",
				a: `Yes, at ${MCP}. It works in Claude Code, Claude Desktop, Cursor, VS Code and other MCP clients, with the same key as the API.`
			},
			LOGIN_FAQ,
			PRICE_FAQ
		],
		related: ["/cloud-browser-for-ai-agents", "/playwright-mcp-alternative", "/pricing"],
		updated: UPDATED
	},
	{
		path: "/url-to-markdown-api",
		name: "URL to markdown API",
		title: "URL to markdown API: turn any web page into markdown for LLMs | Trased",
		description:
			"Turn any URL into clean markdown with one API call. Trased loads the page in a real Chrome, runs its JavaScript, accepts the cookie banner, and returns headings, text, links and tables.",
		eyebrow: "API",
		h1: "Turn any URL into markdown, with one call.",
		answer:
			"POST a URL to /v1/capture with markdown set to true. Trased opens the page in a real Chrome, lets its JavaScript run, accepts the cookie banner, and returns the whole page as markdown: headings, paragraphs, links, lists and tables.",
		sections: [
			{ heading: "The call", code: { label: "Request", text: CURL_MARKDOWN } },
			{
				heading: "The answer",
				code: {
					label: "Response",
					text: `{\n  "url": "https://example.com/",\n  "title": "Example Domain",\n  "status": 200,\n  "markdown": "# Example Domain\\n\\nThis domain is for use in documentation examples…",\n  "truncated": false\n}`
				}
			},
			{
				heading: "Why a real browser matters",
				bullets: [
					"Pages built with React, Vue and other frameworks are rendered before they are read.",
					"Cookie and consent walls are accepted, so you get the article.",
					"Hidden elements are left out, and content inside shadow DOM is included.",
					"Links come back as absolute URLs your model can follow.",
					"Ads and trackers are blocked by default."
				]
			},
			{
				heading: "Options",
				table: {
					columns: ["Field", "What it does"],
					rows: [
						["max_chars", "Cut the markdown at a length that fits your context window. The answer says if it was cut."],
						["delay_ms", "Wait up to 10 seconds after load, for pages that fill in late."],
						["screenshot", "Return a PNG of the page in the same answer."],
						["viewport", "Set the window size, for pages that change on phones."],
						["block_ads", "On by default. Set false to load everything."]
					]
				}
			},
			{
				heading: "For pages behind a sign-in",
				body: [
					"Open a session, sign in through the page, then GET /v1/sessions/{id}/markdown. The session keeps its cookies, so you can read as many signed-in pages as you need before closing it."
				]
			}
		],
		faq: [
			{
				q: "Does it run JavaScript?",
				a: "Yes. The page loads in Chrome and Trased waits for it to settle before reading, so client-rendered content is included."
			},
			{
				q: "How much does one page cost?",
				a: "A capture holds a browser for the few seconds it takes, usually under ten. On the free plan's 100 minutes that is several hundred pages a month."
			},
			{ q: "Is there a size limit?", a: "A page returns up to 400,000 characters of markdown. Set max_chars to cut it shorter." },
			PRICE_FAQ
		],
		related: ["/website-screenshot-api", "/cloud-browser-for-ai-agents", "/docs/api"],
		updated: UPDATED
	},
	{
		path: "/website-screenshot-api",
		name: "Website screenshot API",
		title: "Website screenshot API: full-page screenshots with one call | Trased",
		description:
			"Screenshot any website with one API call. Full-page or viewport PNGs up to 4K, from a real Chrome, with cookie banners accepted and ads blocked.",
		eyebrow: "API",
		h1: "Screenshot any website, with one call.",
		answer:
			"POST a URL to /v1/capture with screenshot set to true. Trased opens the page in a real Chrome, accepts the cookie banner, blocks ads, and returns a PNG of the screen or of the whole page from top to bottom.",
		sections: [
			{ heading: "The call", code: { label: "Full-page screenshot saved as page.png", text: CURL_SCREENSHOT } },
			{
				heading: "Options",
				table: {
					columns: ["Field", "What it does"],
					rows: [
						["full_page", "Picture the whole page from top to bottom."],
						["viewport", "Window size from 320×240 up to 3840 on either side, so 4K fits in landscape and portrait."],
						["delay_ms", "Wait up to 10 seconds after load, for pages that animate in."],
						["block_ads", "On by default. Set false to load everything."],
						["markdown", "Return the page's text as markdown in the same answer."]
					]
				}
			},
			{
				heading: "Clean pictures",
				bullets: [
					"Cookie and consent banners are accepted before the picture is taken.",
					"Ads and trackers are blocked by default.",
					"Scrollbars are hidden, so the width you ask for is the width you get.",
					"The answer includes the page's title, final URL and HTTP status."
				]
			},
			{
				heading: "Screenshots of signed-in pages",
				body: [
					"Open a session, sign in through the page, then GET /v1/sessions/{id}/screenshot. It answers with the PNG itself, and takes full_page=true for the whole page."
				]
			}
		],
		faq: [
			{
				q: "What format are screenshots?",
				a: "PNG. From /v1/capture the picture is base64 inside the JSON answer; from a session's screenshot endpoint it is the image file itself."
			},
			{ q: "Can I screenshot at a phone's size?", a: 'Yes. Set viewport to the size you want, such as {"width": 390, "height": 844}.' },
			{
				q: "How much does one screenshot cost?",
				a: "A capture holds a browser for the few seconds it takes, usually under ten. On the free plan's 100 minutes that is several hundred screenshots a month."
			},
			PRICE_FAQ
		],
		related: ["/url-to-markdown-api", "/cloud-browser-for-ai-agents", "/docs/api"],
		updated: UPDATED
	}
];

export const getLandingPage = (path: string) => landingPages.find((p) => p.path === path.replace(/\/$/, ""));

/** Link text for a related path: a landing page's name, or one of the site's own pages. */
export function pageName(path: string): string {
	const own: Record<string, string> = {
		"/browser-mcp": "Browser MCP",
		"/pricing": "Pricing",
		"/docs/api": "API reference",
		"/docs/mcp": "Browser MCP docs"
	};
	return getLandingPage(path)?.name ?? own[path] ?? path;
}
