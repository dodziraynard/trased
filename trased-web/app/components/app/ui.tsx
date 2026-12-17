import * as Dialog from "@radix-ui/react-dialog";
import { Check, Copy as CopyIcon, X } from "lucide-react";
import { useState, type MouseEvent, type ReactNode } from "react";
import { Link, useNavigate } from "react-router";
import type { ActivityDay, SessionOutcome, SessionRow } from "~/lib/api";

export const BTN = {
	primary:
		"inline-flex h-9 shrink-0 items-center justify-center gap-2 rounded-md bg-white px-3.5 text-sm font-medium text-black hover:bg-neutral-200 disabled:opacity-60",
	plain:
		"inline-flex h-9 shrink-0 items-center justify-center gap-2 rounded-md border border-neutral-800 bg-neutral-950 px-3.5 text-sm text-white hover:border-neutral-600 disabled:opacity-60",
	small:
		"inline-flex h-8 shrink-0 items-center justify-center gap-1.5 rounded-md border border-neutral-800 bg-neutral-950 px-3 text-[13px] text-white hover:border-neutral-600 disabled:opacity-60",
	danger:
		"inline-flex h-8 shrink-0 items-center justify-center rounded-md bg-red-600 px-3 text-[13px] font-medium text-white hover:bg-red-500 disabled:opacity-60"
};
export const FIELD =
	"mt-1.5 h-10 w-full rounded-md border border-neutral-800 bg-neutral-950 px-3 text-sm text-white placeholder:text-neutral-600 focus:border-neutral-500 focus:outline-none";
export const TH = "px-4 py-2.5 text-left text-xs font-medium text-neutral-500 whitespace-nowrap";
export const TD = "px-4 py-3 whitespace-nowrap";

export const day = (iso: string) => new Date(iso).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
export const shortDay = (iso: string) => new Date(iso).toLocaleDateString(undefined, { day: "numeric", month: "short" });
export const when = (iso: string) =>
	new Date(iso).toLocaleString(undefined, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
export const length = (seconds: number) => (seconds < 60 ? `${seconds}s` : `${Math.floor(seconds / 60)}m ${seconds % 60}s`);
export const hours = (minutes: number) => (minutes >= 600 ? `${Math.round(minutes / 60)} hours` : `${minutes} minutes`);
/** Why a session ended, in words. */
export const ENDED: Record<string, string> = {
	closed: "Closed",
	captured: "Capture",
	idle: "Idle",
	max_age: "Time limit",
	server_restart: "Server restart",
	demo_done: "Visitor stopped",
	demo_left: "Visitor left",
	demo_time: "Demo time up"
};
/** The same for admin. A one-call page fetch can return text, a picture or both, so admin does not name it after one of them. */
export const ADMIN_ENDED: Record<string, string> = { ...ENDED, captured: "Snapshot finished" };

/** The top of every page: what it is, one line on what it is for, and the page's main action. */
export function PageHeader({ title, lead, action }: { title: string; lead?: ReactNode; action?: ReactNode }) {
	return (
		<div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-4">
			<div className="min-w-0 max-w-2xl">
				<h1 className="app-h text-2xl font-medium tracking-tight">{title}</h1>
				{lead && <p className="mt-1.5 text-[15px] leading-relaxed text-neutral-400">{lead}</p>}
			</div>
			{action}
		</div>
	);
}

export function Panel({ children, className = "" }: { children: ReactNode; className?: string }) {
	return <div className={`rounded-lg border border-neutral-800 ${className}`}>{children}</div>;
}

export function SectionTitle({ children, aside, id }: { children: ReactNode; aside?: ReactNode; id?: string }) {
	return (
		<div className="flex items-center justify-between gap-4">
			<h2 id={id} className="app-h text-sm font-medium text-white">
				{children}
			</h2>
			{aside}
		</div>
	);
}

export function Problem({ children }: { children: ReactNode }) {
	return (
		<p className="rounded-lg border border-red-900 bg-red-950/40 p-4 text-sm text-red-200" role="alert">
			{children}
		</p>
	);
}

export function Notice({ children }: { children: ReactNode }) {
	return (
		<p className="rounded-lg border border-neutral-800 bg-neutral-950 p-4 text-sm text-neutral-200" role="status">
			{children}
		</p>
	);
}

/** What a list says while it has nothing in it: what belongs here and the next thing to do. */
export function Empty({ title, children, action }: { title: string; children?: ReactNode; action?: ReactNode }) {
	return (
		<div className="rounded-lg border border-dashed border-neutral-800 px-6 py-10 text-center">
			<div className="text-base font-medium">{title}</div>
			{children && <p className="mx-auto mt-1.5 max-w-md text-sm leading-relaxed text-neutral-400">{children}</p>}
			{action && <div className="mt-5 flex justify-center">{action}</div>}
		</div>
	);
}

export function Loading({ label = "Loading…" }: { label?: string }) {
	return (
		<div className="py-16 text-center text-sm text-neutral-500" role="status">
			{label}
		</div>
	);
}

export function Meter({ value, label }: { value: number; label: string }) {
	const pct = Math.max(0, Math.min(100, value));
	return (
		<div
			className="h-1.5 overflow-hidden rounded-full bg-neutral-800"
			role="progressbar"
			aria-valuenow={Math.round(pct)}
			aria-valuemin={0}
			aria-valuemax={100}
			aria-label={label}
		>
			<div className="h-full rounded-full bg-white" style={{ width: `${pct}%` }} />
		</div>
	);
}

export function Stat({ label, value, unit, note, children }: { label: string; value: ReactNode; unit?: ReactNode; note?: ReactNode; children?: ReactNode }) {
	return (
		<div className="bg-black p-5">
			<div className="text-[13px] text-neutral-400">{label}</div>
			<div className="mt-2 text-[28px] font-medium leading-none tracking-tight tabular-nums">
				{value}
				{unit && <span className="ml-1.5 text-sm font-normal tracking-normal text-neutral-500">{unit}</span>}
			</div>
			{children && <div className="mt-3.5">{children}</div>}
			{note && <div className="mt-2 text-[13px] text-neutral-500">{note}</div>}
		</div>
	);
}

/** Stats side by side, with hairlines between them. */
export function StatGrid({ children, cols = "sm:grid-cols-3" }: { children: ReactNode; cols?: string }) {
	return <div className={`grid gap-px overflow-hidden rounded-lg border border-neutral-800 bg-neutral-800 ${cols}`}>{children}</div>;
}

export function Copy({ text, label = "Copy" }: { text: string; label?: string }) {
	const [done, setDone] = useState(false);
	return (
		<button
			type="button"
			onClick={async () => {
				await navigator.clipboard.writeText(text);
				setDone(true);
				setTimeout(() => setDone(false), 1500);
			}}
			className={BTN.small}
		>
			{done ? <Check size={14} aria-hidden="true" /> : <CopyIcon size={14} aria-hidden="true" />}
			{done ? "Copied" : label}
		</button>
	);
}

/** A command or a key, with a button to copy it. */
export function Snippet({ title, code, note }: { title: string; code: string; note?: ReactNode }) {
	return (
		<Panel>
			<div className="flex items-center justify-between gap-3 border-b border-neutral-900 py-2 pl-4 pr-2 text-[13px] text-neutral-400">
				{title}
				<Copy text={code} />
			</div>
			<pre className="overflow-x-auto p-4 font-mono text-[13px] leading-relaxed text-neutral-100">{code}</pre>
			{note && <p className="border-t border-neutral-900 px-4 py-3 text-[13px] leading-relaxed text-neutral-400">{note}</p>}
		</Panel>
	);
}

/** A window over the page for one small job. Closes on Escape and on a click outside it. */
export function Modal({
	open,
	onOpenChange,
	title,
	lead,
	children
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	title: string;
	lead?: ReactNode;
	children: ReactNode;
}) {
	return (
		<Dialog.Root open={open} onOpenChange={onOpenChange}>
			<Dialog.Portal>
				<Dialog.Overlay className="fixed inset-0 z-40 bg-black/70 backdrop-blur-[2px]" />
				<Dialog.Content
					aria-describedby={undefined}
					className="fixed inset-x-0 bottom-0 z-50 max-h-[92dvh] overflow-y-auto rounded-t-xl border border-neutral-800 bg-neutral-950 p-5 font-sans text-white shadow-2xl focus:outline-none sm:inset-x-auto sm:bottom-auto sm:left-1/2 sm:top-[12vh] sm:w-[520px] sm:max-w-[calc(100vw-2rem)] sm:-translate-x-1/2 sm:rounded-xl sm:p-6"
				>
					<div className="flex items-start justify-between gap-4">
						<div className="min-w-0">
							<Dialog.Title className="app-h text-lg font-medium tracking-tight">{title}</Dialog.Title>
							{lead && <p className="mt-1 text-sm leading-relaxed text-neutral-400">{lead}</p>}
						</div>
						<Dialog.Close className="-mr-1.5 -mt-1 rounded-md p-1.5 text-neutral-400 hover:bg-neutral-900 hover:text-white" aria-label="Close">
							<X size={18} aria-hidden="true" />
						</Dialog.Close>
					</div>
					<div className="mt-5">{children}</div>
				</Dialog.Content>
			</Dialog.Portal>
		</Dialog.Root>
	);
}

/** A row's destructive button: the first press asks, the second does it. */
export function ConfirmButtons({
	asking,
	busy,
	label,
	confirmLabel,
	busyLabel,
	onAsk,
	onConfirm,
	onCancel,
	disabled
}: {
	asking: boolean;
	busy: boolean;
	label: string;
	confirmLabel: string;
	busyLabel: string;
	onAsk: () => void;
	onConfirm: () => void;
	onCancel: () => void;
	disabled?: boolean;
}) {
	if (!asking)
		return (
			<button type="button" onClick={onAsk} className={BTN.small}>
				{label}
			</button>
		);
	return (
		<div className="flex shrink-0 gap-2">
			<button type="button" disabled={disabled} onClick={onConfirm} className={BTN.danger}>
				{busy ? busyLabel : confirmLabel}
			</button>
			<button type="button" onClick={onCancel} className={BTN.small}>
				Keep
			</button>
		</div>
	);
}

/** One bar a day for the last 14 days. */
export function DayBars({ days, of, unit }: { days: ActivityDay[]; of: "minutes" | "sessions"; unit: string }) {
	const peak = Math.max(0, ...days.map((d) => d[of]));
	return (
		<div>
			<div className="flex h-28 items-end gap-1.5" role="img" aria-label={`${unit} a day: ${days.map((d) => `${d.day} ${d[of]}`).join(", ")}`}>
				{days.map((d) => (
					<div key={d.day} className="flex h-full flex-1 items-end justify-center" title={`${shortDay(d.day)}: ${d[of]} ${unit}`}>
						<div
							className={`w-full max-w-8 rounded-sm ${d[of] ? "bg-white" : "bg-neutral-800"}`}
							style={{ height: d[of] && peak ? `${Math.max(4, (d[of] / peak) * 100)}%` : 2 }}
						/>
					</div>
				))}
			</div>
			<div className="mt-2.5 flex justify-between text-xs text-neutral-500">
				<span>{days.length ? shortDay(days[0].day) : ""}</span>
				<span>
					most in a day: {peak} {unit}
				</span>
				<span>Today</span>
			</div>
		</div>
	);
}

export function Pill({ children, strong }: { children: ReactNode; strong?: boolean }) {
	return (
		<span
			className={`inline-flex items-center rounded px-1.5 py-0.5 text-xs font-medium ${strong ? "bg-white text-black" : "border border-neutral-800 text-neutral-300"}`}
		>
			{children}
		</span>
	);
}

/** Sessions as a table: when, where, which key, how long, how it ended. `who` adds the account column the admin sees. */
const VIA: Record<string, string> = { mcp: "MCP", api: "API", demo: "Demo" };
export const via = (s: Pick<SessionRow, "via">) => VIA[s.via ?? ""] ?? "—";

/** The colour of each outcome's dot. */
const OUTCOME_DOT: Record<string, string> = {
	Worked: "bg-emerald-400",
	Blocked: "bg-red-400",
	Errors: "bg-amber-400",
	"Handed off": "bg-amber-400",
	"Opened only": "bg-neutral-500"
};

/** How a session went, as a dot and a word; its reason shows on hover. */
export function Outcome({ outcome, open, reason }: { outcome?: SessionOutcome | null; open?: boolean; reason?: boolean }) {
	if (!outcome) return <span className="text-neutral-600">{open ? "Running" : "—"}</span>;
	return (
		<span className="inline-flex items-center gap-2" title={outcome.detail ?? undefined}>
			<span className={`h-1.5 w-1.5 shrink-0 rounded-full ${OUTCOME_DOT[outcome.label] ?? "bg-neutral-500"}`} aria-hidden="true" />
			<span className={outcome.label === "Blocked" ? "text-red-300" : "text-neutral-300"}>{outcome.label}</span>
			{reason && outcome.detail && <span className="text-neutral-500">{outcome.detail}</span>}
		</span>
	);
}

/** The address a session opened, linked to the page when it is a web address. */
function SessionUrl({ url }: { url: string }) {
	const text = url.replace(/^https?:\/\//, "");
	let web = false;
	try {
		const u = new URL(url);
		web = u.protocol === "http:" || u.protocol === "https:";
	} catch {}
	if (!web) return <>{text}</>;
	return (
		<a href={url} target="_blank" rel="noopener noreferrer" className="hover:underline hover:underline-offset-2">
			{text}
		</a>
	);
}

export function SessionTable({ sessions, who, href }: { sessions: (SessionRow & { email?: string | null })[]; who?: boolean; href?: (s: SessionRow) => string }) {
	const navigate = useNavigate();
	/** Only admin lists say whose session it is, so `who` also picks admin's wording. */
	const ended = who ? ADMIN_ENDED : ENDED;
	/** The whole row opens the session's own page; a link inside it (the address) still does its own thing. */
	const open = (s: SessionRow) => (e: MouseEvent) => {
		if (!href || (e.target as HTMLElement).closest("a")) return;
		if (e.metaKey || e.ctrlKey) window.open(href(s), "_blank");
		else navigate(href(s));
	};
	return (
		<>
		{/* Phones: each session as two lines. */}
		<Panel className="sm:hidden">
			<ul className="divide-y divide-neutral-900" aria-label="Sessions">
				{sessions.map((s) => (
					<li key={s.id} className={`px-4 py-3 ${href ? "cursor-pointer hover:bg-neutral-900/60" : ""}`} onClick={open(s)}>
						<div className="flex items-center justify-between gap-3">
							<span className="min-w-0 truncate font-mono text-[13px]"><SessionUrl url={s.url} /></span>
							{s.open ? <Pill strong>Open now</Pill> : <span className="shrink-0 text-[13px] tabular-nums text-neutral-300">{length(s.seconds)}</span>}
						</div>
						<div className="mt-1 truncate text-[13px] text-neutral-500">
							{when(s.started_at)} · {who ? (s.via === "demo" ? "Homepage demo" : (s.email ?? `key "${s.key_name ?? "deleted"}"`)) : (s.key_name ?? "deleted key")}
							{who && ` · ${via(s)}`}
							{!s.open && ` · ${ended[s.end_reason ?? ""] ?? s.end_reason ?? ""}`}
						</div>
						{s.outcome && <div className="mt-1 text-[13px]"><Outcome outcome={s.outcome} /></div>}
					</li>
				))}
			</ul>
		</Panel>
		<Panel className="hidden overflow-x-auto sm:block">
			<table className="w-full text-sm">
				<thead className="border-b border-neutral-800">
					<tr>
						<th className={TH}>Started</th>
						{who && <th className={TH}>Account</th>}
						<th className={TH}>Opened on</th>
						{who && <th className={TH}>Via</th>}
						{!who && <th className={`${TH} hidden md:table-cell`}>Key</th>}
						<th className={`${TH} text-right`}>Length</th>
						<th className={TH}>Outcome</th>
						<th className={TH}>Ended</th>
					</tr>
				</thead>
				<tbody className="divide-y divide-neutral-900">
					{sessions.map((s) => (
						<tr key={s.id} className={href ? "cursor-pointer hover:bg-neutral-900/60" : undefined} onClick={open(s)}>
							<td className={`${TD} text-neutral-400`}>{when(s.started_at)}</td>
							{who && <td className={TD}>{s.via === "demo" ? <span className="text-neutral-500">Homepage demo</span> : (s.email ?? <span className="text-neutral-500">key "{s.key_name ?? "deleted"}"</span>)}</td>}
							<td className={`${TD} max-w-[220px] truncate font-mono text-[13px] sm:max-w-[360px]`} title={s.url}>
								<SessionUrl url={s.url} />
							</td>
							{who && <td className={`${TD} text-neutral-400`}>{via(s)}</td>}
							{!who && <td className={`${TD} hidden text-neutral-400 md:table-cell`}>{s.key_name ?? "deleted key"}</td>}
							<td className={`${TD} text-right tabular-nums`}>{length(s.seconds)}</td>
							<td className={TD}>
								{href ? (
									<Link to={href(s)} className="hover:underline hover:underline-offset-2" onClick={(e) => e.stopPropagation()}>
										<Outcome outcome={s.outcome} open={s.open} />
									</Link>
								) : (
									<Outcome outcome={s.outcome} open={s.open} />
								)}
							</td>
							<td className={TD}>{s.open ? <Pill strong>Open now</Pill> : <span className="text-neutral-400">{ended[s.end_reason ?? ""] ?? s.end_reason ?? ""}</span>}</td>
						</tr>
					))}
				</tbody>
			</table>
		</Panel>
		</>
	);
}
