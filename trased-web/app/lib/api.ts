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

/** Remembers a hand-off page to come back to once signed in. Nothing else is ever remembered, so a link can't send a visitor elsewhere. */
export function setReturnPath(path: string | null) {
	try {
		if (path && /^\/handoff\/[0-9a-f]{64}$/.test(path)) localStorage.setItem(RETURN, JSON.stringify({ path, at: Date.now() }));
		else localStorage.removeItem(RETURN);
	} catch {
		// Without it they land on the dashboard and open the link again.
	}
}

/** The hand-off page a sign-in should return to, if one was remembered in the last fifteen minutes. */
export function returnPath(take = false): string | null {
	try {
		const kept = JSON.parse(localStorage.getItem(RETURN) ?? "null");
		if (take) localStorage.removeItem(RETURN);
		if (kept && typeof kept.path === "string" && /^\/handoff\/[0-9a-f]{64}$/.test(kept.path) && Date.now() - kept.at < 15 * 60 * 1000)
			return kept.path;
	} catch {
		// Fall through to the dashboard.
	}
	return null;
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
	is_admin?: boolean;
	plan: Plan;
	usage: { minutes_used: number; minutes_included: number; browsers_open: number };
	billing: { available: boolean; subscribed: boolean };
};
export type Key = { id: string; name: string; created_at: string };
export type SavedLogin = { site: string; username: string; source: string; created_at: string; last_used_at: string | null };
export type SavedProfile = { name: string; cookies: number; created_at: string; updated_at: string; credentials: SavedLogin[] };
