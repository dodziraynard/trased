import { useEffect, useRef, useState } from "react";
import DemoVideo from "~/components/demo-video";
import { HandoffScreen } from "~/components/handoff-screen";
import { API } from "~/lib/api";
import { B, CopyButton, Eyebrow, Tabs, WRAP } from "./ui";

/** The tasks the server runs. Their names are the server's; nothing else is sent. */
const TASKS = [
	{ name: "hacker-news", label: "Top story on Hacker News", site: "news.ycombinator.com" },
	{ name: "wikipedia", label: "Look something up on Wikipedia", site: "en.wikipedia.org" },
	{ name: "github", label: "Latest release on GitHub", site: "github.com" }
] as const;
type TaskName = (typeof TASKS)[number]["name"];

type Step = { n: number; call: string; text: string; url: string };
type Phase = "idle" | "starting" | "running" | "done" | "failed" | "busy" | "error" | "ended";

const SOCKET = `${API.replace(/^http/, "ws")}/api/demo/ws`;

/** A real browser on the homepage: the visitor picks a task and watches it run, beside what the agent reads. */
export default function TryIt() {
	const [phase, setPhase] = useState<Phase>("idle");
	const [task, setTask] = useState<TaskName | null>(null);
	const [steps, setSteps] = useState<Step[]>([]);
	const [result, setResult] = useState("");
	const [code, setCode] = useState<{ mcp: string[]; curl: string[] }>({ mcp: [], curl: [] });
	const [shown, setShown] = useState<"MCP" | "curl">("MCP");
	const [frame, setFrame] = useState("");
	const [left, setLeft] = useState<number | null>(null);
	const [message, setMessage] = useState("");
	const [takeover, setTakeover] = useState<{ ws: string; pass: string } | null>(null);
	const socket = useRef<WebSocket | null>(null);
	const lastFrame = useRef("");
	const textBox = useRef<HTMLPreElement>(null);

	const stop = () => {
		const s = socket.current;
		socket.current = null;
		if (s && s.readyState === WebSocket.OPEN) {
			s.send(JSON.stringify({ t: "stop" }));
			s.close();
		}
	};
	useEffect(() => stop, []);

	// The clock counts down while the run is on.
	useEffect(() => {
		if (left === null || left <= 0) return;
		const t = window.setTimeout(() => setLeft((n) => (n === null ? null : Math.max(0, n - 1))), 1000);
		return () => window.clearTimeout(t);
	}, [left]);

	useEffect(() => {
		textBox.current?.scrollTo({ top: 0 });
	}, [steps.length]);

	const start = (name: TaskName) => {
		stop();
		setTask(name);
		setSteps([]);
		setResult("");
		setCode({ mcp: [], curl: [] });
		setMessage("");
		setTakeover(null);
		setLeft(null);
		if (lastFrame.current) URL.revokeObjectURL(lastFrame.current);
		lastFrame.current = "";
		setFrame("");
		setPhase("starting");
		const s = new WebSocket(SOCKET);
		s.binaryType = "blob";
		socket.current = s;
		let finished = false;
		s.onopen = () => s.send(JSON.stringify({ t: "start", task: name }));
		s.onmessage = (e) => {
			if (socket.current !== s) return;
			if (typeof e.data !== "string") {
				const url = URL.createObjectURL(e.data as Blob);
				if (lastFrame.current) URL.revokeObjectURL(lastFrame.current);
				lastFrame.current = url;
				setFrame(url);
				return;
			}
			let m: Record<string, any>;
			try {
				m = JSON.parse(e.data);
			} catch {
				return;
			}
			switch (m.t) {
				case "started":
					setPhase("running");
					setLeft(Number(m.seconds) || null);
					break;
				case "step":
					setSteps((all) => [...all, { n: m.n, call: m.call, text: m.text, url: m.url }]);
					break;
				case "result":
					setResult(String(m.result ?? ""));
					setCode({ mcp: m.mcp ?? [], curl: m.curl ?? [] });
					setPhase("done");
					break;
				case "failed":
					setCode({ mcp: m.mcp ?? [], curl: m.curl ?? [] });
					setPhase("failed");
					break;
				case "takeover":
					setTakeover({ ws: m.ws, pass: m.pass });
					break;
				case "resumed":
					setTakeover(null);
					break;
				case "busy":
					finished = true;
					setPhase("busy");
					break;
				case "error":
					finished = true;
					setMessage(String(m.message ?? ""));
					setPhase("error");
					break;
				case "ended":
					finished = true;
					setTakeover(null);
					setLeft(0);
					setPhase((p) => (p === "done" || p === "failed" ? p : "ended"));
					break;
			}
		};
		s.onclose = () => {
			if (socket.current !== s) return;
			socket.current = null;
			setTakeover(null);
			setLeft(null);
			if (!finished) setPhase((p) => (p === "starting" ? "error" : p === "running" ? "ended" : p));
		};
	};

	const live = phase === "running" || phase === "done" || phase === "failed";
	const connected = live && socket.current !== null && left !== 0;
	const chosen = TASKS.find((t) => t.name === task);
	const latest = steps[steps.length - 1];
	const site = (() => {
		try {
			return new URL(latest?.url ?? "").host;
		} catch {
			return chosen?.site ?? "";
		}
	})();
	const lines = shown === "MCP" ? code.mcp : code.curl;

	return (
		<section id="demo" className={WRAP}>
			<div className="mb-8 grid gap-x-16 gap-y-5 lg:grid-cols-[minmax(0,1fr)_minmax(0,420px)] lg:items-end">
				<div>
					<Eyebrow>Try it</Eyebrow>
					<h2 className="m-0 max-w-[760px] text-[40px] leading-[1.1] font-medium tracking-[-1.2px] [text-wrap:balance]">Watch an agent work a real browser.</h2>
				</div>
				<p className="m-0 max-w-[460px] text-[15px] leading-[1.6] text-neutral-400 lg:pb-1">
					Pick a task. A fresh Trased browser opens and works through it while you watch, with the text the agent reads beside it. Take over whenever you like. No sign-up.
				</p>
			</div>

			<div role="group" aria-label="Tasks" className="mb-4 flex flex-wrap gap-2">
				{TASKS.map((t) => (
					<button
						key={t.name}
						type="button"
						onClick={() => start(t.name)}
						disabled={phase === "starting"}
						aria-pressed={task === t.name && phase !== "idle"}
						className={`h-10 cursor-pointer rounded border px-4 text-[14px] font-[inherit] disabled:cursor-wait disabled:opacity-60 ${task === t.name && phase !== "idle" ? "border-white bg-white text-black" : "border-neutral-700 bg-black text-white hover:border-neutral-400"}`}
					>
						{t.label}
					</button>
				))}
			</div>

			<div className="grid gap-4 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
				<div className="min-w-0 border border-[#1f1f1f] bg-[#0a0a0a]">
					<div className="mono flex min-h-10 items-center justify-between gap-3 border-b border-neutral-900 px-4 py-1 text-[11.5px] text-neutral-500">
						<span className="min-w-0 truncate" data-testid="demo-site">
							{live || phase === "ended" ? site : "A Trased browser"}
						</span>
						<span className="flex shrink-0 items-center gap-3">
							{left !== null && connected && (
								<span className="tabular-nums" aria-label="Time left">
									{Math.floor(left / 60)}:{String(left % 60).padStart(2, "0")}
								</span>
							)}
							{connected && !takeover && (
								<button
									type="button"
									onClick={() => socket.current?.send(JSON.stringify({ t: "takeover" }))}
									className="h-7 cursor-pointer rounded border border-neutral-600 bg-transparent px-3 text-[12px] text-white hover:border-white"
								>
									Take over
								</button>
							)}
							{connected && (
								<button type="button" onClick={() => { stop(); setPhase((p) => (p === "running" ? "ended" : p)); setLeft(null); }} className="h-7 cursor-pointer rounded border-0 bg-transparent px-2 text-[12px] text-neutral-400 hover:text-white">
									Stop
								</button>
							)}
						</span>
					</div>
					<div className={`relative w-full overflow-hidden ${takeover ? "h-[72vh] max-h-[680px] min-h-[420px]" : "aspect-[16/10]"}`} data-testid="demo-stage">
						{takeover ? (
							<HandoffScreen fill="parent" where="demo" open={() => ({ url: takeover.ws, hello: { pass: takeover.pass } })} />
						) : phase === "busy" ? (
							<DemoVideo src="/demo.mp4" poster="/demo-poster.jpg" style={{ display: "block", width: "100%", height: "100%", objectFit: "cover" }} />
						) : frame ? (
							<img src={frame} alt={`The browser, on ${site}`} className="block h-full w-full object-contain object-top" data-testid="demo-frame" />
						) : (
							<div className="absolute inset-0 flex items-center justify-center px-8 text-center text-[14px] text-neutral-500">
								{phase === "starting" ? "Opening a browser…" : phase === "error" ? message || "The browser could not start. Try again in a moment." : "Pick a task above to start."}
							</div>
						)}
					</div>
					{phase === "busy" && (
						<p className="m-0 border-t border-neutral-900 px-4 py-3 text-[13px] text-neutral-400" data-testid="demo-busy">
							Every demo browser is in use right now. Here is a recorded run. Try a task again in a minute.
						</p>
					)}
				</div>

				<div className="flex min-w-0 flex-col border border-neutral-800 bg-black">
					<div className="mono flex min-h-10 items-center justify-between gap-3 border-b border-neutral-900 px-4 py-1 text-[11.5px] text-neutral-500">
						<span className="min-w-0 truncate">What the agent reads</span>
						{latest && <span className="shrink-0">step {latest.n}</span>}
					</div>
					<ol className="m-0 list-none border-b border-neutral-900 p-0" aria-label="Steps" data-testid="demo-steps">
						{steps.map((s) => (
							<li key={s.n} className={`mono truncate px-4 py-1.5 text-[12.5px] ${s === latest ? "text-white" : "text-neutral-500"}`}>
								{s.n}. {s.call}
							</li>
						))}
						{steps.length === 0 && <li className="mono px-4 py-1.5 text-[12.5px] text-neutral-600">open, find, click, read…</li>}
					</ol>
					<pre ref={textBox} className="mono m-0 max-h-[420px] min-h-[160px] flex-1 overflow-auto whitespace-pre-wrap break-words p-4 text-[12.5px] leading-[1.7] text-neutral-400" data-testid="demo-text">
						{latest ? latest.text : "The page as text, with a number on every control the agent can use."}
					</pre>
				</div>
			</div>

			{(phase === "done" || phase === "failed" || (phase === "ended" && code.mcp.length > 0)) && (
				<div className="mt-4 grid gap-4 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
					<div className="border border-neutral-800 p-6" data-testid="demo-result">
						<div className="mb-2 text-[13px] text-neutral-500">{phase === "failed" ? "The page changed under the script" : "Result"}</div>
						<p className="m-0 text-[17px] leading-[1.5] text-white">{phase === "failed" ? "Run it again, or take over and finish it yourself." : result}</p>
						<a href="/login" className="mt-6 inline-flex h-11 items-center rounded bg-white px-5 text-sm font-medium text-black hover:opacity-90">
							Get an API key
						</a>
					</div>
					<div className="min-w-0 border border-neutral-800 bg-black">
						<div className="flex flex-wrap items-center justify-between gap-3 border-b border-neutral-900 px-4 py-2">
							<Tabs label="Show the steps as" options={["MCP", "curl"] as const} value={shown} onChange={setShown} />
							<CopyButton text={lines.join("\n")} />
						</div>
						<pre className="mono m-0 overflow-x-auto p-4 text-[12.5px] leading-[1.75] text-neutral-400" style={{ whiteSpace: "pre", wordBreak: "normal" }} data-testid="demo-code">
							{lines.map((l, i) => (
								<span key={i}>
									{i === 0 ? <B>{l}</B> : l}
									{"\n"}
								</span>
							))}
						</pre>
						<p className="m-0 border-t border-neutral-900 px-4 py-2 text-[12px] text-neutral-500">
							$ID is the session id the first call returns{shown === "curl" ? ", and $TRASED_KEY your API key" : ""}.
						</p>
					</div>
				</div>
			)}
		</section>
	);
}
