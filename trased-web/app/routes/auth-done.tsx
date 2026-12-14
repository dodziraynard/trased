import { useEffect } from "react";
import type { MetaFunction } from "react-router";
import { useNavigate } from "react-router";
import { call, setSession, takeReturn } from "~/lib/api";
import { capture } from "~/lib/posthog.client";

export const meta: MetaFunction = () => [{ title: "Signing in: Trased" }, { name: "robots", content: "noindex" }];

/** Where the API sends the browser after a sign-in, with the session token in the URL fragment. */
export default function AuthDone() {
	const navigate = useNavigate();
	useEffect(() => {
		const token = new URLSearchParams(window.location.hash.slice(1)).get("token");
		// Take the token out of the address bar and history before anything else happens.
		window.history.replaceState(null, "", window.location.pathname);
		if (token && token.startsWith("trss_")) {
			setSession(token);
			capture("signed_in");
			// A first sign-in is a sign-up: the account was made a moment ago. Counted once, here, for the conversion goal.
			call<{ created_at?: string | null }>("GET", "/api/auth/me")
				.then((me) => {
					const made = me.created_at ? Date.parse(me.created_at) : NaN;
					if (Date.now() - made < 5 * 60 * 1000) capture("signed_up");
				})
				.catch(() => {});
			navigate(takeReturn(), { replace: true });
		} else {
			navigate("/login?error=link", { replace: true });
		}
	}, []);
	return (
		<main className="flex min-h-screen items-center justify-center bg-black font-sans text-neutral-400" role="status">
			Signing you in…
		</main>
	);
}
