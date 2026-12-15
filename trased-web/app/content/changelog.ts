/**
 * The changelog, newest first. To add an entry, put a new object at the top:
 *
 *   { date: "2026-12-20", tag: "New", title: "…", body: "…" },
 *
 * `more` is shown behind "More detail"; `link` points at a page that explains it.
 * The page (/changelog) and the feed (/changelog.xml) are both built from this list.
 */
export type ChangeTag = "New" | "Improved" | "Fixed";

export type Change = {
	/** The day it shipped, as YYYY-MM-DD. */
	date: string;
	tag: ChangeTag;
	title: string;
	/** One or two sentences: what you can do now. */
	body: string;
	/** Extra detail, shown when the reader asks for it. */
	more?: string;
	link?: { href: string; label: string };
};

export const changelog: Change[] = [
	{
		date: "2026-12-14",
		tag: "New",
		title: "The browser appears inside your conversation",
		body: "When a page needs you, your agent's browser opens right in the chat. Sign in or approve a two-factor prompt there, press Done, and the agent carries on from the same page.",
		more: "Apps that show interactive views display the browser in the conversation. Everywhere else your agent gives you a link that opens the same view. What you type goes to the page and is never shown to the agent.",
		link: { href: "/docs/mcp", label: "Hand-off in the MCP guide" }
	},
	{
		date: "2026-12-14",
		tag: "New",
		title: "Hand your agent's browser to a person",
		body: "The new handoff tool gives you a link to the live browser. Open it on your phone or your desktop, do the step that needs you, and hand it back.",
		more: "The link opens for the account that owns the session. While you hold the browser the agent waits, and it picks up as soon as you press Done.",
		link: { href: "/docs/mcp", label: "Hand-off in the MCP guide" }
	},
	{
		date: "2026-12-14",
		tag: "Improved",
		title: "A sharp live view",
		body: "The hand-off view shows motion as it happens and switches to a crisp picture the moment the page holds still, at up to three pixels per point. Small text reads clearly on a phone."
	},
	{
		date: "2026-12-14",
		tag: "New",
		title: "A vault, and a login tool that keeps passwords from the model",
		body: "Your agent calls login on a sign-in or sign-up form and Trased types the password for that site. The agent sees that it worked and never sees the password.",
		more: "On a sign-up form, login makes a strong password and saves it for next time. A saved password is only ever typed on the site it was saved for.",
		link: { href: "/docs/mcp", label: "The login tool" }
	},
	{
		date: "2026-12-14",
		tag: "New",
		title: "Add your own logins and choose which keys may use them",
		body: "Add a login you already have on the Vault page. Each login has its own list of API keys that may use it, so every agent gets exactly the accounts you give it.",
		more: "When an agent asks for a login it has no access to, it gets a link for you. Open it, grant access, and the agent tries again."
	},
	{
		date: "2026-12-14",
		tag: "New",
		title: "A new home for your account",
		body: "The signed-in app has a sidebar with a page for each job: Overview, API keys, Sessions, Vault, Profiles, Plan and billing, and Account. Overview shows your usage and recent activity at a glance."
	},
	{
		date: "2026-12-14",
		tag: "Improved",
		title: "Sessions stay open while we ship updates",
		body: "An open browser keeps its page, its sign-ins and its place when a new version of Trased goes out. Your agent's next call picks up where the last one ended."
	},
	{
		date: "2026-12-14",
		tag: "Improved",
		title: "Saved profiles are encrypted",
		body: "The cookies and site storage in a saved profile are encrypted with a key that belongs to your account."
	},
	{
		date: "2026-12-14",
		tag: "Improved",
		title: "Every tool says what it does",
		body: "Each MCP tool now carries a title and a label saying whether it reads a page or changes it. Clients use these to show clearer names and ask for approval at the right moments.",
		link: { href: "/docs/mcp", label: "The tools" }
	},
	{
		date: "2026-12-14",
		tag: "Fixed",
		title: "Short captures are counted correctly",
		body: "Browser time now starts the moment a session's browser starts, so a quick capture shows its real length on your Sessions page."
	},
	{
		date: "2026-12-14",
		tag: "Improved",
		title: "Sign-up asks for a permanent email address",
		body: "New accounts are created with an address you keep, by email link or with Google."
	},
	{
		date: "2026-12-14",
		tag: "Improved",
		title: "Privacy policy covers profiles, logins and hand-offs",
		body: "The policy now says what a saved profile and a saved login hold, how each is encrypted, what is recorded when a login is used or a browser is handed over, and how to delete any of it.",
		link: { href: "/privacy-policy", label: "Privacy policy" }
	},
	{
		date: "2026-12-14",
		tag: "New",
		title: "Find Trased where you set up your agent",
		body: "Trased is in the official MCP registry and on ClawHub, and the public repository has a Cursor plugin, an OpenClaw skill and ready-made settings for popular MCP clients.",
		link: { href: "https://github.com/dodziraynard/trased-mcp", label: "trased-mcp on GitHub" }
	},
	{
		date: "2026-12-13",
		tag: "New",
		title: "Trased is live",
		body: "A real Chrome browser for your AI agent, over a hosted MCP server and a REST API. Your agent opens a page, reads it as short text with a number on every control, then clicks and types by number.",
		more: "Connect an MCP client to https://api.trased.dev/mcp, or call the REST API with an API key. Each session gets its own browser.",
		link: { href: "/docs/mcp", label: "Browser MCP guide" }
	},
	{
		date: "2026-12-13",
		tag: "New",
		title: "Capture any page in one call",
		body: "Send a URL to /v1/capture and get back a screenshot or the whole page as markdown. Full-page screenshots, ad blocking and viewports up to 4K in either orientation are options on the same call.",
		link: { href: "/docs/api", label: "API reference" }
	},
	{
		date: "2026-12-13",
		tag: "New",
		title: "Profiles that stay signed in",
		body: "Give a session a profile name and it starts with the cookies and site storage the last one ended with. Sign in once and your agent is still signed in tomorrow.",
		more: "Profiles work on MCP open and on capture. See and delete them on the Profiles page."
	},
	{
		date: "2026-12-13",
		tag: "New",
		title: "Cookie banners are handled for you",
		body: "Sessions accept cookie banners on arrival, including banners inside embedded frames, so your agent lands on the content. Message boxes are answered too."
	},
	{
		date: "2026-12-13",
		tag: "New",
		title: "Accounts, API keys and a dashboard",
		body: "Sign in with Google or an email link, create an API key, and make your first call in a minute. Keys can be revoked from the same page."
	},
	{
		date: "2026-12-13",
		tag: "New",
		title: "Plans and billing",
		body: "Free includes 100 browser minutes a month. Starter is $19 a month for 100 hours and two browsers at once. Pro is $79 a month for 500 hours and five browsers at once. Upgrade from Plan and billing.",
		link: { href: "/pricing", label: "Pricing" }
	},
	{
		date: "2026-12-13",
		tag: "New",
		title: "Docs and an OpenAPI document",
		body: "An API reference with a request and response for every endpoint, a Browser MCP guide with settings for each client, and /openapi.json for code generators and assistants.",
		link: { href: "/docs/api", label: "API reference" }
	}
];

/** A stable anchor for an entry: its date and its title in lower-case words. */
export function changeId(c: Change): string {
	const words = c.title
		.toLowerCase()
		.replace(/[^a-z0-9]+/g, "-")
		.replace(/^-|-$/g, "");
	return `${c.date}-${words}`;
}

/** Entries grouped by day, keeping the order of the list. */
export function changelogByDay(list: Change[] = changelog): { date: string; changes: Change[] }[] {
	const days: { date: string; changes: Change[] }[] = [];
	for (const c of list) {
		const last = days[days.length - 1];
		if (last && last.date === c.date) last.changes.push(c);
		else days.push({ date: c.date, changes: [c] });
	}
	return days;
}

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/** "2026-12-14" as "December 14, 2026", without leaning on the reader's time zone. */
export function longDate(date: string): string {
	const [y, m, d] = date.split("-").map(Number);
	return `${MONTHS[m - 1]} ${d}, ${y}`;
}
