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

// Questions people ask about cloud browsers, answered once.
const LOGIN_FAQ = {
	q: "Can it get through a sign-in?",
	a: "Yes. Your agent types into the sign-in form and clicks through it like a person, and what is typed into password and one-time-code fields never comes back in what the agent reads. Open the session with a profile name and the sign-in is saved, so the next session with that profile starts signed in."
};
const CAPTCHA_FAQ = {
	q: "Does it solve CAPTCHAs or get past bot detection?",
	a: "No. Trased runs a standard Chrome and does not disguise it or solve challenges. It is built for your own apps, staging sites, internal tools and sites that accept automated visitors. If a page shows a challenge, your agent sees it in the page text and can stop or hand over."
};
const PERSIST_FAQ = {
	q: "Do logins carry over between sessions?",
	a: "Yes, with a profile. Give a session a profile name and it starts with the cookies and site storage the last session with that name ended with, and saves them again when it closes. Sign in once and later sessions are already signed in. Without a profile, every session is a clean browser."
};
const IDLE_FAQ = {
	q: "Am I charged while a browser sits idle?",
	a: "Browser time counts from the moment a session opens until it closes, to the second. A session with no calls for 5 minutes is closed for you, and a capture call only holds a browser for the few seconds it runs."
};
const PROXY_FAQ = {
	q: "Can I choose a country or bring a proxy?",
	a: "Not today. Every session goes out from Trased's own network, so sites see the same location for all of them."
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
						body: "GET /look returns what is on screen in reading order: headings, text, rows on one line, and each control with a short id in brackets."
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
					text: `# Sign in\n[3 textbox Email]\n[4 textbox Password]\n[6 button Sign in] [7 Forgot your password?]`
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
			LOGIN_FAQ,
			CAPTCHA_FAQ,
			PERSIST_FAQ,
			{
				q: "How many browsers can run at once?",
				a: "One on the free plan, two on Starter and five on Pro. A request past that is refused with a clear message, and it goes through as soon as one of your sessions closes."
			},
			IDLE_FAQ,
			PROXY_FAQ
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
						["Tools", "25+ across several capability groups", "19: open, look, scroll, find, read, click, hover, drag, type, select, upload, press, navigate, tab, screenshot, login, handoff, handoff_wait, close"],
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
				q: "Can I use it from Claude on the web or ChatGPT, where local servers don't run?",
				a: "Yes for Claude: add https://api.trased.dev/mcp as a custom connector in Claude's settings and it works on the web, desktop and phone. Any client that accepts a remote MCP server over HTTP connects the same way."
			},
			{
				q: "Can it open my localhost or a site on my private network?",
				a: "No. The browser runs in Trased's cloud and private addresses are refused. To test a local app, expose it at a public URL or point the agent at a staging site."
			},
			{
				q: "Does it work in CI or on a server with no display?",
				a: "Yes. There is no browser on your side at all: the runner only makes HTTPS calls, so there is nothing to install and no headless flag to set."
			},
			{
				q: "Which browsers does it run?",
				a: "Chrome. Playwright MCP can also drive Firefox, WebKit and Edge, so use it when you need to test in those."
			},
			LOGIN_FAQ,
			CAPTCHA_FAQ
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
					text: `# Reports\n[24 button Export CSV]\nChurn by plan | 4.2% | [96 button Delete]`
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
				q: "Will my existing Playwright or Puppeteer code run on Trased?",
				a: "No. Trased has no CDP or Playwright endpoint to connect a library to. It is driven through its own calls (look, click, type, press, navigate), which is what keeps an agent's instructions short. Keep Browserbase or a similar service for scripted suites."
			},
			IDLE_FAQ,
			{
				q: "How many browsers can run at once?",
				a: "One on the free plan, two on Starter and five on Pro. Browserbase's paid plans allow 25 and 100, so it is the better fit for large parallel runs."
			},
			CAPTCHA_FAQ,
			PERSIST_FAQ,
			{
				q: "Can I self-host it?",
				a: "Talk to us. Trased is a hosted service today; if you need it running in your own cloud or on your own machines, write to founders@trased.dev and tell us what you are building."
			}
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
				q: "Does it return only the main article, or the whole page?",
				a: "The whole visible page: navigation, article, sidebars and footer, in reading order, with hidden elements left out. There is no article-only mode yet, so use max_chars or trim in your own code if you only want the body."
			},
			{
				q: "Does it run JavaScript?",
				a: "Yes. The page loads in Chrome and Trased waits for it to settle before reading, so content rendered in the browser is included. Add delay_ms for pages that fill in late."
			},
			{ q: "Are links and images kept?", a: "Yes. Links and images come back in markdown with absolute URLs, so a model can follow them." },
			{ q: "Can it convert PDFs?", a: "No. It reads web pages. A URL that serves a PDF is not turned into markdown." },
			{
				q: "Does it follow robots.txt?",
				a: "Trased is a browser, not a crawler: it opens the one URL you give it and does not read robots.txt or follow links. Which pages you open, and how often, is up to you and the site's terms."
			},
			{
				q: "Is there a rate limit?",
				a: "There is no per-second limit. Your plan sets how many browsers run at once (one, two or five) and how much browser time you have each month. A capture usually takes under ten seconds."
			}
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
				q: "Do lazy-loaded images show up in full-page screenshots?",
				a: "Yes. For a full-page capture Trased scrolls the page from top to bottom and back first, so images that load on scroll are in the picture. A very long page is pictured down to 16,000 pixels."
			},
			{
				q: "Are cookie banners removed?",
				a: "They are accepted, the way a visitor would, before the picture is taken. This covers banners in the page, in frames, and full-page consent walls, in English."
			},
			{
				q: "Can I capture one element, or get retina, dark mode, JPEG or PDF?",
				a: "Not today. Screenshots are PNG at 1× scale of the screen or the whole page, in the page's default theme. For a sharper picture, ask for a larger viewport, up to 3840 pixels on either side."
			},
			{
				q: "Can I screenshot a page that needs a sign-in?",
				a: "Yes. Open a session with a profile name and sign in through the page once. After that, one capture call with the same profile pictures the signed-in page."
			},
			{
				q: "Are screenshots cached?",
				a: "No. Every call opens a new browser and loads the page again, so you always get the page as it is now."
			},
			{
				q: "How much does one screenshot cost?",
				a: "A capture holds a browser for the few seconds it takes, usually under ten. On the free plan's 100 minutes that is several hundred screenshots a month."
			}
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
