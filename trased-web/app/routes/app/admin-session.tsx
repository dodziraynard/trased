import { ArrowLeft } from "lucide-react";
import { useEffect, useState } from "react";
import { Link, useLocation, useNavigate, useParams } from "react-router";
import { ADMIN_ENDED, Empty, Loading, Outcome, PageHeader, Panel, Problem, TD, TH, length, via, when } from "~/components/app/ui";
import { ApiError, call, type SessionEvent, type SessionOutcome, type SessionRow } from "~/lib/api";
import { useAdmin } from "./admin";

type Detail = SessionRow & {
	email: string | null;
	demo: boolean;
	outcome: SessionOutcome | null;
	counts: Record<string, number>;
	capped: boolean;
	events: SessionEvent[];
};

/** Each kind of step, in words. */
const STEP: Record<string, string> = {
	open: "Opened",
	navigate: "Went to",
	click: "Click",
	hover: "Hover",
	drag: "Drag",
	type: "Type",
	select: "Choose",
	upload: "Upload",
	press: "Key",
	tab: "Tab",
	look: "Look",
	find: "Find",
	scroll: "Scroll",
	read: "Read",
	screenshot: "Screenshot",
	login: "Sign in",
	handoff: "Hand-off",
	blocked: "Blocked",
	direct: "Direct connection"
};

/** How a step went, coloured the way outcomes are. */
function Result({ e }: { e: SessionEvent }) {
	const tone =
		e.result === "blocked"
			? "text-red-300"
			: e.result === "refused" || e.result === "error" || e.result === "cancelled" || e.result === "expired" || e.result === "closed"
				? "text-amber-300"
				: "text-neutral-300";
	const word: Record<string, string> = { ok: "Done", refused: "Refused", error: "Failed", blocked: "Blocked", started: "Started", done: "Done", cancelled: "Cancelled", expired: "Expired", withdrawn: "Withdrawn", closed: "Ended" };
	return (
		<span className={tone}>
			{word[e.result] ?? e.result}
			{e.status != null && <span className="text-neutral-500"> · {e.status}</span>}
			{e.detail && <span className="text-neutral-500"> · {e.detail}</span>}
		</span>
	);
}

const clock = (iso: string) => new Date(iso).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });

/** Steps that only read the page, shown quieter than the ones that change it. */
const READS = new Set(["look", "find", "scroll", "read", "screenshot"]);

export default function AdminSession() {
	useAdmin();
	const { id = "" } = useParams();
	const navigate = useNavigate();
	const location = useLocation();
	const [data, setData] = useState<Detail | null>(null);
	const [problem, setProblem] = useState<string | null>(null);

	useEffect(() => {
		setData(null);
		call<Detail>("GET", `/api/admin/sessions/${encodeURIComponent(id)}`)
			.then(setData)
			.catch((err) => setProblem(err instanceof ApiError && err.status === 404 ? "There is no such session." : "The session could not be loaded."));
	}, [id]);

	// Back to the list as it was left (its scroll too) when that is where this page was opened from.
	const back = () => (location.key !== "default" ? navigate(-1) : navigate("/admin/sessions"));

	const header = (
		<button type="button" onClick={back} className="inline-flex items-center gap-1.5 text-[13px] text-neutral-400 hover:text-white">
			<ArrowLeft size={14} aria-hidden="true" />
			Sessions
		</button>
	);

	if (problem) {
		return (
			<>
				{header}
				<div className="mt-6">
					<Problem>{problem}</Problem>
				</div>
			</>
		);
	}
	if (!data) return <Loading />;

	const account = data.demo ? "Homepage demo" : (data.email ?? `key "${data.key_name ?? "deleted"}"`);
	const reads = Object.entries(data.counts)
		.filter(([k]) => READS.has(k))
		.reduce((n, [, v]) => n + v, 0);
	const actions = Object.entries(data.counts)
		.filter(([k]) => !READS.has(k) && !["open", "navigate", "blocked", "direct", "handoff"].includes(k))
		.reduce((n, [, v]) => n + v, 0);
	const pages = (data.counts.open ?? 0) + (data.counts.navigate ?? 0);

	return (
		<>
			{header}
			<div className="mt-4">
				<PageHeader title={data.url.replace(/^https?:\/\//, "")} lead={`Started ${when(data.started_at)}`} />
			</div>

			<Panel className="mt-6">
				<dl className="grid grid-cols-2 gap-x-6 gap-y-4 p-5 text-sm sm:grid-cols-3 lg:grid-cols-6">
					<div>
						<dt className="text-xs text-neutral-500">Account</dt>
						<dd className="mt-1 truncate" title={account}>
							{account}
						</dd>
					</div>
					<div>
						<dt className="text-xs text-neutral-500">Via</dt>
						<dd className="mt-1">{via(data)}</dd>
					</div>
					<div>
						<dt className="text-xs text-neutral-500">Length</dt>
						<dd className="mt-1 tabular-nums">{length(data.seconds)}</dd>
					</div>
					<div>
						<dt className="text-xs text-neutral-500">Ended</dt>
						<dd className="mt-1">{data.open ? "Open now" : (ADMIN_ENDED[data.end_reason ?? ""] ?? data.end_reason ?? "")}</dd>
					</div>
					<div className="col-span-2">
						<dt className="text-xs text-neutral-500">Outcome</dt>
						<dd className="mt-1">
							<Outcome outcome={data.outcome} open={data.open} reason />
						</dd>
					</div>
				</dl>
				<p className="border-t border-neutral-900 px-5 py-3 text-[13px] text-neutral-500">
					{pages} {pages === 1 ? "page" : "pages"} opened · {actions} {actions === 1 ? "action" : "actions"} · {reads} {reads === 1 ? "read" : "reads"} of the page
					{data.capped && " · only the first 500 steps were kept"}
				</p>
			</Panel>

			<div className="mt-8">
				{data.events.length === 0 ? (
					<Empty title="No steps recorded">Sessions from before steps were kept, and sessions that never loaded a page, have none.</Empty>
				) : (
					<Panel className="overflow-x-auto">
						<table className="w-full text-sm">
							<thead className="border-b border-neutral-800">
								<tr>
									<th className={TH}>Time</th>
									<th className={TH}>Step</th>
									<th className={TH}>Page</th>
									<th className={TH}>Result</th>
								</tr>
							</thead>
							<tbody className="divide-y divide-neutral-900">
								{data.events.map((e) => (
									<tr key={e.id} className={READS.has(e.kind) ? "text-neutral-500" : undefined}>
										<td className={`${TD} tabular-nums text-neutral-500`}>{clock(e.at)}</td>
										<td className={TD}>{STEP[e.kind] ?? e.kind}</td>
										<td className={`${TD} max-w-[200px] truncate font-mono text-[13px] sm:max-w-[420px]`} title={e.page ?? undefined}>
											{e.page ?? "—"}
										</td>
										<td className={TD}>
											<Result e={e} />
										</td>
									</tr>
								))}
							</tbody>
						</table>
					</Panel>
				)}
			</div>
			<p className="mt-4 text-[13px] text-neutral-600">
				Steps keep the page's address without its query string, and never what a page said or what was typed. <Link to="/admin/sessions" className="hover:text-neutral-400">All sessions</Link>
			</p>
		</>
	);
}
