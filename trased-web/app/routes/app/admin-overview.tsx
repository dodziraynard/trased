import { ArrowRight, RefreshCw } from "lucide-react";
import { Link } from "react-router";
import { BTN, DayBars, Outcome, PageHeader, Panel, Pill, SectionTitle, Stat, StatGrid, when } from "~/components/app/ui";
import { useAdmin, type AdminData } from "./admin";
import { securityIssues } from "./admin-system";

/** Browsers a session has right now, in either mode. */
export const inUse = (b: AdminData["browsers"]) => b.busy ?? (b.total ?? 0) - (b.free ?? 0);

export function Refresh() {
	const { refresh, refreshing } = useAdmin();
	return (
		<button type="button" onClick={refresh} disabled={refreshing} className={BTN.plain}>
			<RefreshCw size={14} className={refreshing ? "animate-spin" : ""} aria-hidden="true" />
			Refresh
		</button>
	);
}

export default function AdminOverview() {
	const { data } = useAdmin();
	const { totals, browsers, days } = data;
	const paying = data.plans.filter((p) => p.price > 0).reduce((n, p) => n + (totals.plans[p.id] ?? 0), 0);
	const newest = [...data.users].sort((a, b) => b.created_at.localeCompare(a.created_at)).slice(0, 6);
	const planName = (id: string) => data.plans.find((p) => p.id === id)?.name ?? id;
	const issues = securityIssues(data);

	return (
		<>
			<PageHeader title="Admin" lead="How Trased is doing: who signed up, who is paying and what the browsers are busy with." action={<Refresh />} />

			{issues.length > 0 && (
				<Link to="/admin/system" className="mt-6 flex items-center justify-between gap-4 rounded-lg border border-amber-700/60 bg-amber-950/30 p-4 text-sm text-amber-200 hover:border-amber-500">
					<span>
						{issues.length === 1 ? "One thing needs" : `${issues.length} things need`} attention: {issues.join(" ")}
					</span>
					<ArrowRight size={16} className="shrink-0" aria-hidden="true" />
				</Link>
			)}

			<div className="mt-6">
				<StatGrid cols="grid-cols-2 lg:grid-cols-4">
					<Stat label="Accounts" value={totals.users} note={`${totals.users_7d} new in 7 days`} />
					<Stat label="Paying" value={paying} note={`$${data.monthly_revenue} a month`} />
					<Stat label="Active in 7 days" value={totals.active_users_7d} note="accounts that opened a browser" />
					<Stat label="Browsers in use" value={inUse(browsers)} unit={browsers.total == null ? undefined : `of ${browsers.total}`} note={`${browsers.open_sessions} sessions open`} />
					<Stat label="Sessions today" value={totals.sessions_today} note={`${totals.minutes_today} browser minutes`} />
					<Stat label="Sessions in 7 days" value={totals.sessions_7d} />
					<Stat label="Sessions this month" value={totals.sessions_month} note={`${totals.minutes_month} browser minutes`} />
					<Stat label="Waitlist" value={totals.waitlist} note="from the form before sign-up opened" />
					<Stat label="Homepage demo runs today" value={totals.demo_today ?? 0} note={`${totals.demo_7d ?? 0} in 7 days, not in the counts above`} />
				</StatGrid>
			</div>

			<div className="mt-10 grid gap-8 xl:grid-cols-[3fr_2fr]">
				<section aria-labelledby="days">
					<SectionTitle id="days">Sessions a day, last 14 days</SectionTitle>
					<Panel className="mt-3 p-5">
						<DayBars days={days} of="sessions" unit="sessions" />
					</Panel>
				</section>
				<section aria-labelledby="signups">
					<SectionTitle
						id="signups"
						aside={
							<Link to="/admin/accounts" className="inline-flex items-center gap-1 text-[13px] text-neutral-400 hover:text-white">
								All accounts <ArrowRight size={13} aria-hidden="true" />
							</Link>
						}
					>
						Latest sign-ups
					</SectionTitle>
					<Panel className="mt-3">
						{newest.length === 0 ? (
							<p className="p-5 text-sm text-neutral-500">The first account to sign up shows here.</p>
						) : (
							<ul className="divide-y divide-neutral-900">
								{newest.map((u) => (
									<li key={u.id} className="flex items-center justify-between gap-3 px-4 py-2.5 text-sm">
										<span className="min-w-0 truncate" title={u.email}>
											{u.email}
										</span>
										<span className="flex shrink-0 items-center gap-2.5 text-[13px] text-neutral-500">
											{u.plan !== "free" && <Pill strong>{planName(u.plan)}</Pill>}
											{when(u.created_at)}
										</span>
									</li>
								))}
							</ul>
						)}
					</Panel>
				</section>
			</div>

			{data.outcomes && <Outcomes outcomes={data.outcomes} />}

			{(totals.waitlist_entries ?? []).length > 0 && (
				<section aria-labelledby="waitlist" className="mt-10">
					<SectionTitle id="waitlist">Waitlist</SectionTitle>
					<Panel className="mt-3">
						<ul className="divide-y divide-neutral-900">
							{(totals.waitlist_entries ?? []).map((w) => (
								<li key={w.email} className="flex items-center justify-between gap-3 px-4 py-2.5 text-sm">
									<span className="min-w-0 truncate" title={w.email}>
										{w.email}
									</span>
									<span className="flex shrink-0 items-center gap-2.5 text-[13px] text-neutral-500">
										{w.source && <Pill>{w.source}</Pill>}
										{when(w.created_at)}
									</span>
								</li>
							))}
						</ul>
					</Panel>
				</section>
			)}
		</>
	);
}

/** The order outcomes are listed in. */
const ORDER = ["Worked", "Blocked", "Errors", "Handed off", "Opened only", "Not recorded"];

/** How today's sessions went, and the sites that blocked agents most this week. */
function Outcomes({ outcomes }: { outcomes: NonNullable<AdminData["outcomes"]> }) {
	const today = ORDER.filter((label) => outcomes.today[label]).map((label) => [label, outcomes.today[label]] as const);
	return (
		<div className="mt-10 grid gap-8 xl:grid-cols-[3fr_2fr]">
			<section aria-labelledby="outcomes">
				<SectionTitle
					id="outcomes"
					aside={
						<Link to="/admin/sessions" className="inline-flex items-center gap-1 text-[13px] text-neutral-400 hover:text-white">
							All sessions <ArrowRight size={13} aria-hidden="true" />
						</Link>
					}
				>
					How today's sessions went
				</SectionTitle>
				<Panel className="mt-3">
					{today.length === 0 ? (
						<p className="p-5 text-sm text-neutral-500">No sessions yet today.</p>
					) : (
						<ul className="divide-y divide-neutral-900">
							{today.map(([label, n]) => (
								<li key={label} className="flex items-center justify-between gap-3 px-4 py-2.5 text-sm">
									{label === "Not recorded" ? <span className="text-neutral-500">Not recorded</span> : <Outcome outcome={{ label, detail: null }} />}
									<span className="tabular-nums text-neutral-300">{n}</span>
								</li>
							))}
						</ul>
					)}
				</Panel>
			</section>
			<section aria-labelledby="blocking">
				<SectionTitle id="blocking">Sites that blocked agents, last 7 days</SectionTitle>
				<Panel className="mt-3">
					{outcomes.blocking_hosts.length === 0 ? (
						<p className="p-5 text-sm text-neutral-500">No site has blocked an agent this week.</p>
					) : (
						<ul className="divide-y divide-neutral-900">
							{outcomes.blocking_hosts.map((h) => (
								<li key={h.host} className="flex items-center justify-between gap-3 px-4 py-2.5 text-sm">
									<span className="min-w-0 truncate font-mono text-[13px]" title={h.host}>
										{h.host}
									</span>
									<span className="shrink-0 text-[13px] text-neutral-500">
										{h.latest ?? "blocked"} · {h.sessions} {h.sessions === 1 ? "session" : "sessions"}
									</span>
								</li>
							))}
						</ul>
					)}
				</Panel>
			</section>
		</div>
	);
}
