import { useState, type ChangeEvent, type KeyboardEvent } from "react";
import WaveField from "~/components/wave-field";
import { sendSignInLink } from "~/lib/api";
import { MCP_URL } from "~/lib/plans";
import { capture } from "~/lib/posthog.client";
import { CopyButton } from "./ui";

const HINT = "No card needed. 100 browser minutes free every month.";
export const CONNECT = `claude mcp add --transport http trased ${MCP_URL}`;

const Arrow = ({ stroke = "#fff" }: { stroke?: string }) => (
	<svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" className="shrink-0">
		<path d="M3.5 1.5L7 5 3.5 8.5" fill="none" stroke={stroke} strokeWidth="1.4" />
	</svg>
);

function Mark() {
	return (
		<svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
			<path d="M9 0v18M0 9h18" stroke="#fff" strokeWidth="1.4" />
			<rect x="4.5" y="4.5" width="9" height="9" fill="#000" stroke="#fff" strokeWidth="1.4" />
		</svg>
	);
}

const LINKS = [
	["#signin", "Sign-in"],
	["#connect", "Connect"],
	["#agent", "Agent view"],
	["#teams", "For products"],
	["#pricing", "Pricing"],
	["/docs/api", "Docs"]
] as const;

export function Nav({ cta, ctaHref }: { cta: string; ctaHref: string }) {
	return (
		<header className="relative z-[3]">
			<nav aria-label="Main" className="mx-auto flex h-[60px] max-w-[1280px] items-center justify-between gap-6 px-5 sm:px-8">
				<div className="flex items-center gap-10">
					<a href="/" aria-label="Trased home" className="flex items-center gap-[9px]">
						<Mark />
						<span className="text-[17px] font-semibold tracking-[-0.3px]">trased</span>
					</a>
					<div className="navlinks flex flex-wrap gap-7 text-sm">
						{LINKS.map(([href, label]) => (
							<a key={href} href={href} className="text-neutral-400 hover:text-white">
								{label}
							</a>
						))}
					</div>
				</div>
				<a href={ctaHref} className="inline-flex h-8 items-center gap-1.5 rounded bg-white px-3 text-[13px] font-medium whitespace-nowrap text-black hover:opacity-90">
					{cta} <Arrow stroke="#000" />
				</a>
			</nav>
		</header>
	);
}

/** The two readers, each with a way in. */
function Door({ href, title, body }: { href: string; title: string; body: string }) {
	return (
		<a href={href} className="group flex items-start justify-between gap-4 bg-black px-5 py-4 hover:bg-neutral-950">
			<span>
				<span className="block text-[15px] font-medium text-white">{title}</span>
				<span className="mt-1 block text-[13.5px] leading-[1.5] text-neutral-400">{body}</span>
			</span>
			<span className="mt-1.5">
				<Arrow />
			</span>
		</a>
	);
}

export default function Hero() {
	const [email, setEmail] = useState("");
	const [joined, setJoined] = useState(false);
	const [problem, setProblem] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);

	const onEmail = (e: ChangeEvent<HTMLInputElement>) => {
		setEmail(e.target.value);
		setProblem(null);
	};
	const join = async () => {
		if (busy) return;
		const address = email.trim();
		if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(address)) {
			setProblem("Enter a valid email address.");
			return;
		}
		setBusy(true);
		try {
			await sendSignInLink(address);
			setJoined(true);
			capture("signup_started", { via: "email", from: "landing" });
		} catch {
			setProblem("That did not go through. Try again in a moment.");
		} finally {
			setBusy(false);
		}
	};
	const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
		if (e.key === "Enter") join();
	};

	return (
		<section id="top" className="relative overflow-hidden border-b border-[#1a1a1a]">
			<div className="relative z-[2] mx-auto max-w-[1280px] px-8 pt-[72px]">
				<h1 className="m-0 max-w-[900px] text-[64px] leading-[1.06] font-medium tracking-[-1.8px]">
					Cloud browsers for AI agents.
					<br />
					<span className="text-neutral-400">Even behind a login.</span>
				</h1>
				<div aria-hidden="true" className="mt-[22px] h-0.5 w-[18px] bg-white" />
			</div>
			<WaveField phase={0} horizonAt={0.18} style={{ display: "block", width: "100%", height: "330px", marginTop: "-84px" }} />
			<div className="relative z-[2] mx-auto grid max-w-[1280px] gap-x-16 gap-y-10 px-8 -mt-6 pb-16 lg:grid-cols-[minmax(0,1fr)_minmax(0,440px)] lg:items-start">
				<div className="max-w-[620px] lg:pt-2">
					<p className="m-0 mb-[22px] text-[19px] leading-[1.75]">
						<span className="hl">It signs in with a password the model never reads.</span>
						<br />
						<span className="hl">A person takes over when the site asks for a code.</span>
						<br />
						<span className="hl">Next time, it starts signed in.</span>
					</p>
					{!joined && (
						<>
							<div className="flex max-w-[520px] flex-wrap gap-2">
								<label htmlFor="email-hero" className="sr-only">
									Work email
								</label>
								<input
									id="email-hero"
									type="email"
									placeholder="you@company.com"
									value={email}
									onChange={onEmail}
									onKeyDown={onKey}
									className="h-11 min-w-0 flex-[1_1_240px] rounded border border-[#333] bg-[#0d0d0d] px-3.5 font-[inherit] text-[15px] text-white"
								/>
								<button
									type="button"
									onClick={join}
									className="inline-flex h-11 cursor-pointer items-center gap-2 rounded border-0 bg-white px-4 font-[inherit] text-sm font-medium text-black hover:opacity-90"
								>
									Start free <Arrow stroke="#000" />
								</button>
							</div>
							<p className="mono mt-2.5 mb-0 text-[11.5px]" style={{ color: problem ? "#fff" : "#8a8a8a" }} role={problem ? "alert" : undefined}>
								{problem ?? HINT}
							</p>
						</>
					)}
					{joined && (
						<p className="m-0 text-[15px]">
							<span className="hl">Check your inbox. We sent a sign-in link to {email}.</span>
						</p>
					)}
				</div>
				<div className="border border-neutral-800 bg-neutral-800">
					<div className="bg-black px-5 pt-4 pb-5">
						<div className="mono flex items-center justify-between gap-3 text-[11.5px] text-neutral-500">
							<span>Add it to your agent</span>
							<CopyButton text={CONNECT} />
						</div>
						<pre className="mono mt-3 overflow-x-auto text-[12.5px] leading-[1.7] text-neutral-200">
							<span className="text-neutral-600">$ </span>
							{"claude mcp add --transport http trased \\\n    "}
							{MCP_URL}
						</pre>
					</div>
					<div className="mt-px grid gap-px">
						<Door href="#connect" title="Give your agent a browser" body="Claude, Cursor, Codex and any MCP client. One line, then sign in." />
						<Door href="#teams" title="Build it into your product" body="Your customer signs in inside your app. Your Playwright code runs as it is." />
					</div>
				</div>
			</div>
		</section>
	);
}
