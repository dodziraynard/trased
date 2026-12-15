/**
 * Cookie consent. Until the visitor accepts the banner, PostHog keeps its visitor id in memory only,
 * so each page load counts as a new visit. Once they accept, it keeps the id in a cookie and local storage.
 */

import posthog from "posthog-js";

const CONSENT_KEY = "trased_cookie_consent";
/** Dispatched on `window` to reopen the banner, from the footer's "Cookie settings". */
export const OPEN_COOKIE_SETTINGS = "trased:cookie-settings";

export type Consent = "granted" | "denied";

export function getConsent(): Consent | null {
	try {
		const v = localStorage.getItem(CONSENT_KEY);
		return v === "granted" || v === "denied" ? v : null;
	} catch {
		return null;
	}
}

export function setConsent(consent: Consent, analyticsOn: boolean): void {
	try {
		localStorage.setItem(CONSENT_KEY, consent);
	} catch {
		// Storage blocked: the choice holds for this page only.
	}
	if (analyticsOn) posthog.set_config({ persistence: consent === "granted" ? "localStorage+cookie" : "memory" });
}

export function openCookieSettings(): void {
	window.dispatchEvent(new Event(OPEN_COOKIE_SETTINGS));
}
