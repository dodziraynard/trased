// The agent's browser in a person's hands. Three places show it: the page at /handoff/<link>, the view a
// chat app renders inside a conversation, and the page a guest link opens for someone with no account.
// All are this component, so they cannot drift apart.
// It imports nothing from the site: the in-chat view is one self-contained document.
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";

/** Where to connect, and what to say first: who is there. Never part of the address. */
export type Opening = { url: string; hello: Record<string, unknown> };
/** Why the browser can't be opened, thrown by `open`. */
export type Refusal = { signin?: boolean; message?: string };

type Props = {
	/** Asked on every attempt to connect. Throws a Refusal when there is no way in. */
	open: () => Opening | Promise<Opening>;
	/** What the screen fills: the whole window (the page), or the box it is placed in (the in-chat view). */
	fill?: "window" | "parent";
	/** Where the person is, for the words shown. A guest was sent a link by a product they use, and may know nothing of agents. */
	where?: "tab" | "chat" | "guest" | "demo";
	/** A guest link's line from whoever made it, known before connecting. */
	label?: string;
	/** A guest link's pass for this browser, given once when the link is first opened. */
	onPass?: (pass: string) => void;
	/** The browser is on screen. */
	onLive?: () => void;
	/** The person must sign in first. `expired` when a session they had is no longer good. */
	onSignIn?: (expired: boolean) => void;
	onEnded?: (outcome: string) => void;
};

/** A field on the real page, as the browser reports it, in that page's own pixels. */
type Field = {
	x: number;
	y: number;
	w: number;
	h: number;
	kind: string;
	mode: string;
	auto: string;
	secret: boolean;
	multi: boolean;
	value?: string;
};
type Phase = "connecting" | "live" | "lost" | "ended" | "refused";

const BAR = 56;
const TYPING = 60;
const KEYS = new Set([
	"Enter",
	"Tab",
	"Escape",
	"Backspace",
	"Delete",
	"ArrowLeft",
	"ArrowUp",
	"ArrowRight",
	"ArrowDown",
	"Home",
	"End",
	"PageUp",
	"PageDown"
]);

const ENDINGS: Record<"tab" | "chat" | "guest" | "demo", Record<string, [string, string]>> = {
	demo: {
		done: ["Back to the agent", "It carries on from the page you left."],
		cancelled: ["Back to the agent", "It carries on from the page you left."],
		expired: ["Time is up", "Run the demo again to keep going."],
		"session closed": ["The demo ended", "Run it again to keep going."]
	},
	guest: {
		done: ["All done", "Thank you. That was everything needed from you here."],
		cancelled: ["Cancelled", "Nothing more happens here."],
		expired: ["Time ran out", "Ask for a new link when you are ready."],
		withdrawn: ["This link was ended", "Ask for a new link if you still need one."],
		"session closed": ["This browser was closed", "Ask for a new link when you are ready."]
	},
	tab: {
		done: ["All done", "Your agent has the browser back and carries on from here. You can close this tab."],
		cancelled: ["Cancelled", "Your agent has been told you stopped. You can close this tab."],
		expired: ["Time ran out", "The browser went back to your agent. Ask it for a new link when you are ready."],
		withdrawn: ["The hand-off was taken back", "Your agent has the browser again."],
		"session closed": ["The browser was closed", "Your agent ended this browser session, so there is nothing left to take over."]
	},
	chat: {
		done: ["All done", "Your agent has the browser back and carries on from here."],
		cancelled: ["Cancelled", "Your agent has been told you stopped."],
		expired: ["Time ran out", "The browser went back to your agent. Ask it to hand over again when you are ready."],
		withdrawn: ["The hand-off was taken back", "Your agent has the browser again."],
		"session closed": ["The browser was closed", "Your agent ended this browser session, so there is nothing left to take over."]
	}
};

function host(url: string): { name: string; safe: boolean } {
	try {
		const u = new URL(url);
		if (u.protocol === "http:" || u.protocol === "https:") return { name: u.host, safe: u.protocol === "https:" };
	} catch {
		// Shown as a blank page below.
	}
	return { name: "A blank page", safe: false };
}

/** The keyboard a phone should raise for a field of this kind. */
function typingFor(f: Field | null): {
	type: string;
	inputMode: "text" | "email" | "tel" | "url" | "numeric" | "decimal" | "search";
	autoComplete: string;
} {
	const mode = (["text", "email", "tel", "url", "numeric", "decimal", "search"] as const).find((m) => m === f?.mode);
	// A code texted to this phone can be offered by its keyboard.
	const autoComplete = f?.auto.includes("one-time-code") ? "one-time-code" : "off";
	switch (f?.kind) {
		case "password":
			return { type: "password", inputMode: mode ?? "text", autoComplete: "off" };
		case "email":
			return { type: "email", inputMode: mode ?? "email", autoComplete };
		case "tel":
			return { type: "tel", inputMode: mode ?? "tel", autoComplete };
		case "url":
			return { type: "url", inputMode: mode ?? "url", autoComplete };
		case "number":
			return { type: "text", inputMode: mode ?? "decimal", autoComplete };
		default:
			return { type: "text", inputMode: mode ?? (autoComplete === "one-time-code" ? "numeric" : "text"), autoComplete };
	}
}

/** The agent's browser, in a person's hands for a few minutes. */
export function HandoffScreen({ open, fill = "window", where = "tab", label = "", onSignIn, onEnded, onPass, onLive }: Props) {
	// The latest callbacks, without reconnecting when a parent renders again.
	const given = useRef({ open, onSignIn, onEnded, onPass, onLive });
	given.current = { open, onSignIn, onEnded, onPass, onLive };
	const guest = where === "guest";

	const [phase, setPhase] = useState<Phase>("connecting");
	const [message, setMessage] = useState("");
	const [reason, setReason] = useState("");
	const [url, setUrl] = useState("");
	const [left, setLeft] = useState<number | null>(null);
	const [touch, setTouch] = useState(false);
	const [typing, setTyping] = useState<null | "field" | "keys">(null);
	const [secretField, setSecretField] = useState(false);
	// React writes an input's type on every render, so the kind chosen inside a tap is kept here too.
	const [kind, setKind] = useState(typingFor(null));
	const [attempt, setAttempt] = useState(0);
	const [whole, setWhole] = useState(false);
	// Where the keyboard leaves room, and how far the picture moves so the field being typed in stays in sight.
	const [typingTop, setTypingTop] = useState<number | null>(null);
	const [lift, setLift] = useState(0);
	const [fit, setFit] = useState({ w: 0, h: 0, k: 1 });
	// Done was pressed with a password typed and the site's own button not yet used.
	const [unsent, setUnsent] = useState(false);

	// The box for a link sent to the person, such as an emailed sign-in link: null while it is put away.
	const [link, setLink] = useState<string | null>(null);
	const [linkError, setLinkError] = useState("");

	const stage = useRef<HTMLDivElement>(null);
	const canvas = useRef<HTMLCanvasElement>(null);
	const input = useRef<HTMLInputElement>(null);
	const footer = useRef<HTMLElement>(null);
	const ws = useRef<WebSocket | null>(null);
	const view = useRef({ w: 0, h: 0 });
	const fields = useRef<Field[]>([]);
	const focused = useRef<Field | null>(null);
	const typed = useRef({ mode: null as null | "field" | "keys", field: null as Field | null, dirty: false, last: "" });
	const finger = useRef<{ id: number; x: number; y: number; at: number; moved: boolean } | null>(null);
	const pendingMove = useRef<{ t: string; p: string; x: number; y: number; held?: boolean } | null>(null);
	const over = useRef(false);
	// A password has gone into the page since it last moved on, and whether Done has already asked about it.
	const secretTyped = useRef(false);
	const askedUnsent = useRef(false);
	const again = useRef(0);
	// How many times in a row the connection has dropped and been tried again without being asked.
	const drops = useRef(0);

	const send = (m: Record<string, unknown>) => {
		if (ws.current?.readyState === WebSocket.OPEN) ws.current.send(JSON.stringify(m));
	};

	useEffect(() => {
		let gone = false;
		let socket: WebSocket | null = null;
		over.current = false;
		setPhase("connecting");
		const refused = (text: string) => {
			over.current = true;
			setMessage(text);
			setPhase("refused");
		};
		const begin = (opening: Opening) => {
		const box = stage.current?.getBoundingClientRect();
		const coarse = window.matchMedia("(pointer: coarse)").matches || navigator.maxTouchPoints > 0;
		setTouch(coarse);
		const screen = {
			w: Math.round(Math.min(Math.max(box?.width ?? window.innerWidth, 320), 1440)),
			h: Math.round(Math.min(Math.max(box?.height ?? window.innerHeight - 2 * BAR, 320), 1200)),
			scale: Math.min(Math.max(window.devicePixelRatio || 1, 1), 3),
			touch: coarse
		};
		const sock = new WebSocket(opening.url);
		socket = sock;
		sock.binaryType = "blob";
		ws.current = sock;
		let drawn = 0;
		let asked = 0;
		// Who is there goes in the first message: an address is no place for a session token or a pass.
		sock.onopen = () => sock.send(JSON.stringify({ ...opening.hello, screen }));
		sock.onmessage = (e) => {
			if (typeof e.data !== "string") {
				const n = ++asked;
				createImageBitmap(e.data as Blob)
					.then((picture) => {
						const c = canvas.current;
						if (c && n > drawn) {
							drawn = n;
							if (c.width !== picture.width || c.height !== picture.height) {
								c.width = picture.width;
								c.height = picture.height;
							}
							c.getContext("2d")?.drawImage(picture, 0, 0);
						}
						picture.close();
					})
					.catch(() => {});
				return;
			}
			let m: any;
			try {
				m = JSON.parse(e.data);
			} catch {
				return;
			}
			if (m.t === "ready") {
				view.current = { w: m.viewport.w, h: m.viewport.h };
				setReason(m.reason ?? "");
				setUrl(m.url ?? "");
				setLeft(m.seconds_left ?? null);
				setPhase("live");
				again.current = 0;
				drops.current = 0;
				layout();
				given.current.onLive?.();
			} else if (m.t === "pass") {
				if (typeof m.pass === "string") given.current.onPass?.(m.pass);
			} else if (m.t === "unopened") {
				setLinkError(m.message ?? "That page didn't open.");
			} else if (m.t === "page") {
				setUrl(m.url ?? "");
				setLink(null);
				// A new page starts with nothing focused, and whatever was typed has been sent on its way.
				focused.current = null;
				fields.current = [];
				secretTyped.current = false;
				setUnsent(false);
				if (typed.current.mode === "field") closeTyping();
			} else if (m.t === "fields") {
				fields.current = Array.isArray(m.list) ? m.list : [];
				// A site that signs in without loading a new page takes its password field away instead.
				if (secretTyped.current && !fields.current.some((f) => f.secret)) {
					secretTyped.current = false;
					setUnsent(false);
				}
			} else if (m.t === "focus") {
				focused.current = m as Field;
				const now = typed.current;
				// The field was tapped before the page said what it holds: show that, unless typing has begun.
				if (now.mode === "field" && !now.dirty && input.current && !m.secret) {
					input.current.value = m.value ?? "";
					now.last = input.current.value;
				}
				if (now.mode === "field") now.field = m as Field;
				place();
			} else if (m.t === "blur") {
				focused.current = null;
				if (typed.current.mode === "field") closeTyping();
			} else if (m.t === "ended") {
				over.current = true;
				closeTyping();
				setMessage(m.outcome ?? "done");
				setPhase("ended");
				setUnsent(false);
				given.current.onEnded?.(m.outcome ?? "done");
			} else if (m.t === "signin") {
				over.current = true;
				given.current.onSignIn?.(true);
			} else if (m.t === "error") {
				// A pass that waited too long is asked for again, once.
				if (m.again && again.current < 1) {
					again.current += 1;
					over.current = true;
					setAttempt((n) => n + 1);
				} else refused(m.message ?? "Something went wrong.");
			}
		};
		sock.onclose = () => {
			if (ws.current === sock) ws.current = null;
			if (over.current) return;
			// The service restarting drops the view for a few seconds while the browser carries on: come back to it unasked, a few times.
			if (drops.current < 4) {
				drops.current += 1;
				setPhase("connecting");
				window.setTimeout(() => {
					if (!gone) setAttempt((n) => n + 1);
				}, 1200 * drops.current);
			} else setPhase("lost");
		};
		};
		Promise.resolve()
			.then(() => given.current.open())
			.then(
				(opening) => {
					if (!gone) begin(opening);
				},
				(why: Refusal | undefined) => {
					if (gone) return;
					if (why?.signin) {
						over.current = true;
						given.current.onSignIn?.(false);
					} else refused(why?.message ?? "Something went wrong. Try again in a moment.");
				}
			);
		return () => {
			gone = true;
			over.current = true;
			if (socket) {
				socket.onclose = null;
				socket.close();
			}
		};
	}, [attempt]);

	// The clock the person sees. The server keeps the real one.
	useEffect(() => {
		if (phase !== "live") return;
		const tick = window.setInterval(() => setLeft((s) => (s === null ? s : Math.max(0, s - 1))), 1000);
		return () => window.clearInterval(tick);
	}, [phase]);

	/** Sizes the picture to the room there is, never larger than life. */
	const layout = () => {
		const box = stage.current?.getBoundingClientRect();
		const { w, h } = view.current;
		if (!box || !w || !h) return;
		setFit({ w, h, k: Math.min(box.width / w, box.height / h, 1) });
	};

	// The link box takes room from the picture while it is open.
	useEffect(layout, [link === null]);

	/** Puts the typing bar on top of the keyboard and keeps the field being typed in above it. */
	const place = () => {
		const vv = window.visualViewport;
		// On top of the keyboard when there is one, and above the buttons when there is not.
		const bottom = Math.min(
			vv ? vv.offsetTop + vv.height : window.innerHeight,
			footer.current?.getBoundingClientRect().top ?? window.innerHeight
		);
		const top = bottom - TYPING;
		setTypingTop(top);
		const f = typed.current.field;
		const c = canvas.current;
		if (!typed.current.mode || !f || !c || !view.current.h) {
			setLift(0);
			return;
		}
		const box = c.getBoundingClientRect();
		const k = box.height / view.current.h;
		setLift((was) => {
			const fieldBottom = box.top + was + (f.y + f.h) * k;
			return Math.max(0, Math.round(fieldBottom - (top - 12)));
		});
	};

	useEffect(() => {
		const vv = window.visualViewport;
		const again = () => {
			layout();
			place();
		};
		window.addEventListener("resize", again);
		vv?.addEventListener("resize", place);
		vv?.addEventListener("scroll", place);
		return () => {
			window.removeEventListener("resize", again);
			vv?.removeEventListener("resize", place);
			vv?.removeEventListener("scroll", place);
		};
	}, []);

	/**
	 * Raises the phone's keyboard. This runs inside the tap itself and touches the real input directly:
	 * iOS only shows a keyboard for a focus that happens during a gesture, so it cannot wait for a render.
	 */
	const openTyping = (f: Field | null) => {
		const el = input.current;
		if (!el) return;
		// A plain field is typed as a whole, so autocorrect and paste behave. Anything else gets keystrokes.
		const mode = f && !f.multi ? "field" : "keys";
		const want = typingFor(mode === "field" ? f : null);
		if (el.type !== want.type) el.type = want.type;
		el.inputMode = want.inputMode;
		el.autocomplete = want.autoComplete as AutoFill;
		setKind(want);
		el.value = mode === "field" && f && !f.secret ? (f.value ?? "") : "";
		typed.current = { mode, field: f, dirty: false, last: el.value };
		el.focus({ preventScroll: true });
		setTyping(mode);
		setSecretField(Boolean(f?.secret));
		place();
	};

	const closeTyping = () => {
		typed.current = { mode: null, field: null, dirty: false, last: "" };
		const el = input.current;
		if (el) {
			el.value = "";
			if (document.activeElement === el) el.blur();
		}
		setTyping(null);
		setLift(0);
	};

	const onType = () => {
		const el = input.current;
		const now = typed.current;
		if (!el || !now.mode) return;
		now.dirty = true;
		if ((now.mode === "field" ? now.field : focused.current)?.secret) secretTyped.current = true;
		if (now.mode === "field") {
			send({ t: "text", v: el.value });
		} else {
			// Send only what changed, so a keyboard that rewrites a word as it goes still lands right.
			const was = now.last;
			let same = 0;
			while (same < was.length && same < el.value.length && was[same] === el.value[same]) same++;
			for (let i = same; i < was.length; i++) send({ t: "key", k: "Backspace" });
			if (el.value.length > same) send({ t: "char", v: el.value.slice(same) });
		}
		now.last = el.value;
	};

	/** Where a point on this screen falls on the real page. */
	const at = (clientX: number, clientY: number) => {
		const box = canvas.current!.getBoundingClientRect();
		const { w, h } = view.current;
		return { x: Math.round(((clientX - box.left) * w) / box.width), y: Math.round(((clientY - box.top) * h) / box.height) };
	};

	const fieldAt = (x: number, y: number) => {
		const pad = 6;
		// The page lists fields in document order; the last one drawn wins a tie.
		for (let i = fields.current.length - 1; i >= 0; i--) {
			const f = fields.current[i];
			if (x >= f.x - pad && x <= f.x + f.w + pad && y >= f.y - pad && y <= f.y + f.h + pad) return f;
		}
		return null;
	};

	const flushMove = () => {
		if (pendingMove.current) send(pendingMove.current);
		pendingMove.current = null;
	};
	const queueMove = (m: { t: string; p: string; x: number; y: number; held?: boolean }) => {
		if (!pendingMove.current) requestAnimationFrame(flushMove);
		pendingMove.current = m;
	};

	/** The end of a finger's touch. A tap on a field raises the keyboard; a tap elsewhere puts it away. */
	const lifted = (clientX: number, clientY: number) => {
		const f = finger.current;
		finger.current = null;
		if (!f) return;
		flushMove();
		send({ t: "touch", p: "end", x: 0, y: 0 });
		if (f.moved || Date.now() - f.at > 700) return;
		const p = at(clientX, clientY);
		const hit = fieldAt(p.x, p.y);
		if (hit) openTyping(hit);
		else if (typed.current.mode) closeTyping();
	};

	const down = (e: ReactPointerEvent<HTMLCanvasElement>) => {
		if (phase !== "live") return;
		// Keeps the tap from taking focus away from the typing bar a moment after it gets it.
		e.preventDefault();
		const p = at(e.clientX, e.clientY);
		// Shown inside another page's frame, a press that is kept from taking focus leaves the keyboard with that page: take it here.
		if (window.parent !== window && !document.hasFocus()) window.focus();
		if (e.pointerType === "mouse") {
			if (e.button !== 0) return;
			// A click on the page takes the keyboard back from whichever button was pressed last, so Enter goes to the site and never to Cancel.
			if (document.activeElement instanceof HTMLElement && document.activeElement !== document.body) document.activeElement.blur();
			e.currentTarget.setPointerCapture(e.pointerId);
			send({ t: "mouse", p: "down", ...p });
			return;
		}
		if (finger.current) return;
		finger.current = { id: e.pointerId, x: e.clientX, y: e.clientY, at: Date.now(), moved: false };
		send({ t: "touch", p: "start", ...p });
	};
	const move = (e: ReactPointerEvent<HTMLCanvasElement>) => {
		if (phase !== "live") return;
		const p = at(e.clientX, e.clientY);
		if (e.pointerType === "mouse") {
			queueMove({ t: "mouse", p: "move", ...p, held: (e.buttons & 1) === 1 });
			return;
		}
		const f = finger.current;
		if (!f || f.id !== e.pointerId) return;
		if (Math.hypot(e.clientX - f.x, e.clientY - f.y) > 10) f.moved = true;
		queueMove({ t: "touch", p: "move", ...p });
	};
	const up = (e: ReactPointerEvent<HTMLCanvasElement>) => {
		if (phase !== "live") return;
		if (e.pointerType === "mouse") {
			if (e.button !== 0) return;
			flushMove();
			send({ t: "mouse", p: "up", ...at(e.clientX, e.clientY) });
			return;
		}
		if (finger.current?.id === e.pointerId) lifted(e.clientX, e.clientY);
	};
	const cancelled = (e: ReactPointerEvent<HTMLCanvasElement>) => {
		if (finger.current?.id !== e.pointerId) return;
		finger.current = null;
		pendingMove.current = null;
		send({ t: "touch", p: "cancel", x: 0, y: 0 });
	};

	// Touch and wheel listeners that must be able to say "this one is mine".
	useEffect(() => {
		const c = canvas.current;
		if (!c || phase !== "live") return;
		// Safari counts a touch's end as the gesture that may raise a keyboard, so the tap is settled here as well as in pointerup; whichever comes first does the work.
		const touchEnd = (e: TouchEvent) => {
			e.preventDefault();
			const t = e.changedTouches[0];
			if (t && finger.current) lifted(t.clientX, t.clientY);
		};
		const wheel = (e: WheelEvent) => {
			e.preventDefault();
			const unit = e.deltaMode === 1 ? 32 : e.deltaMode === 2 ? view.current.h : 1;
			send({ t: "wheel", ...at(e.clientX, e.clientY), dx: e.deltaX * unit, dy: e.deltaY * unit });
		};
		const still = (e: Event) => e.preventDefault();
		c.addEventListener("touchend", touchEnd, { passive: false });
		c.addEventListener("wheel", wheel, { passive: false });
		c.addEventListener("contextmenu", still);
		return () => {
			c.removeEventListener("touchend", touchEnd);
			c.removeEventListener("wheel", wheel);
			c.removeEventListener("contextmenu", still);
		};
	}, [phase]);

	// A real keyboard types straight into the page.
	useEffect(() => {
		if (phase !== "live") return;
		const inBar = (e: Event) => e.target === input.current;
		const keydown = (e: KeyboardEvent) => {
			if (inBar(e) || (e.target as HTMLElement | null)?.closest?.("button, [data-testid=link]")) return;
			if (e.ctrlKey || e.metaKey || e.altKey || e.isComposing) return;
			if (KEYS.has(e.key)) {
				e.preventDefault();
				send({ t: "key", k: e.key });
			} else if (e.key.length === 1 || [...e.key].length === 1) {
				e.preventDefault();
				if (focused.current?.secret) secretTyped.current = true;
				send({ t: "char", v: e.key });
			}
		};
		const paste = (e: ClipboardEvent) => {
			if (inBar(e) || (e.target as HTMLElement | null)?.closest?.("[data-testid=link]")) return;
			const text = e.clipboardData?.getData("text/plain");
			if (!text) return;
			e.preventDefault();
			if (focused.current?.secret) secretTyped.current = true;
			send({ t: "char", v: text.slice(0, 5000) });
		};
		window.addEventListener("keydown", keydown);
		window.addEventListener("paste", paste);
		return () => {
			window.removeEventListener("keydown", keydown);
			window.removeEventListener("paste", paste);
		};
	}, [phase]);

	/** Hands the browser back. Asks once first when a password was typed and the site's own button was never used. */
	const finish = () => {
		if (secretTyped.current && !askedUnsent.current) {
			askedUnsent.current = true;
			closeTyping();
			setUnsent(true);
			return;
		}
		setUnsent(false);
		send({ t: "done" });
	};

	const openLink = () => {
		const url = link?.trim();
		if (!url) return;
		setLinkError("");
		send({ t: "nav", a: "open", url: /^[a-z][a-z0-9+.-]*:/i.test(url) ? url : `https://${url}` });
	};

	const site = host(url);
	const live = phase === "live";
	const clock = left === null ? "" : `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
	const ending = ENDINGS[where][message] ?? ENDINGS[where].done;
	const tool =
		"flex h-11 min-w-11 items-center justify-center rounded-lg px-3 text-[15px] text-neutral-200 active:bg-white/10 disabled:opacity-30 [@media(hover:hover)]:hover:bg-white/10";

	return (
		<main
			className={`ph-no-capture ${fill === "window" ? "fixed" : "absolute"} inset-0 flex touch-none select-none flex-col overflow-hidden bg-black font-sans text-white`}
			data-handoff={phase}
		>
			<header className="flex shrink-0 items-center gap-3 border-b border-white/10 px-4" style={{ height: BAR }}>
				<div className="min-w-0 flex-1">
					<div className="flex items-center gap-1.5 text-[15px] font-medium leading-5" data-testid="site">
						{live && (
							<svg
								viewBox="0 0 16 16"
								className={`h-3.5 w-3.5 shrink-0 ${site.safe ? "text-emerald-400" : "text-amber-400"}`}
								fill="currentColor"
								aria-hidden="true"
							>
								{site.safe ? (
									<path d="M8 1a3.5 3.5 0 0 0-3.5 3.5V6H4a1.5 1.5 0 0 0-1.5 1.5v5A1.5 1.5 0 0 0 4 14h8a1.5 1.5 0 0 0 1.5-1.5v-5A1.5 1.5 0 0 0 12 6h-.5V4.5A3.5 3.5 0 0 0 8 1Zm2 5H6V4.5a2 2 0 1 1 4 0V6Z" />
								) : (
									<path d="M8 1.5 15 14H1L8 1.5Zm-.75 4.75v4h1.5v-4h-1.5Zm0 5.25V13h1.5v-1.5h-1.5Z" />
								)}
							</svg>
						)}
						<span className="truncate">{live ? site.name : guest ? label || "Secure browser" : "trased"}</span>
						{live && !site.safe && site.name !== "A blank page" && (
							<span className="shrink-0 text-xs font-normal text-amber-400">not encrypted</span>
						)}
					</div>
					<p
						className="truncate text-[13px] leading-4 text-neutral-400"
						data-testid="reason"
						onClick={() => live && reason && setWhole((w) => !w)}
					>
						{live ? reason || (guest ? label || "This step needs you." : "Your agent needs you for this step.") : guest ? "A step that needs you" : "Your agent's browser"}
					</p>
				</div>
				{live && clock && (
					<span className="shrink-0 font-mono text-[13px] tabular-nums text-neutral-400" aria-label="Time left">
						{clock}
					</span>
				)}
				{/* A phone's bar has no room for it at the bottom. */}
				{live && (
					<button type="button" aria-label="Cancel" className={`${tool} -mr-3 sm:hidden`} onClick={() => send({ t: "cancel" })}>
						<svg viewBox="0 0 20 20" className="h-5 w-5" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true">
							<path d="m5 5 10 10M15 5 5 15" />
						</svg>
					</button>
				)}
			</header>

			<div ref={stage} className="relative min-h-0 flex-1 overflow-hidden bg-neutral-950">
				{/* A long reason is cut to one line in the bar. A tap on it shows all of it. */}
				{live && whole && (
					<button
						type="button"
						onClick={() => setWhole(false)}
						data-testid="whole-reason"
						className="absolute inset-x-0 top-0 z-10 select-text border-b border-white/10 bg-neutral-900 px-4 py-3 text-left text-[14px] leading-5 text-neutral-200"
					>
						<span className="block text-[12px] text-neutral-500">{guest ? label || "What is needed" : "Your agent says"}</span>
						{reason}
					</button>
				)}
				<canvas
					ref={canvas}
					data-testid="screen"
					onPointerDown={down}
					onPointerMove={move}
					onPointerUp={up}
					onPointerCancel={cancelled}
					className={`absolute left-1/2 top-0 touch-none bg-white ${live ? "" : "invisible"}`}
					style={{
						width: fit.w * fit.k,
						height: fit.h * fit.k,
						transform: `translate(-50%, ${-lift}px)`,
						transition: "transform 160ms ease-out"
					}}
				/>
				{!live && (
					<div className="absolute inset-0 flex items-center justify-center px-8 text-center">
						{phase === "connecting" && (
							<p className="text-neutral-400" role="status">
								{guest ? "Opening the browser…" : "Opening your agent's browser…"}
							</p>
						)}
						{phase === "lost" && (
							<div>
								<p role="heading" aria-level={1} className="text-[22px] font-medium leading-7">
									The connection dropped
								</p>
								<p className="mt-2 text-neutral-400">The browser is still waiting for you, just as you left it.</p>
								<button
									onClick={() => {
										drops.current = 0;
										setAttempt((n) => n + 1);
									}}
									className="mt-6 h-11 rounded-full bg-white px-6 text-[15px] font-medium text-black"
								>
									Reconnect
								</button>
							</div>
						)}
						{phase === "ended" && (
							<div data-testid="ended">
								<p role="heading" aria-level={1} className="text-[22px] font-medium leading-7">
									{ending[0]}
								</p>
								<p className="mx-auto mt-2 max-w-sm text-neutral-400">{ending[1]}</p>
							</div>
						)}
						{phase === "refused" && (
							<div data-testid="refused">
								<p role="heading" aria-level={1} className="text-[22px] font-medium leading-7">
									{where === "chat" || where === "demo" ? "The browser can't be opened" : "This link can't be opened"}
								</p>
								<p className="mx-auto mt-2 max-w-sm text-neutral-400">{message}</p>
							</div>
						)}
					</div>
				)}
			</div>

			{/* Done, with a password typed and the form never sent: asked once. */}
			{live && unsent && (
				<div
					role="alertdialog"
					aria-labelledby="unsent-question"
					data-testid="unsent"
					className="absolute inset-x-0 z-30 border-t border-white/10 bg-neutral-900 px-4 pb-4 pt-4"
					style={{ bottom: 0 }}
				>
					<p id="unsent-question" className="text-[15px] leading-6 text-white">
						You haven't pressed the site's sign-in button yet. Finish anyway?
					</p>
					<div className="mt-3 flex items-center justify-end gap-2 pb-[env(safe-area-inset-bottom)]">
						<button
							type="button"
							onClick={() => setUnsent(false)}
							className="h-11 rounded-full bg-white px-6 text-[15px] font-medium text-black active:bg-neutral-300"
						>
							Go back
						</button>
						<button type="button" onClick={finish} className={tool}>
							Finish anyway
						</button>
					</div>
				</div>
			)}

			{/* Not a form: a chat app's sandboxed frame may not submit one. */}
			{live && link !== null && !unsent && (
				<div
					data-testid="link"
					className="shrink-0 border-t border-white/10 px-4 pt-3 pb-[max(1rem,env(safe-area-inset-bottom))]"
				>
					<div className="flex items-start justify-between gap-3">
						<label htmlFor="handoff-link" className="text-[15px] font-medium leading-6">
							Got a sign-in link by email?
							<span className="block text-[13px] font-normal leading-5 text-neutral-400">Copy it without opening it, then paste it here.</span>
						</label>
						<button type="button" aria-label="Close" className={`${tool} -mr-3 -mt-2`} onClick={() => setLink(null)}>
							<svg viewBox="0 0 20 20" className="h-5 w-5" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true">
								<path d="m5 5 10 10M15 5 5 15" />
							</svg>
						</button>
					</div>
					<div className="mt-3 flex items-center gap-2">
						<input
							id="handoff-link"
							autoFocus
							value={link}
							onChange={(e) => {
								setLink(e.target.value);
								setLinkError("");
							}}
							onKeyDown={(e) => {
								if (e.key === "Escape") setLink(null);
								if (e.key === "Enter") openLink();
							}}
							inputMode="url"
							autoComplete="off"
							autoCapitalize="none"
							autoCorrect="off"
							spellCheck={false}
							placeholder="https://"
							className="h-11 min-w-0 flex-1 select-text rounded-lg border border-white/15 bg-black px-3 text-[16px] text-white outline-none placeholder:text-neutral-600 focus:border-white/40"
						/>
						<button
							type="button"
							onClick={openLink}
							disabled={!link.trim()}
							className="h-11 shrink-0 rounded-full bg-white px-5 text-[15px] font-medium text-black active:bg-neutral-300 disabled:opacity-30"
						>
							Open
						</button>
					</div>
					{linkError && (
						<p role="alert" className="mt-2 text-[13px] leading-5 text-amber-400">
							{linkError}
						</p>
					)}
				</div>
			)}

			{/* Always in the page, so a tap can focus it at once. Off screen until then. */}
			<div
				className="fixed inset-x-0 z-20 flex items-center gap-2 border-t border-white/10 bg-neutral-900 px-3"
				style={{ height: TYPING, top: typing ? (typingTop ?? undefined) : -200, bottom: typing && typingTop === null ? 0 : undefined }}
				aria-hidden={!typing}
			>
				<input
					ref={input}
					data-testid="typing"
					onInput={onType}
					onKeyDown={(e) => {
						if (e.key === "Enter") {
							e.preventDefault();
							send({ t: "key", k: "Enter" });
							if (typed.current.mode === "keys") {
								e.currentTarget.value = "";
								typed.current.last = "";
							}
						} else if (e.key === "Backspace" && typed.current.mode === "keys" && e.currentTarget.value === "") {
							send({ t: "key", k: "Backspace" });
						}
					}}
					onBlur={() => {
						// The keyboard was put away by hand.
						if (typed.current.mode)
							window.setTimeout(() => document.activeElement !== input.current && typed.current.mode && closeTyping(), 0);
					}}
					tabIndex={typing ? 0 : -1}
					type={kind.type}
					inputMode={kind.inputMode}
					autoComplete={kind.autoComplete}
					enterKeyHint="go"
					autoCapitalize="none"
					autoCorrect="off"
					spellCheck={false}
					aria-label={secretField ? "Type into the password field" : "Type into the page"}
					placeholder={typing === "keys" ? "Type here" : secretField ? "Password" : ""}
					// 16px keeps iOS from zooming the page when the field takes focus.
					className="h-11 min-w-0 flex-1 select-text rounded-lg border border-white/15 bg-black px-3 text-[16px] text-white outline-none placeholder:text-neutral-600 focus:border-white/40"
				/>
				<button
					type="button"
					onClick={closeTyping}
					tabIndex={typing ? 0 : -1}
					className="h-11 shrink-0 rounded-lg px-3 text-[15px] text-neutral-300 active:bg-white/10"
				>
					Hide
				</button>
			</div>

			<footer
				ref={footer}
				className={`${phase === "ended" || phase === "refused" || (live && link !== null && !unsent) ? "hidden" : "flex"} shrink-0 items-center sm:gap-1 border-t border-white/10 px-2 pb-[env(safe-area-inset-bottom)]`}
				style={{ minHeight: BAR }}
			>
				<button
					type="button"
					className={tool}
					disabled={!live}
					onClick={(e) => {
						e.currentTarget.blur();
						send({ t: "nav", a: "back" });
					}}
					aria-label="Back"
				>
					<svg
						viewBox="0 0 20 20"
						className="h-5 w-5"
						fill="none"
						stroke="currentColor"
						strokeWidth="1.8"
						strokeLinecap="round"
						strokeLinejoin="round"
						aria-hidden="true"
					>
						<path d="M12.5 4.5 7 10l5.5 5.5" />
					</svg>
				</button>
				<button
					type="button"
					className={tool}
					disabled={!live}
					onClick={(e) => {
						e.currentTarget.blur();
						send({ t: "nav", a: "reload" });
					}}
					aria-label="Reload"
				>
					<svg
						viewBox="0 0 20 20"
						className="h-5 w-5"
						fill="none"
						stroke="currentColor"
						strokeWidth="1.8"
						strokeLinecap="round"
						strokeLinejoin="round"
						aria-hidden="true"
					>
						<path d="M15.5 10a5.5 5.5 0 1 1-1.6-3.9M15.5 4v3h-3" />
					</svg>
				</button>
				{touch && (
					<button
						type="button"
						className={tool}
						disabled={!live}
						onClick={() => (typing ? closeTyping() : openTyping(focused.current))}
						aria-label="Keyboard"
						aria-pressed={Boolean(typing)}
					>
						<svg
							viewBox="0 0 20 20"
							className="h-5 w-5"
							fill="none"
							stroke="currentColor"
							strokeWidth="1.6"
							strokeLinecap="round"
							aria-hidden="true"
						>
							<rect x="2.5" y="5" width="15" height="10" rx="2" />
							<path d="M5.5 8.2h.01M8.5 8.2h.01M11.5 8.2h.01M14.5 8.2h.01M7 11.8h6" />
						</svg>
					</button>
				)}
				<button
					type="button"
					className={`${tool} whitespace-nowrap`}
					disabled={!live}
					onClick={(e) => {
						e.currentTarget.blur();
						closeTyping();
						setLinkError("");
						setLink("");
					}}
				>
					Paste link
				</button>
				<span className="flex-1" />
				<button type="button" className={`${tool} hidden sm:flex`} disabled={!live} onClick={() => send({ t: "cancel" })}>
					Cancel
				</button>
				<button
					type="button"
					disabled={!live}
					onClick={finish}
					className="ml-1 h-11 rounded-full bg-white px-6 text-[15px] font-medium text-black active:bg-neutral-300 disabled:opacity-30"
				>
					Done
				</button>
			</footer>
		</main>
	);
}
