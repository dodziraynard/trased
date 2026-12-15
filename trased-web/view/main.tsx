// The hand-off, shown inside a conversation. A chat app that renders MCP Apps mounts this document in a
// sandboxed frame when the agent calls `handoff`. It starts as a card; one press and it becomes the agent's
// browser, the same screen as the page at /handoff/<link>.
//
// How it gets in: the tool result names the hand-off. The view then asks Trased, through the chat app and
// with the connector's own key, for a pass that opens that one hand-off once. The agent never sees the pass.
import { App, applyDocumentTheme, applyHostStyleVariables, type McpUiHostContext } from "@modelcontextprotocol/ext-apps/app-with-deps";
import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { HandoffScreen, type Opening } from "../app/components/handoff-screen";
import "./view.css";

/** What the `handoff` tool's result says about the hand-off this view is for. */
type Named = { id: string; session_id: string; status?: string; link?: string | null; guest?: boolean };
/** How the hand-off stands, as Trased tells the view. */
type Standing = {
	status: string;
	reason?: string;
	live?: boolean;
	opened?: boolean;
	told?: boolean;
	ticket?: string;
	ws?: string;
};

const ENDED: Record<string, string> = {
	done: "All done. Your agent has the browser back.",
	cancelled: "Cancelled. Your agent has been told you stopped.",
	expired: "Time ran out, and the browser went back to your agent.",
	"session closed": "Your agent closed this browser session.",
	ended: "This hand-off has ended."
};

const app = new App({ name: "Trased hand-off", version: "1.0.0" }, { availableDisplayModes: ["inline", "fullscreen"] });

function named(result: { structuredContent?: unknown } | undefined): Named | null {
	const h = (result?.structuredContent as { handoff?: Named } | undefined)?.handoff;
	return h && typeof h.id === "string" && typeof h.session_id === "string" ? h : null;
}

function View() {
	const [connected, setConnected] = useState(false);
	const [context, setContext] = useState<McpUiHostContext>({});
	const [handoff, setHandoff] = useState<Named | null>(null);
	// Whether the tool's result has arrived at all. A host that sends none leaves the card pointing at the link.
	const [told, setTold] = useState(false);
	const [standing, setStanding] = useState<Standing | null>(null);
	const [stage, setStage] = useState<"card" | "live" | "over">("card");
	const [outcome, setOutcome] = useState("");
	const [busy, setBusy] = useState(false);
	const [unheard, setUnheard] = useState(false);
	const [nudged, setNudged] = useState(false);
	// Why the browser did not come up, shown on the card it fell back to.
	const [notice, setNotice] = useState("");
	const current = useRef<Named | null>(null);
	current.current = handoff;

	// Meet the chat app, and take its colours and what it says about the room there is.
	useEffect(() => {
		const take = (c: McpUiHostContext) => {
			setContext((was) => ({ ...was, ...c }));
			if (c.theme) applyDocumentTheme(c.theme);
			if (c.styles?.variables) applyHostStyleVariables(c.styles.variables);
		};
		app.addEventListener("toolresult", (result) => {
			setTold(true);
			const h = named(result);
			if (h) setHandoff(h);
		});
		app.addEventListener("hostcontextchanged", take);
		app.onteardown = async () => ({});
		app.connect()
			.then(() => {
				take(app.getHostContext() ?? {});
				setConnected(true);
			})
			.catch(() => setConnected(true));
		// A result that never comes: stop waiting for it.
		const patience = window.setTimeout(() => setTold(true), 8000);
		return () => window.clearTimeout(patience);
	}, []);

	/** Asks Trased how the hand-off stands. With `open`, also for a pass into the browser. */
	const ask = async (open: boolean): Promise<Standing | null> => {
		const h = current.current;
		if (!h) return null;
		try {
			const result = await app.callServerTool({ name: "handoff_view", arguments: { session_id: h.session_id, handoff_id: h.id, open } });
			const s = result.structuredContent as Standing | undefined;
			return !result.isError && s && typeof s.status === "string" ? s : null;
		} catch {
			return null;
		}
	};

	// How things stand, on arrival and every so often while the card waits: the person may have used the link instead.
	useEffect(() => {
		if (!handoff || stage !== "card") return;
		let gone = false;
		const look = () =>
			document.visibilityState === "visible" &&
			ask(false).then((s) => {
				if (!gone && s) setStanding(s);
			});
		look();
		const again = window.setInterval(look, 15000);
		return () => {
			gone = true;
			window.clearInterval(again);
		};
	}, [handoff?.id, stage]);

	const fullscreen = context.displayMode === "fullscreen";
	const canFill = (context.availableDisplayModes ?? []).includes("fullscreen");

	/** The press that brings the browser up. The room is made first, so the page is laid out for the size it will have. */
	const openBrowser = async () => {
		setNotice("");
		setBusy(true);
		if (canFill && !fullscreen) {
			try {
				const got = await app.requestDisplayMode({ mode: "fullscreen" });
				setContext((was) => ({ ...was, displayMode: got.mode }));
				// The frame takes a moment to reach its new size.
				await new Promise((r) => window.setTimeout(r, 250));
			} catch {
				// It stays where it is, which works too.
			}
		}
		setBusy(false);
		setStage("live");
	};

	/** The way in for the screen: a pass, asked for at the moment of connecting, used once. */
	const open = async (): Promise<Opening> => {
		let s = await ask(true);
		// The service restarting leaves a few seconds with nobody to ask: ask again before giving up.
		for (let tries = 1; !s && tries <= 3; tries++) {
			await new Promise((r) => window.setTimeout(r, 1000 * tries));
			s = await ask(true);
		}
		if (s) setStanding(s);
		if (s?.status === "waiting" && s.ticket && s.ws) return { url: s.ws, hello: { ticket: s.ticket } };
		// No way in: back to the card, which says why and still offers the link.
		const why = !s
			? "The browser could not be reached from here. The link opens it in a new tab."
			: s.status !== "waiting"
				? ""
				: s.live
					? "The browser is open in another window right now."
					: "The browser can't be shown here. The link opens it in a new tab.";
		setNotice(why);
		setStage("card");
		leaveFullscreen();
		throw { message: why };
	};

	const leaveFullscreen = () => {
		if (context.displayMode === "fullscreen")
			app.requestDisplayMode({ mode: "inline" })
				.then((got) => setContext((was) => ({ ...was, displayMode: got.mode })))
				.catch(() => {});
	};

	const ended = (how: string) => {
		setOutcome(how);
		setStage("over");
		leaveFullscreen();
		// The agent reads this with whatever is said next, whether or not it was waiting.
		app.updateModelContext({ content: [{ type: "text", text: `The person finished the hand-off ${current.current?.id ?? ""} in the browser view: ${how}.` }] }).catch(() => {});
		// An agent that was waiting has heard by now. One that had stopped waiting needs a word from the person.
		window.setTimeout(() => {
			ask(false).then((s) => {
				if (s && s.told === false && how === "done") setUnheard(true);
			});
		}, 4000);
	};

	const tellAgent = () => {
		setNudged(true);
		app.sendMessage({ role: "user", content: [{ type: "text", text: "I've finished in the browser. Carry on." }] }).catch(() => {});
	};

	if (stage === "live" && handoff) {
		const room = context.containerDimensions as { height?: number; maxHeight?: number } | undefined;
		const insets = context.safeAreaInsets ?? { top: 0, right: 0, bottom: 0, left: 0 };
		// Full screen takes the frame's whole height. In the conversation it is a fixed, comfortable box, never taller than the app allows.
		const height = fullscreen || typeof room?.height === "number" ? "100dvh" : `${Math.max(420, Math.min(640, room?.maxHeight ?? 640))}px`;
		return (
			<div style={{ position: "relative", height, background: "#000" }} data-view="live">
				<div style={{ position: "absolute", top: insets.top, right: insets.right, bottom: insets.bottom, left: insets.left }}>
					<HandoffScreen key={handoff.id} open={open} fill="parent" where="chat" onEnded={ended} />
				</div>
			</div>
		);
	}

	const status = stage === "over" ? outcome : (standing?.status ?? handoff?.status ?? "waiting");
	const waiting = stage === "card" && status === "waiting";
	const elsewhere = waiting && standing?.live === true;
	const link = handoff?.link ?? null;

	return (
		<div className="card" data-view={stage} data-status={status}>
			{!connected || (!handoff && !told) ? (
				<p className="quiet" role="status">
					Getting your agent's browser ready…
				</p>
			) : !handoff ? (
				<>
					<h1>Your agent needs you</h1>
					<p>Use the link your agent gave you in this conversation to open its browser.</p>
				</>
			) : handoff.guest && waiting ? (
				<>
					<h1>A link for someone else</h1>
					<p data-testid="card-guest">Your agent made a link for another person to do this step. It opens for whoever uses it first, so pass it on unopened.</p>
				</>
			) : waiting ? (
				<>
					<h1>Your agent needs you</h1>
					<p data-testid="card-reason">{standing?.reason || "There is a step in its browser that only you can do."}</p>
					<p className="quiet" data-testid="card-note">
						{notice || (elsewhere ? "The browser is open in another window right now." : "Your agent can't see what you type.")}
					</p>
					<div className="actions">
						<button type="button" className="primary" onClick={openBrowser} disabled={busy} data-testid="open-browser">
							Open the browser
						</button>
						{link && (
							<button type="button" onClick={() => app.openLink({ url: link }).catch(() => {})} data-testid="open-tab">
								Open in a new tab
							</button>
						)}
					</div>
				</>
			) : (
				<>
					<p role="status" data-testid="card-ended">
						{ENDED[status] ?? ENDED.ended}
					</p>
					{unheard && !nudged && (
						<div className="actions">
							<button type="button" className="primary" onClick={tellAgent} data-testid="tell-agent">
								Tell your agent you're done
							</button>
						</div>
					)}
				</>
			)}
		</div>
	);
}

createRoot(document.getElementById("root")!).render(<View />);
