/** The plans as the site shows them. The API enforces the same numbers (crates/trased-api/src/server/plans.rs). */
export const PLANS = [
	{
		id: "free",
		name: "Free",
		price: 0,
		lead: "Build and test your integration.",
		time: "100 browser minutes a month",
		browsers: "1 browser at a time",
		extras: ["REST API and MCP server", "Screenshots, markdown, cookie banners handled"],
		href: "/login",
		cta: "Start free"
	},
	{
		id: "starter",
		name: "Starter",
		price: 19,
		lead: "For one agent doing real work.",
		time: "100 browser hours a month",
		browsers: "2 browsers at a time",
		extras: ["Everything in Free", "Cancel any time"],
		href: "/login?plan=starter",
		cta: "Start with Starter"
	},
	{
		id: "pro",
		name: "Pro",
		price: 79,
		lead: "For agents that run all day.",
		time: "500 browser hours a month",
		browsers: "5 browsers at a time",
		extras: ["Everything in Starter", "Email support from the people who build it"],
		href: "/login?plan=pro",
		cta: "Start with Pro"
	}
] as const;

/** Shown beside the plans. Not a plan the API knows: it starts a conversation. */
export const CUSTOM = {
	name: "Custom",
	price: "Talk to us",
	lead: "For products that give their own customers a browser.",
	lines: ["Browsers at a time sized to your product", "Browser hours priced by volume", "Everything in Pro", "A direct line to the founder"],
	href: "mailto:founders@trased.dev?subject=Trased%20Custom",
	cta: "Talk to us"
} as const;

export const MCP_URL = "https://api.trased.dev/mcp";
export const MCP_CLIENTS = [
	"Claude Code",
	"Claude Desktop",
	"Cursor",
	"Codex",
	"Windsurf",
	"VS Code",
	"Gemini CLI",
	"Zed",
	"Hermes"
] as const;
