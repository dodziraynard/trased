import { useEffect, useState } from "react";
import { Link } from "react-router";
import { getConsent, OPEN_COOKIE_SETTINGS, setConsent, type Consent } from "~/lib/consent";
import { isPostHogEnabled } from "~/lib/posthog.client";

/** Pages that carry a key, or that someone else's customer uses: the banner stays off them. */
const quietPage = () => window.location.pathname.startsWith("/handoff/") || window.location.pathname.startsWith("/auth/");

export default function CookieBanner() {
	const [open, setOpen] = useState(false);

	// Read after mount: storage is unavailable to the prerendered shell.
	useEffect(() => {
		setOpen(getConsent() === null && !quietPage());
		const reopen = () => setOpen(true);
		window.addEventListener(OPEN_COOKIE_SETTINGS, reopen);
		return () => window.removeEventListener(OPEN_COOKIE_SETTINGS, reopen);
	}, []);

	if (!open) return null;

	const choose = (consent: Consent) => {
		setConsent(consent, isPostHogEnabled);
		setOpen(false);
	};

	return (
		<div
			data-nosnippet
			role="dialog"
			aria-label="Cookie consent"
			className="fixed inset-x-4 bottom-4 z-50 mx-auto flex max-w-xl flex-col gap-3 rounded border border-neutral-800 bg-black p-4 text-sm text-neutral-300 shadow-2xl sm:flex-row sm:items-center"
		>
			<p className="m-0 flex-1 leading-relaxed">
				By using this site, you agree to our use of analytics cookies. No ads, and we never sell your data.{" "}
				<Link to="/privacy-policy" className="whitespace-nowrap text-white underline underline-offset-2">
					Learn more
				</Link>
			</p>
			<button
				type="button"
				onClick={() => choose("granted")}
				className="h-9 cursor-pointer rounded bg-white px-4 text-sm font-medium whitespace-nowrap text-black hover:opacity-90"
			>
				Got it
			</button>
		</div>
	);
}
