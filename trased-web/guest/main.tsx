// The page a guest link opens: someone with no Trased account, sent here by a product they use, takes the
// browser for one step. It is the same screen as the page at /handoff/<link>, served by the API so that
// each link can say which sites may show it in a frame.
//
// How it gets in: the address carries the link. Loading the page connects to nothing and claims nothing:
// a link checker or preview that runs the page leaves it as it was. The person presses "Open the browser",
// and that browser is given a pass, which it shows from then on; any other browser is turned away.
import { useState } from "react";
import { createRoot } from "react-dom/client";
import { HandoffScreen, type Opening } from "../app/components/handoff-screen";
import "./guest.css";

/** What the server says about the link before anything connects. */
type Known = { state: "open" | "ended" | "unknown"; label: string; reason: string; site: string; origins: string[] };

const known: Known = (() => {
	try {
		const k = JSON.parse(document.querySelector('meta[name="trased-guest"]')?.getAttribute("content") ?? "");
		return {
			state: k.state,
			label: String(k.label ?? ""),
			reason: String(k.reason ?? ""),
			site: String(k.site ?? ""),
			origins: Array.isArray(k.origins) ? k.origins.map(String) : []
		};
	} catch {
		return { state: "unknown", label: "", reason: "", site: "", origins: [] };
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

/** The site the browser is on, as the start screen names it. */
function siteOf(url: string): { name: string; safe: boolean } | null {
	try {
		const u = new URL(url);
		if (u.protocol === "http:" || u.protocol === "https:") return { name: u.host, safe: u.protocol === "https:" };
	} catch {
		// Nothing to name.
	}
	return null;
}

/** What the person sees first: what this is for, and one button. Nothing connects until it is pressed. */
function Start({ onOpen }: { onOpen: () => void }) {
	const site = siteOf(known.site);
	return (
		<main className="fixed inset-0 flex flex-col bg-black font-sans text-white" data-handoff="start">
			<header className="flex h-14 shrink-0 items-center border-b border-white/10 px-4">
				<span className="truncate text-[15px] font-medium leading-5">{known.label || "Secure browser"}</span>
			</header>
			<div className="flex min-h-0 flex-1 items-center justify-center overflow-y-auto bg-neutral-950 px-6 py-8">
				<div className="w-full max-w-sm text-center">
					<p role="heading" aria-level={1} className="text-[22px] font-medium leading-7">
						{known.reason || "A step that needs you"}
					</p>
					{site && (
						<p className="mt-3 flex items-center justify-center gap-1.5 text-[15px] text-neutral-300" data-testid="start-site">
							<svg viewBox="0 0 16 16" className={`h-3.5 w-3.5 shrink-0 ${site.safe ? "text-emerald-400" : "text-amber-400"}`} fill="currentColor" aria-hidden="true">
								{site.safe ? (
									<path d="M8 1a3.5 3.5 0 0 0-3.5 3.5V6H4a1.5 1.5 0 0 0-1.5 1.5v5A1.5 1.5 0 0 0 4 14h8a1.5 1.5 0 0 0 1.5-1.5v-5A1.5 1.5 0 0 0 12 6h-.5V4.5A3.5 3.5 0 0 0 8 1Zm2 5H6V4.5a2 2 0 1 1 4 0V6Z" />
								) : (
									<path d="M8 1.5 15 14H1L8 1.5Zm-.75 4.75v4h1.5v-4h-1.5Zm0 5.25V13h1.5v-1.5h-1.5Z" />
								)}
							</svg>
							<span className="truncate">{site.name}</span>
						</p>
					)}
					<p className="mx-auto mt-3 max-w-xs text-[15px] leading-6 text-neutral-400">
						The browser opens here. You type straight into the site, and you finish by pressing Done.
					</p>
					<button
						type="button"
						onClick={onOpen}
						data-testid="start"
						className="mt-7 h-12 w-full rounded-full bg-white px-6 text-[16px] font-medium text-black active:bg-neutral-300 [@media(hover:hover)]:hover:bg-neutral-200"
					>
						Open the browser
					</button>
				</div>
			</div>
		</main>
	);
}

function Guest() {
	// A browser that has already opened this link goes straight back in.
	const [started, setStarted] = useState(pass !== null);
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
	if (!started)
		return (
			<Start
				onOpen={() => {
					setStarted(true);
				}}
			/>
		);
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

tell(known.state === "open" ? "shown" : "ended");
createRoot(document.getElementById("root")!).render(<Guest />);
