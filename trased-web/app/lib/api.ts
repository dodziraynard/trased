/** The Trased API. The site is static, so the browser calls it directly. */
export const API: string = import.meta.env.VITE_API_URL ?? "https://api.trased.dev";

const SESSION = "trased_session";
const PLAN = "trased_plan";

/** The signed-in session token, if there is one. */
export function session(): string | null {
	try {
		return localStorage.getItem(SESSION);
	} catch {
		return null;
	}
}

export function setSession(token: string | null) {
	try {
		if (token) localStorage.setItem(SESSION, token);
		else localStorage.removeItem(SESSION);
	} catch {
		// Private mode with storage off: the visitor stays signed out.
	}
}

/** The paid plan someone picked on the pricing table before signing in. */
export function pendingPlan(take = false): string | null {
	try {
		const plan = sessionStorage.getItem(PLAN);
		if (take) sessionStorage.removeItem(PLAN);
		return plan;
	} catch {
		return null;
	}
}

export function setPendingPlan(plan: string | null) {
	try {
		if (plan === "starter" || plan === "pro") sessionStorage.setItem(PLAN, plan);
	} catch {
		// Without it they land on the dashboard and upgrade from there.
	}
}

const RETURN = "trased_return";

const RETURN_HANDOFF = "trased_return_handoff";

/** Remembers a hand-off page to come back to once signed in. Nothing else is ever remembered, so a link can't send a visitor elsewhere. */
export function setReturnPath(path: string | null) {
	try {
		if (path && /^\/handoff\/[0-9a-f]{64}$/.test(path)) localStorage.setItem(RETURN_HANDOFF, JSON.stringify({ path, at: Date.now() }));
		else localStorage.removeItem(RETURN_HANDOFF);
	} catch {
		// Without it they land on the dashboard and open the link again.
	}
}

/** The hand-off page a sign-in should return to, if one was remembered in the last fifteen minutes. */
export function returnPath(take = false): string | null {
	try {
		const kept = JSON.parse(localStorage.getItem(RETURN_HANDOFF) ?? "null");
		if (take) localStorage.removeItem(RETURN_HANDOFF);
		if (kept && typeof kept.path === "string" && /^\/handoff\/[0-9a-f]{64}$/.test(kept.path) && Date.now() - kept.at < 15 * 60 * 1000)
			return kept.path;
	} catch {
		// Fall through to the dashboard.
	}
	return null;
}

/** A page of the signed-in app, with nothing in the address that could lead anywhere else. */
const APP_PATH = /^\/(dashboard|vault|admin)(\/[a-z0-9-]+)*(\?[^#]*)?$/;

/** Remembers the page of the app someone opened while signed out, so signing in lands them back on it. */
export function setReturn(path: string | null) {
	try {
		if (path && APP_PATH.test(path) && path.length < 600) localStorage.setItem(RETURN, path);
		else localStorage.removeItem(RETURN);
	} catch {
		// Without it they land on the dashboard.
	}
}

/** Where to go after signing in: the hand-off or the page that was waiting, or the dashboard. */
export function takeReturn(): string {
	const handoff = returnPath(true);
	if (handoff) return handoff;
	try {
		const path = localStorage.getItem(RETURN);
		localStorage.removeItem(RETURN);
		if (path && APP_PATH.test(path)) return path;
	} catch {
		// Storage is off.
	}
	return "/dashboard";
}

export class ApiError extends Error {
	constructor(
		public status: number,
		message: string
	) {
		super(message);
	}
}

/** A call to the API as the signed-in user. Throws ApiError with the API's own words. */
export async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
	const token = session();
	const res = await fetch(`${API}${path}`, {
		method,
		headers: {
			...(body !== undefined ? { "Content-Type": "application/json" } : {}),
			...(token ? { Authorization: `Bearer ${token}` } : {})
		},
		body: body !== undefined ? JSON.stringify(body) : undefined
	});
	if (res.status === 204) return undefined as T;
	const data = await res.json().catch(() => ({}));
	if (!res.ok) throw new ApiError(res.status, data.error ?? data.message ?? "Something went wrong. Try again.");
	return data as T;
}

/** Emails a one-time sign-in link. New addresses get an account when they use it. */
export async function sendSignInLink(email: string): Promise<void> {
	await call("POST", "/api/auth/email/request-link", { email });
}

export type Plan = { id: string; name: string; price: number; minutes: number; browsers: number };
export type Account = {
	email: string;
	name: string;
	created_at?: string | null;
	is_admin?: boolean;
	plan: Plan;
	usage: { minutes_used: number; minutes_included: number; browsers_open: number };
	billing: { available: boolean; subscribed: boolean };
};
export type Key = { id: string; name: string; created_at: string; last_used_at?: string | null };
/** One browser session an account opened. */
export type SessionRow = {
	id: string;
	url: string;
	started_at: string;
	seconds: number;
	open: boolean;
	end_reason: string | null;
	/** How the session was asked for; null for sessions from before this was kept. */
	via?: "mcp" | "api" | "demo" | null;
	key_name: string | null;
	/** How it went, from its recorded steps; null when none were recorded. */
	outcome?: SessionOutcome | null;
};
export type SessionOutcome = { label: "Worked" | "Blocked" | "Errors" | "Handed off" | "Opened only" | string; detail: string | null };
/** One recorded step of a session: never what a page said or what was typed. */
export type SessionEvent = { id: number; at: string; kind: string; page: string | null; result: string; status: number | null; detail: string | null };
export type ActivityDay = { day: string; sessions: number; minutes: number };
export type Activity = { total_sessions: number; days: ActivityDay[]; sessions: SessionRow[] };
export type SavedProfile = { name: string; cookies: number; created_at: string; updated_at: string };
/** An API key seen as the agent that holds it, with the apps connected through it. */
export type Agent = { id: string; name: string; apps: string[] };
/** A login in the vault. Its password is never sent to the page. */
export type VaultLogin = {
	site: string;
	username: string;
	source: string;
	created_at: string;
	last_used_at: string | null;
	last_used_by: { id: string; name: string } | null;
	/** The ids of the keys that may sign in with it. */
	access: string[];
};
export type VaultView = { logins: VaultLogin[]; agents: Agent[]; enabled: boolean };
