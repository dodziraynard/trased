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
		date: "2026-12-15",
		tag: "New",
		title: "Shorter pages and seven more tools",
		body: "Pages come back as shorter text with one line per row. Your agent can now scroll, find, hover, drag, select, upload and switch tabs.",
		link: { href: "/docs/mcp", label: "MCP guide" }
	},
	{
		date: "2026-12-15",
		tag: "New",
		title: "Your customer can take over the browser",
		body: "Create a guest hand-off link and your customer signs in or enters a code, with no Trased account. Show it in your own app.",
		link: { href: "/docs/api", label: "API reference" }
	},
	{
		date: "2026-12-15",
		tag: "New",
		title: "Bring your Playwright, Puppeteer or Stagehand code",
		body: "Each session gives you an address your existing automation code connects to.",
		link: { href: "/docs/api", label: "API reference" }
	},
	{
		date: "2026-12-15",
		tag: "New",
		title: "Connect with Google or an email link",
		body: "Your MCP client connects to Trased by signing in. No API key to copy."
	},
	{
		date: "2026-12-14",
		tag: "New",
		title: "Hand the browser to a person",
		body: "When a page needs you, take over the agent's browser in the chat or from a link, then press Done.",
		link: { href: "/docs/mcp", label: "MCP guide" }
	},
	{
		date: "2026-12-14",
		tag: "New",
		title: "A vault for logins",
		body: "Your agent signs in with a password it never sees. You choose which keys may use each login."
	},
	{
		date: "2026-12-13",
		tag: "New",
		title: "Trased is live",
		body: "Real Chrome for your AI agent over MCP and a REST API, with profiles that stay signed in.",
		link: { href: "/docs/mcp", label: "MCP guide" }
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
