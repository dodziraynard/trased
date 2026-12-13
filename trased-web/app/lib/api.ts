/** The Trased API. The site is static, so the browser calls it directly. */
export const API = "https://api.trased.dev";

/** Adds an address to the waitlist. Throws when the API does not accept it. */
export async function joinWaitlist(email: string, source: string): Promise<void> {
	const res = await fetch(`${API}/v1/waitlist`, {
		method: "POST",
		headers: { "Content-Type": "application/json" },
		body: JSON.stringify({ email, source })
	});
	if (!res.ok) throw new Error(`waitlist: ${res.status}`);
}
