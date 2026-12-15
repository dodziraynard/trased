import { ArrowRight, Check, Plus } from "lucide-react";
import { useState } from "react";
import type { MetaFunction } from "react-router";
import { Link, useSearchParams } from "react-router";
import { CreateKey } from "~/components/app/create-key";
import { BTN, DayBars, Meter, Notice, PageHeader, Panel, SectionTitle, SessionTable, Snippet, Stat, StatGrid, hours } from "~/components/app/ui";
import { API, call, type Activity, type Key } from "~/lib/api";
import { useApp, useLoad, Waiting } from "./shell";

export const meta: MetaFunction = () => [{ title: "Overview: Trased" }, { name: "robots", content: "noindex" }];

const MCP = `claude mcp add --transport http trased ${API}/mcp`;
const CURL = `curl -X POST ${API}/v1/capture \\\n  -H "Authorization: Bearer YOUR_API_KEY" \\\n  -H "Content-Type: application/json" \\\n  -d '{"url": "https://example.com", "markdown": true}'`;

function Step({ n, done, title, children }: { n: number; done: boolean; title: string; children: React.ReactNode }) {
	return (
		<li className="flex gap-4 p-5">
			<span
				className={`mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-xs font-medium ${
					done ? "bg-white text-black" : "border border-neutral-700 text-neutral-300"
				}`}
				aria-hidden="true"
			>
				{done ? <Check size={14} strokeWidth={2.5} /> : n}
			</span>
			<div className="min-w-0 flex-1">
				<div className="font-medium">
					{title}
					{done && <span className="sr-only"> (done)</span>}
				</div>
				<div className="mt-1.5 text-sm leading-relaxed text-neutral-400">{children}</div>
			</div>
		</li>
	);
}

export default function Overview() {
	const { account } = useApp();
	const [params] = useSearchParams();
	const [creating, setCreating] = useState(false);
	const [how, setHow] = useState<"mcp" | "rest">("mcp");
	const { data, problem, reload } = useLoad(async () => {
		const [activity, keys] = await Promise.all([call<Activity>("GET", "/api/activity"), call<{ keys: Key[] }>("GET", "/api/keys")]);
		return { activity, keys: keys.keys };
	});

	const { plan, usage } = account;
	const started = data ? data.activity.total_sessions > 0 : true;
	const hasKey = data ? data.keys.length > 0 : false;

	return (
		<>
			<PageHeader title="Overview" lead={account.name ? `Welcome back, ${account.name.split(" ")[0]}.` : undefined} />

			{params.get("upgraded") && (
				<div className="mt-6">
					<Notice>Thanks, payment received. Your new plan shows here within a few seconds; reload if it still says {plan.name}.</Notice>
				</div>
			)}

			<div className="mt-6">
				<StatGrid>
					<Stat label="Browser time this month" value={usage.minutes_used} unit={`of ${hours(usage.minutes_included)}`}>
						<Meter value={(usage.minutes_used / usage.minutes_included) * 100} label="Browser time used" />
					</Stat>
					<Stat label="Browsers open now" value={usage.browsers_open} unit={`of ${plan.browsers}`} note={usage.browsers_open ? "Running for your agents right now" : "Ready when your agent calls"} />
					<Stat
						label="Plan"
						value={plan.name}
						note={
							<Link to="/dashboard/billing" className="inline-flex items-center gap-1 text-neutral-300 hover:text-white">
								{plan.price ? `$${plan.price} a month` : "See plans"} <ArrowRight size={13} aria-hidden="true" />
							</Link>
						}
					/>
				</StatGrid>
			</div>

			{!data ? (
				<div className="mt-8">
					<Waiting problem={problem} />
				</div>
			) : !started ? (
				<section aria-labelledby="start" className="mt-10">
					<SectionTitle id="start">Get your agent browsing</SectionTitle>
					<Panel className="mt-3">
						<ol className="divide-y divide-neutral-900">
							<Step n={1} done={hasKey} title="Create an API key">
								{hasKey ? (
									<>
										You have {data.keys.length === 1 ? "a key" : `${data.keys.length} keys`}.{" "}
										<Link to="/dashboard/keys" className="text-white underline underline-offset-2">
											See your keys
										</Link>
									</>
								) : (
									<>
										One key for each agent or app.
										<div className="mt-3">
											<button type="button" onClick={() => setCreating(true)} className={BTN.primary}>
												<Plus size={16} aria-hidden="true" />
												Create key
											</button>
										</div>
									</>
								)}
							</Step>
							<Step n={2} done={false} title="Connect it">
								<div role="tablist" aria-label="How to connect" className="mt-1 inline-flex rounded-md border border-neutral-800 p-0.5">
									{(
										[
											["mcp", "MCP client"],
											["rest", "REST API"]
										] as const
									).map(([id, label]) => (
										<button
											key={id}
											type="button"
											role="tab"
											aria-selected={how === id}
											onClick={() => setHow(id)}
											className={`h-8 rounded px-3 text-[13px] ${how === id ? "bg-neutral-800 text-white" : "text-neutral-400 hover:text-white"}`}
										>
											{label}
										</button>
									))}
								</div>
								<div className="mt-3" role="tabpanel">
									{how === "mcp" ? (
										<Snippet
											title="Give Claude Code a browser"
											code={MCP}
											note="Claude opens a Trased page where you sign in and press Allow. The same address works in Cursor, VS Code and any MCP client."
										/>
									) : (
										<Snippet title="Read any page as markdown" code={CURL} note="Swap in your key. The response is the page as clean markdown." />
									)}
								</div>
							</Step>
							<Step n={3} done={false} title="Watch the first session arrive">
								Each browser your agent opens is listed here with how long it ran.{" "}
								<a href="/docs" className="text-white underline underline-offset-2">
									Read the docs
								</a>
							</Step>
						</ol>
					</Panel>
				</section>
			) : (
				<>
					<section aria-labelledby="days" className="mt-10">
						<SectionTitle id="days">Browser minutes a day, last 14 days</SectionTitle>
						<Panel className="mt-3 p-5">
							<DayBars days={data.activity.days} of="minutes" unit="minutes" />
						</Panel>
					</section>
					<section aria-labelledby="recent" className="mt-10">
						<SectionTitle
							id="recent"
							aside={
								<Link to="/dashboard/sessions" className="inline-flex items-center gap-1 text-[13px] text-neutral-400 hover:text-white">
									All sessions <ArrowRight size={13} aria-hidden="true" />
								</Link>
							}
						>
							Latest sessions
						</SectionTitle>
						<div className="mt-3">
							<SessionTable sessions={data.activity.sessions.slice(0, 5)} />
						</div>
					</section>
				</>
			)}

			<CreateKey open={creating} onOpenChange={setCreating} onMade={reload} />
		</>
	);
}
