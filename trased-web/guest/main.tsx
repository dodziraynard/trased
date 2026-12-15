// The page a guest link opens: someone with no Trased account, sent here by a product they use, takes the
// browser for one step. It is the same screen as the page at /handoff/<link>, served by the API so that
// each link can say which sites may show it in a frame.
//
// How it gets in: the address carries the link. The first browser to connect is given a pass, which it
// shows from then on; a browser that comes by the same link later has none and is turned away.
import { createRoot } from "react-dom/client";
import { HandoffScreen, type Opening } from "../app/components/handoff-screen";
import "./guest.css";

/** What the server says about the link before anything connects. */
type Known = { state: "open" | "ended" | "unknown"; label: string; origins: string[] };

const known: Known = (() => {
	try {
		const k = JSON.parse(document.querySelector('meta[name="trased-guest"]')?.getAttribute("content") ?? "");
		return { state: k.state, label: String(k.label ?? ""), origins: Array.isArray(k.origins) ? k.origins.map(String) : [] };
	} catch {
		return { state: "unknown", label: "", origins: [] };
	}
})();

const link = window.location.pathname.split("/").filter(Boolean).pop() ?? "";
// The pass lives in this page. Where the browser allows it, it is also kept for this tab, so a reload comes back in.
const KEPT = `trased-guest-${link.slice(0, 16)}`;
let pass: string | null = null;
try {
	pass = window.sessionStorage.getItem(KEPT);
} catch {
	// A frame on another site may have no storage of its own. The pass in memory is enough.
}
const keep = (given: string) => {
	pass = given;
	try {
		window.sessionStorage.setItem(KEPT, given);
	} catch {
		// As above.
	}
};

/** Tells the page that frames this one how things stand. Only the sites the link named can hear it. */
const tell = (state: string) => {
	if (window.parent === window) return;
	for (const origin of known.origins) {
		try {
			window.parent.postMessage({ source: "trased", type: "handoff", state }, origin);
		} catch {
			// A site that is not the one framing this page hears nothing.
		}
	}
};

if (known.label) document.title = known.label;

function open(): Opening {
	return { url: `${window.location.origin.replace(/^http/, "ws")}/api/handoff/g/${link}/ws`, hello: pass ? { pass } : {} };
}

function Guest() {
	if (known.state !== "open") {
		return (
			<main className="fixed inset-0 flex items-center justify-center bg-black px-8 text-center font-sans text-white" data-handoff="refused">
				<div data-testid="refused">
					<p role="heading" aria-level={1} className="text-[22px] font-medium leading-7">
						{known.state === "ended" ? "This link has ended" : "This link can't be opened"}
					</p>
					<p className="mx-auto mt-2 max-w-sm text-neutral-400">
						{known.state === "ended" ? "Ask for a new link if you still need one." : "Check that you have the whole link, or ask for a new one."}
					</p>
				</div>
			</main>
		);
	}
	return (
		<HandoffScreen
			open={open}
			where="guest"
			label={known.label}
			onPass={keep}
			onLive={() => tell("opened")}
			onEnded={(outcome) => tell(outcome === "session closed" ? "closed" : outcome)}
		/>
	);
}

if (known.state !== "open") tell("ended");
createRoot(document.getElementById("root")!).render(<Guest />);
