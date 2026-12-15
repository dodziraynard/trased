import { useState } from "react";
import { MCP_CLIENTS, MCP_URL } from "~/lib/plans";
import { CopyButton, Heading, Panel, Tabs, WRAP } from "./ui";

const WAYS = {
	"Claude Code": { label: "Terminal", text: `claude mcp add --transport http trased ${MCP_URL}`, note: "Restart Claude Code. It opens Trased's page to sign in." },
	Claude: { label: "Settings, then Connectors, then Add custom connector", text: MCP_URL, note: "Works in Claude Desktop, on claude.ai and in the phone app." },
	Cursor: { label: "~/.cursor/mcp.json", text: `{\n  "mcpServers": {\n    "trased": { "url": "${MCP_URL}" }\n  }\n}`, note: "Cursor opens Trased's page to sign in." },
	"VS Code": {
		label: ".vscode/mcp.json",
		text: `{\n  "servers": {\n    "trased": { "type": "http", "url": "${MCP_URL}" }\n  }\n}`,
		note: "The same address works in Codex, Windsurf, Gemini CLI, Zed and Hermes."
	}
} as const;
type Way = keyof typeof WAYS;

const TOOLS = [
	["open", "Start a browser on a page, signed in if you name a profile."],
	["look", "What is on screen now, with a number on every control."],
	["read", "The whole page as markdown."],
	["scroll", "Scroll down or up and see what came into view."],
	["find", "The lines anywhere on the page that hold your words."],
	["click", "A real mouse click on a control."],
	["hover", "Move the mouse over a control to open a menu."],
	["drag", "Drag and drop, for sortable lists and boards."],
	["type", "Fill a field."],
	["select", "Choose an option in a dropdown."],
	["upload", "Give a file field a file."],
	["press", "Enter, Tab or Escape."],
	["navigate", "Go to another page in the same session."],
	["tab", "List the session's tabs, such as a sign-in popup, and switch to one."],
	["screenshot", "A picture of the screen or the whole page."],
	["login", "Sign in with a login from your vault. The password stays hidden from the agent."],
	["handoff", "Hand the browser to a person for a step only they can do."],
	["handoff_wait", "Wait for the person to press Done."],
	["close", "End the session and save the profile."]
] as const;

export default function Connect() {
	const [way, setWay] = useState<Way>("Claude Code");
	const w = WAYS[way];
	return (
		<section id="connect" className={WRAP}>
			<Heading
				eyebrow="For your own agent"
				title="One line gives your agent a browser."
				lead="There is nothing to install and no key to paste. Add the address, sign in with Google or an email link, and press Allow."
			/>
			<div className="grid gap-x-16 gap-y-10 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
				<div className="min-w-0">
					<div className="mono mb-3 text-[11px] tracking-[0.08em] text-neutral-500 uppercase">Works with</div>
					<ul className="m-0 flex list-none flex-wrap gap-2 p-0 text-[15px]">
						{MCP_CLIENTS.map((c) => (
							<li key={c} className="border border-neutral-800 px-3 py-1.5">
								{c}
							</li>
						))}
						<li className="px-1 py-1.5 text-neutral-400">and any MCP client</li>
					</ul>
					<p className="mt-7 mb-0 max-w-[440px] text-[15px] leading-[1.6] text-neutral-400">
						Each app you connect gets its own key on your dashboard. Revoke the key and that app is disconnected.
					</p>
					<a href="/browser-mcp" className="mt-4 inline-block py-1.5 text-[15px] underline underline-offset-4">
						Setup for every client
					</a>
				</div>
				<div className="min-w-0">
					<Tabs label="Client" options={Object.keys(WAYS) as Way[]} value={way} onChange={setWay} />
					<div className="mt-3">
						<Panel label={w.label} right={<CopyButton text={w.text} />} code>
							<span className="text-neutral-200">{w.text}</span>
						</Panel>
					</div>
					<p className="mt-3 mb-0 text-[14px] text-neutral-400">{w.note}</p>
					<details className="group mt-7 border-t border-neutral-800">
						<summary className="flex cursor-pointer list-none items-center justify-between py-4 text-[15px] [&::-webkit-details-marker]:hidden">
							What your agent can do with it
							<span aria-hidden="true" className="mono text-neutral-500 group-open:hidden">
								+
							</span>
							<span aria-hidden="true" className="mono hidden text-neutral-500 group-open:inline">
								-
							</span>
						</summary>
						<dl className="m-0 grid gap-x-6 gap-y-2.5 pb-2 text-[14px] sm:grid-cols-[130px_minmax(0,1fr)]">
							{TOOLS.map(([name, what]) => (
								<div key={name} className="contents">
									<dt className="mono text-[12.5px] text-white">{name}</dt>
									<dd className="m-0 mb-1.5 text-neutral-400 sm:mb-0">{what}</dd>
								</div>
							))}
						</dl>
					</details>
				</div>
			</div>
		</section>
	);
}
