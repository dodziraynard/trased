import posthog from "posthog-js";
import { getConsent } from "./consent";

// Project tokens are public; baked in since the Docker build has no .env.
// Trased reports to the same PostHog project as Kario, told apart by `site`.
const PROJECT_TOKEN = "phc_ukXRddkAszWKovgR2wYKorkK8tBw4gGza4WRCCf7pcvf";
// Only the live site reports. A local build, a preview or a test run in a browser sends nothing,
// so tests can't put made-up visits and events into the project.
const LIVE_HOSTS = ["trased.dev", "www.trased.dev"];
export const isPostHogEnabled = typeof window !== "undefined" && LIVE_HOSTS.includes(window.location.hostname);

/** A hand-off link is a key to someone's browser, so it never leaves the page: every captured address has it taken out. */
const HANDOFF = /\/handoff\/(?:g\/)?[^\s/?#"']+/g;
export const onHandoff = () => typeof window !== "undefined" && window.location.pathname.startsWith("/handoff/");

/** A session token on its way in from a sign-in link is a key too. */
const SESSION_TOKEN = /([#?&]token=)trss_[A-Za-z0-9]+/g;

function scrub<T>(value: T, depth = 0): T {
	if (typeof value === "string") return value.replace(HANDOFF, "/handoff/[link]").replace(SESSION_TOKEN, "$1[hidden]") as T;
	if (!value || typeof value !== "object" || depth > 8) return value;
	if (Array.isArray(value)) return value.map((v) => scrub(v, depth + 1)) as T;
	// Dates and the like pass through as they are.
	if (Object.getPrototypeOf(value) !== Object.prototype) return value;
	const out: Record<string, unknown> = {};
	for (const [k, v] of Object.entries(value)) out[k] = scrub(v, depth + 1);
	return out as T;
}

/** Pages whose address carries a key when they load. */
const keyed = () => typeof window !== "undefined" && (onHandoff() || window.location.pathname.startsWith("/auth/"));

/** What is watched on a page where a person types a password into someone else's site: nothing but that the page was opened. */
const QUIET = new Set(["$autocapture", "$rageclick", "$dead_click", "$snapshot", "$copy_autocapture", "$heatmap", "$$heatmap"]);

if (isPostHogEnabled) {
	posthog.init(PROJECT_TOKEN, {
		// The flags request carries the address the visit began at and passes through no filter, so a visit that begins on a keyed page makes none. The site uses no flags.
		advanced_disable_flags: keyed(),
		autocapture: !onHandoff(),
		disable_session_recording: onHandoff(),
		before_send: (event) => {
			if (!event) return event;
			if (onHandoff() && QUIET.has(event.event)) return null;
			return scrub(event);
		},
		api_host: "https://r.karioai.com",
		ui_host: "https://eu.posthog.com",
		defaults: "2026-01-30",
		// Nothing is written to cookies or localStorage until the visitor accepts the banner.
		persistence: getConsent() === "granted" ? "localStorage+cookie" : "memory",
		// Dev-server noise (HMR, half-edited modules) would swamp the real issues.
		capture_exceptions: import.meta.env.PROD && {
			capture_unhandled_errors: true,
			capture_unhandled_rejections: true,
			capture_console_errors: false
		}
	});
	posthog.register({ site: "trased" });
}

/** A product-analytics event; a no-op during prerendering. */
export function capture(event: string, props?: Record<string, unknown>) {
	if (isPostHogEnabled) posthog.capture(event, props);
}

/** Turns recording, click capture and heatmaps off for a page, and back on when it is left. */
export function quiet(on: boolean) {
	if (!isPostHogEnabled) return;
	posthog.set_config({ autocapture: !on, disable_session_recording: on, enable_heatmaps: !on, capture_dead_clicks: !on });
	if (on) posthog.stopSessionRecording();
}

export default posthog;
