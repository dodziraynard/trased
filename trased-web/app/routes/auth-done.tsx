import { useEffect } from "react";
import type { MetaFunction } from "react-router";
import { useNavigate } from "react-router";
import { returnPath, setSession } from "~/lib/api";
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
			// Someone who came from a hand-off link goes back to it.
			navigate(returnPath(true) ?? "/dashboard", { replace: true });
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
