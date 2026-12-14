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
