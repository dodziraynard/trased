/** The plans as the site shows them. The API enforces the same numbers (crates/trased-api/src/server/plans.rs). */
export const PLANS = [
	{
		id: "free",
		name: "Free",
		price: 0,
		lead: "Build and test your integration.",
		time: "100 browser minutes a month",
		browsers: "1 browser at a time",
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
		href: "/login?plan=pro",
		cta: "Start with Pro"
	}
] as const;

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
