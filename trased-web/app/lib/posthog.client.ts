import posthog from "posthog-js";

// Project tokens are public; baked in since the Docker build has no .env.
// Trased reports to the same PostHog project as Kario, told apart by `site`.
const PROJECT_TOKEN = "phc_ukXRddkAszWKovgR2wYKorkK8tBw4gGza4WRCCf7pcvf";
export const isPostHogEnabled = typeof window !== "undefined";

if (isPostHogEnabled) {
	posthog.init(PROJECT_TOKEN, {
		api_host: "https://r.karioai.com",
		ui_host: "https://eu.posthog.com",
		defaults: "2026-01-30",
		// The site has no cookie banner, so nothing is written to cookies or localStorage.
		persistence: "memory",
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

export default posthog;
