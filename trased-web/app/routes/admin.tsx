import { useEffect, useState } from "react";
import type { MetaFunction } from "react-router";
import { useNavigate } from "react-router";
import { ApiError, call, session } from "~/lib/api";

export const meta: MetaFunction = () => [{ title: "Admin: Trased" }, { name: "robots", content: "noindex" }];

type Day = { day: string; sessions: number; minutes: number; signups: number };
type User = {
	id: string;
	email: string;
	name: string;
	plan: string;
	subscribed: boolean;
	created_at: string;
	keys: number;
	sessions_month: number;
	minutes_month: number;
	last_session: string | null;
};
type Session = {
	id: string;
	url: string;
	started_at: string;
	seconds: number;
	open: boolean;
	end_reason: string | null;
	email: string | null;
	key_name: string | null;
};
type Overview = {
	totals: {
		users: number;
		users_7d: number;
		plans: Record<string, number>;
		active_users_7d: number;
		sessions_today: number;
		sessions_7d: number;
		sessions_month: number;
		minutes_today: number;
		minutes_month: number;
		waitlist: number;
	};
	monthly_revenue: number;
	browsers: { total: number; free: number; open_sessions: number };
	security?: { vault_key: boolean; profiles_sealed: number; profiles_plain: number; browser_token: boolean };
	plans: { id: string; name: string; price: number; minutes: number }[];
	days: Day[];
	users: User[];
	sessions: Session[];
};

const date = (iso: string) => new Date(iso).toLocaleDateString(undefined, { day: "numeric", month: "short" });
const when = (iso: string) =>
	new Date(iso).toLocaleString(undefined, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
const length = (seconds: number) => (seconds < 60 ? `${seconds}s` : `${Math.floor(seconds / 60)}m ${seconds % 60}s`);
/** Why a session ended, in words. */
const ENDED: Record<string, string> = {
	closed: "Closed",
	captured: "Capture",
	idle: "Idle",
	max_age: "Time limit",
	server_restart: "Server restart"
};

function Tile({ label, value, note }: { label: string; value: string | number; note?: string }) {
	return (
		<div className="bg-black p-5">
			<div className="text-sm text-neutral-400">{label}</div>
			<div className="mt-2 text-3xl font-medium tracking-tight tabular-nums">{value}</div>
			{note && <div className="mt-1 text-sm text-neutral-500">{note}</div>}
		</div>
	);
}

/** Sessions listed before "Show all". */
const SHOWN = 10;

const TH = "px-4 py-2.5 text-left font-mono text-[11px] font-normal uppercase tracking-widest text-neutral-500 whitespace-nowrap";
const TD = "px-4 py-2.5 whitespace-nowrap";

export default function Admin() {
	const navigate = useNavigate();
	const [data, setData] = useState<Overview | null>(null);
	const [problem, setProblem] = useState<string | null>(null);
	const [find, setFind] = useState("");
	const [allSessions, setAllSessions] = useState(false);

	async function load() {
		try {
			setData(await call<Overview>("GET", "/api/admin/overview"));
			setProblem(null);
		} catch (e) {
			if (e instanceof ApiError && e.status === 401) navigate("/login", { replace: true });
			else if (e instanceof ApiError && e.status === 404) navigate("/dashboard", { replace: true });
			else setProblem(e instanceof Error ? e.message : "Could not load. Try again.");
		}
	}

	useEffect(() => {
		if (!session()) {
			navigate("/login", { replace: true });
			return;
		}
		load();
	}, []);

	if (!data) {
		return (
			<main className="flex min-h-screen items-center justify-center bg-black font-sans text-neutral-400" role="status">
				{problem ?? "Loading…"}
			</main>
		);
	}

	const { totals, browsers, days } = data;
	const plan = (id: string) => data.plans.find((p) => p.id === id);
	const paying = data.plans.filter((p) => p.price > 0).reduce((n, p) => n + (totals.plans[p.id] ?? 0), 0);
	const peak = Math.max(1, ...days.map((d) => d.sessions));
	const needle = find.trim().toLowerCase();
	const users = needle
		? data.users.filter((u) => u.email.toLowerCase().includes(needle) || u.name.toLowerCase().includes(needle))
		: data.users;

	return (
		<main className="min-h-screen bg-black font-sans text-white">
			<header className="border-b border-neutral-900">
				<div className="mx-auto flex h-14 max-w-[1200px] items-center justify-between px-5 sm:px-6">
					<div className="flex items-center gap-3">
						<a href="/" aria-label="Trased home" className="text-lg font-semibold tracking-tight">
							trased
						</a>
						<span className="text-sm text-neutral-500">Admin</span>
					</div>
					<div className="flex items-center gap-5 text-sm">
						<button type="button" onClick={load} className="text-neutral-400 hover:text-white">
							Refresh
						</button>
						<a href="/dashboard" className="text-white hover:underline">
							Dashboard
						</a>
					</div>
				</div>
			</header>

			<div className="mx-auto max-w-[1200px] px-5 py-10 sm:px-6">
				{problem && (
					<p className="mb-8 rounded border border-red-900 bg-red-950/40 p-4 text-red-200" role="alert">
						{problem}
					</p>
				)}

				<h1 className="font-mono text-xs uppercase tracking-widest text-neutral-500">Overview</h1>
				<div className="mt-4 grid grid-cols-2 gap-px overflow-hidden rounded border border-neutral-800 bg-neutral-800 lg:grid-cols-4">
					<Tile label="Accounts" value={totals.users} note={`${totals.users_7d} new in 7 days`} />
					<Tile label="Paying" value={paying} note={`$${data.monthly_revenue} a month`} />
					<Tile label="Active in 7 days" value={totals.active_users_7d} note="accounts that opened a browser" />
					<Tile
						label="Browsers in use"
						value={`${browsers.total - browsers.free} of ${browsers.total}`}
						note={`${browsers.open_sessions} sessions open`}
					/>
					<Tile label="Sessions today" value={totals.sessions_today} note={`${totals.minutes_today} browser minutes`} />
					<Tile label="Sessions in 7 days" value={totals.sessions_7d} />
					<Tile label="Sessions this month" value={totals.sessions_month} note={`${totals.minutes_month} browser minutes`} />
					<Tile
						label="By plan"
						value={data.plans.map((p) => totals.plans[p.id] ?? 0).join(" · ")}
						note={data.plans.map((p) => p.name).join(" · ")}
					/>
				</div>

				{data.security && (
					<p
						className={`mt-4 text-sm ${data.security.vault_key && data.security.browser_token && data.security.profiles_plain === 0 ? "text-neutral-500" : "text-amber-300"}`}
					>
						Saved profiles:{" "}
						{data.security.vault_key
							? `${data.security.profiles_sealed} encrypted, ${data.security.profiles_plain} unencrypted.`
							: `stored unencrypted (${data.security.profiles_plain}). Set TRASED_VAULT_KEY on trased-api.`}{" "}
						Browser containers:{" "}
						{data.security.browser_token ? "called with a token." : "called without a token. Set TRASED_BROWSERD_TOKEN."}
					</p>
				)}

				<section aria-labelledby="days" className="mt-12">
					<h2 id="days" className="font-mono text-xs uppercase tracking-widest text-neutral-500">
						Sessions a day, last 14 days
					</h2>
					<div className="mt-4 rounded border border-neutral-800 p-5">
						<div
							className="flex h-32 items-end gap-1.5"
							role="img"
							aria-label={`Sessions a day: ${days.map((d) => `${d.day} ${d.sessions}`).join(", ")}`}
						>
							{days.map((d) => (
								<div
									key={d.day}
									className="group relative flex h-full flex-1 items-end"
									title={`${date(d.day)}: ${d.sessions} sessions, ${d.minutes} minutes, ${d.signups} sign-ups`}
								>
									<div
										className="w-full bg-white"
										style={{
											height: `${d.sessions ? Math.max(3, (d.sessions / peak) * 100) : 0}%`,
											minHeight: 1,
											opacity: d.sessions ? 1 : 0.25
										}}
									/>
								</div>
							))}
						</div>
						<div className="mt-2 flex justify-between font-mono text-[11px] text-neutral-500">
							<span>{days.length ? date(days[0].day) : ""}</span>
							<span>most in a day: {peak === 1 && !days.some((d) => d.sessions) ? 0 : peak}</span>
							<span>{days.length ? date(days[days.length - 1].day) : ""}</span>
						</div>
					</div>
				</section>

				<section aria-labelledby="users" className="mt-12">
					<div className="flex flex-wrap items-center justify-between gap-3">
						<h2 id="users" className="font-mono text-xs uppercase tracking-widest text-neutral-500">
							Accounts ({users.length})
						</h2>
						<label className="sr-only" htmlFor="find">
							Find an account
						</label>
						<input
							id="find"
							value={find}
							onChange={(e) => setFind(e.target.value)}
							placeholder="Find by email or name"
							className="h-9 w-full rounded border border-neutral-800 bg-neutral-950 px-3 text-sm outline-none placeholder:text-neutral-600 focus:border-neutral-500 sm:w-64"
						/>
					</div>
					<div className="mt-4 overflow-x-auto rounded border border-neutral-800">
						<table className="w-full text-sm">
							<thead className="border-b border-neutral-800">
								<tr>
									<th className={TH}>Account</th>
									<th className={TH}>Plan</th>
									<th className={`${TH} text-right`}>Minutes this month</th>
									<th className={`${TH} text-right`}>Sessions</th>
									<th className={`${TH} text-right`}>Keys</th>
									<th className={TH}>Last session</th>
									<th className={TH}>Joined</th>
								</tr>
							</thead>
							<tbody className="divide-y divide-neutral-900">
								{users.map((u) => {
									const included = plan(u.plan)?.minutes ?? 0;
									const over = included > 0 && u.minutes_month >= included;
									return (
										<tr key={u.id}>
											<td className={TD}>
												<div>{u.email}</div>
												{u.name && <div className="text-neutral-500">{u.name}</div>}
											</td>
											<td className={TD}>
												<span className={u.plan === "free" ? "text-neutral-400" : "bg-white px-1.5 py-0.5 text-xs font-medium text-black"}>
													{plan(u.plan)?.name ?? u.plan}
												</span>
											</td>
											<td className={`${TD} text-right tabular-nums`}>
												{u.minutes_month} <span className="text-neutral-500">of {included}</span>
												{over && <span className="ml-2 text-xs text-red-300">at limit</span>}
											</td>
											<td className={`${TD} text-right tabular-nums`}>{u.sessions_month}</td>
											<td className={`${TD} text-right tabular-nums`}>{u.keys}</td>
											<td className={`${TD} text-neutral-400`}>{u.last_session ? when(u.last_session) : "Never"}</td>
											<td className={`${TD} text-neutral-400`}>{date(u.created_at)}</td>
										</tr>
									);
								})}
								{!users.length && (
									<tr>
										<td className="px-4 py-6 text-neutral-500" colSpan={7}>
											{needle ? "No account matches." : "No accounts yet."}
										</td>
									</tr>
								)}
							</tbody>
						</table>
					</div>
				</section>

				<section aria-labelledby="sessions" className="mt-12">
					<h2 id="sessions" className="font-mono text-xs uppercase tracking-widest text-neutral-500">
						Latest sessions
					</h2>
					<div className="mt-4 overflow-x-auto rounded border border-neutral-800">
						<table className="w-full text-sm">
							<thead className="border-b border-neutral-800">
								<tr>
									<th className={TH}>Started</th>
									<th className={TH}>Account</th>
									<th className={TH}>Opened on</th>
									<th className={`${TH} text-right`}>Length</th>
									<th className={TH}>Ended</th>
								</tr>
							</thead>
							<tbody className="divide-y divide-neutral-900">
								{(allSessions ? data.sessions : data.sessions.slice(0, SHOWN)).map((s) => (
									<tr key={s.id}>
										<td className={`${TD} text-neutral-400`}>{when(s.started_at)}</td>
										<td className={TD}>{s.email ?? <span className="text-neutral-500">key "{s.key_name ?? "deleted"}"</span>}</td>
										<td className={`${TD} max-w-[360px] truncate font-mono text-[13px]`} title={s.url}>
											{s.url}
										</td>
										<td className={`${TD} text-right tabular-nums`}>{length(s.seconds)}</td>
										<td className={TD}>
											{s.open ? (
												<span className="bg-white px-1.5 py-0.5 text-xs font-medium text-black">Open now</span>
											) : (
												<span className="text-neutral-400">{ENDED[s.end_reason ?? ""] ?? s.end_reason ?? ""}</span>
											)}
										</td>
									</tr>
								))}
								{!data.sessions.length && (
									<tr>
										<td className="px-4 py-6 text-neutral-500" colSpan={5}>
											No sessions yet.
										</td>
									</tr>
								)}
							</tbody>
						</table>
					</div>
					{data.sessions.length > SHOWN && (
						<button type="button" onClick={() => setAllSessions(!allSessions)} className="mt-3 text-sm text-neutral-400 hover:text-white">
							{allSessions ? `Show the latest ${SHOWN}` : `Show all ${data.sessions.length}`}
						</button>
					)}
				</section>
			</div>
		</main>
	);
}
