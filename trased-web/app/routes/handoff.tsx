import { useEffect } from "react";
import type { MetaFunction } from "react-router";
import { useNavigate, useParams } from "react-router";
import { HandoffScreen, type Opening } from "~/components/handoff-screen";
import { API, session, setReturnPath, setSession } from "~/lib/api";
import { capture, quiet } from "~/lib/posthog.client";

export const meta: MetaFunction = () => [
	{ title: "Your agent needs you: Trased" },
	{ name: "robots", content: "noindex, nofollow" },
	// The address of this page is a key. No site reached from here learns it.
	{ name: "referrer", content: "no-referrer" }
];

/** The page a person opens when their agent needs them: the agent's browser, in their hands for a few minutes. */
export default function Handoff() {
	const { token = "" } = useParams();
	const navigate = useNavigate();

	// Nothing on this page is recorded, and its address never reaches analytics.
	useEffect(() => {
		quiet(true);
		capture("handoff_opened");
		return () => quiet(false);
	}, []);

	/** The way in from a link: the signed-in owner of the key, named in the first message. */
	const open = (): Opening => {
		if (!/^[0-9a-f]{64}$/.test(token)) throw { message: "This link is not valid." };
		const who = session();
		if (!who) throw { signin: true };
		return { url: `${API.replace(/^http/, "ws")}/api/handoff/${token}/ws`, hello: { session: who } };
	};

	return (
		<HandoffScreen
			key={token}
			open={open}
			// Signed out: remember this page, sign in, come back.
			onSignIn={(expired) => {
				if (expired) setSession(null);
				setReturnPath(window.location.pathname);
				navigate("/login", { replace: true });
			}}
			onEnded={(outcome) => capture("handoff_ended", { outcome })}
		/>
	);
}
