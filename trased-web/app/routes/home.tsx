import { useEffect, useState, type ChangeEvent, type KeyboardEvent } from "react";
import type { MetaFunction } from "react-router";
import DemoVideo from "~/components/demo-video";
import WaveField from "~/components/wave-field";
import { sendSignInLink, session } from "~/lib/api";
import { capture } from "~/lib/posthog.client";
import { DESCRIPTION, OG_IMAGE, SITE, TITLE } from "~/lib/site";

export const meta: MetaFunction = () => [
	{ title: TITLE },
	{ name: "description", content: DESCRIPTION },
	{ tagName: "link", rel: "canonical", href: `${SITE}/` },
	{ property: "og:site_name", content: "Trased" },
	{ property: "og:type", content: "website" },
	{ property: "og:url", content: `${SITE}/` },
	{ property: "og:title", content: TITLE },
	{ property: "og:description", content: DESCRIPTION },
	{ property: "og:image", content: OG_IMAGE },
	{ property: "og:image:width", content: "1200" },
	{ property: "og:image:height", content: "630" },
	{ property: "og:image:alt", content: "Trased: cloud browsers for AI agents. Even behind a login." },
	{ name: "twitter:card", content: "summary_large_image" },
	{ name: "twitter:title", content: TITLE },
	{ name: "twitter:description", content: DESCRIPTION },
	{ name: "twitter:image", content: OG_IMAGE },
	{
		"script:ld+json": {
			"@context": "https://schema.org",
			"@type": "SoftwareApplication",
			name: "Trased",
			applicationCategory: "DeveloperApplication",
			operatingSystem: "Any",
			url: `${SITE}/`,
			description: DESCRIPTION,
			offers: { "@type": "AggregateOffer", lowPrice: "0", highPrice: "79", priceCurrency: "USD", offerCount: 3 },
			publisher: { "@type": "Organization", name: "Trased", url: `${SITE}/`, email: "founders@trased.dev" }
		}
	}
];

const HINT = "No card needed. 100 browser minutes free every month.";

export default function Home() {
	const [email, setEmail] = useState("");
	const [joined, setJoined] = useState(false);
	const [problem, setProblem] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);
	// The "Agent view" section: the same page as your user sees it, or as an agent reads it.
	const [view, setView] = useState<"agent" | "human">("agent");

	// Someone already signed in is one click from their dashboard, not from a sign-in form.
	const [signedIn, setSignedIn] = useState(false);
	useEffect(() => setSignedIn(Boolean(session())), []);
	const cta = signedIn ? "Dashboard" : "Start free";
	const ctaHref = signedIn ? "/dashboard" : "/login";

	const agent = view === "agent";
	const notJoined = !joined;
	const hint = problem ?? HINT;
	const hintColor = problem ? "#ffffff" : "#8a8a8a";
	const modeClass = agent ? "agent" : "human";
	const hBg = agent ? "#000" : "#fff";
	const hFg = agent ? "#fff" : "#000";
	const aBg = agent ? "#fff" : "#000";
	const aFg = agent ? "#000" : "#fff";
	const showHuman = () => setView("human");
	const showAgent = () => setView("agent");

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
		<>
			<div style={{ background: "#000", color: "#f2f2f2", fontFamily: "'IBM Plex Sans', system-ui, sans-serif" }}>
				{/* NAV */}
				<header style={{ position: "relative", zIndex: "3" }}>
					<nav
						style={{
							maxWidth: "1280px",
							margin: "0 auto",
							padding: "0 32px",
							height: "60px",
							display: "flex",
							alignItems: "center",
							justifyContent: "space-between",
							gap: "24px"
						}}
					>
						<div style={{ display: "flex", alignItems: "center", gap: "40px" }}>
							<a href="/" aria-label="Trased home" style={{ display: "flex", alignItems: "center", gap: "9px" }}>
								<svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
									<path d="M9 0v18M0 9h18" stroke="#fff" strokeWidth="1.4" />
									<rect x="4.5" y="4.5" width="9" height="9" fill="#000" stroke="#fff" strokeWidth="1.4" />
								</svg>
								<span style={{ fontSize: "17px", fontWeight: "600", letterSpacing: "-0.3px" }}>{"trased"}</span>
							</a>
							<div className="navlinks" style={{ display: "flex", gap: "28px", fontSize: "14px", flexWrap: "wrap" }}>
								<a href="#demo" style={{ color: "#a3a3a3" }}>
									{"Demo"}
								</a>
								<a href="#product" style={{ color: "#a3a3a3" }}>
									{"Product"}
								</a>
								<a href="#mcp" style={{ color: "#a3a3a3" }}>
									{"MCP"}
								</a>
								<a href="#agent" style={{ color: "#a3a3a3" }}>
									{"Agent view"}
								</a>
								<a href="#guard" style={{ color: "#a3a3a3" }}>
									{"Security"}
								</a>
								<a href="#pricing" style={{ color: "#a3a3a3" }}>
									{"Pricing"}
								</a>
								<a href="/docs/api" style={{ color: "#a3a3a3" }}>
									{"Docs"}
								</a>
							</div>
						</div>
						<a
							href={ctaHref}
							style={{
								background: "#fff",
								color: "#000",
								fontSize: "13px",
								fontWeight: "500",
								height: "32px",
								padding: "0 12px",
								display: "inline-flex",
								alignItems: "center",
								gap: "6px",
								borderRadius: "4px",
								whiteSpace: "nowrap"
							}}
						>
							{cta}{" "}
							<svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
								<path d="M3.5 1.5L7 5 3.5 8.5" fill="none" stroke="#000" strokeWidth="1.4" />
							</svg>
						</a>
					</nav>
				</header>
				{/* HERO */}
				<section id="top" style={{ position: "relative", overflow: "hidden", borderBottom: "1px solid #1a1a1a" }}>
					<div style={{ maxWidth: "1280px", margin: "0 auto", padding: "72px 32px 0", position: "relative", zIndex: "2" }}>
						<div style={{ display: "flex", alignItems: "center", gap: "8px", fontSize: "13px", color: "#a3a3a3", marginBottom: "18px" }}>
							<span style={{ width: "8px", height: "8px", background: "#fff" }}></span>
							{"Cloud browser for AI agents"}
						</div>
						<h1
							style={{ margin: "0", fontSize: "64px", lineHeight: "1.06", letterSpacing: "-1.8px", fontWeight: "500", maxWidth: "820px" }}
						>
							{"Cloud browsers for AI agents."}
							<br />
							{"Even behind a login."}
						</h1>
						<div style={{ width: "18px", height: "2px", background: "#fff", marginTop: "22px" }}></div>
					</div>
					<WaveField phase={0} horizonAt={0.18} style={{ display: "block", width: "100%", height: "440px", marginTop: "-110px" }} />
					<div
						style={{
							maxWidth: "1280px",
							margin: "0 auto",
							padding: "0 32px 56px",
							position: "relative",
							zIndex: "2",
							display: "flex",
							flexWrap: "wrap",
							justifyContent: "space-between",
							alignItems: "flex-end",
							gap: "32px"
						}}
					>
						<div style={{ flex: "1 1 460px", maxWidth: "600px" }}>
							<p style={{ margin: "0 0 22px", fontSize: "19px", lineHeight: "1.75" }}>
								<span className="hl">{"Your agent signs in to your app and does the work there."}</span>
								<br />
								<span className="hl">{"You connect the app once. Your agent never sees the password."}</span>
							</p>
							{notJoined && (
								<>
									<div style={{ display: "flex", gap: "8px", flexWrap: "wrap", maxWidth: "520px" }}>
										<label
											htmlFor="email-hero"
											style={{ position: "absolute", width: "1px", height: "1px", overflow: "hidden", clip: "rect(0 0 0 0)" }}
										>
											{"Work email"}
										</label>
										<input
											id="email-hero"
											type="email"
											placeholder="you@company.com"
											value={email}
											onChange={onEmail}
											style={{
												flex: "1 1 240px",
												height: "44px",
												boxSizing: "border-box",
												background: "#0d0d0d",
												border: "1px solid #333",
												borderRadius: "4px",
												color: "#fff",
												fontFamily: "inherit",
												fontSize: "15px",
												padding: "0 14px"
											}}
											onKeyDown={onKey}
										/>
										<button
											type="button"
											onClick={join}
											style={{
												height: "44px",
												padding: "0 16px",
												background: "#fff",
												color: "#000",
												border: "0",
												borderRadius: "4px",
												fontFamily: "inherit",
												fontSize: "14px",
												fontWeight: "500",
												cursor: "pointer",
												display: "inline-flex",
												alignItems: "center",
												gap: "8px"
											}}
										>
											{"Start free "}
											<svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
												<path d="M3.5 1.5L7 5 3.5 8.5" fill="none" stroke="#000" strokeWidth="1.4" />
											</svg>
										</button>
									</div>
									<p className="mono" style={{ margin: "10px 0 0", fontSize: "11.5px", color: hintColor }}>
										{hint}
									</p>
								</>
							)}
							{joined && (
								<>
									<p style={{ margin: "0", fontSize: "15px" }}>
										<span className="hl">
											{"Check your inbox. We sent a sign-in link to "}
											{email}
											{"."}
										</span>
									</p>
								</>
							)}
						</div>
						<a
							href="#agent"
							style={{
								display: "flex",
								alignItems: "center",
								border: "1px solid #333",
								borderRadius: "4px",
								fontSize: "13px",
								height: "36px"
							}}
						>
							<span
								className="mono"
								style={{
									background: "#fff",
									color: "#000",
									padding: "0 8px",
									height: "100%",
									display: "flex",
									alignItems: "center",
									fontSize: "11px",
									fontWeight: "500"
								}}
							>
								{"NEW"}
							</span>
							<span style={{ padding: "0 12px", color: "#d4d4d4" }}>{"See what an agent reads"}</span>
							<svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" style={{ marginRight: "12px" }}>
								<path d="M3.5 1.5L7 5 3.5 8.5" fill="none" stroke="#fff" strokeWidth="1.4" />
							</svg>
						</a>
					</div>
				</section>
				{/* DEMO */}
				<section id="demo" style={{ maxWidth: "1280px", margin: "0 auto", padding: "112px 32px 0" }}>
					<div style={{ display: "flex", alignItems: "center", gap: "8px", fontSize: "13px", color: "#a3a3a3", marginBottom: "14px" }}>
						<span style={{ width: "8px", height: "8px", border: "1px solid #fff" }}></span>
						{"Demo"}
					</div>
					<h2 style={{ margin: "0 0 40px", fontSize: "40px", lineHeight: "1.1", letterSpacing: "-1.2px", fontWeight: "500" }}>
						{"Watch your agent get past the login."}
					</h2>
					<div style={{ border: "1px solid #1f1f1f", background: "#0a0a0a", aspectRatio: "16 / 9", overflow: "hidden" }}>
						<DemoVideo
							src="/demo.mp4"
							poster="/demo-poster.jpg"
							style={{ display: "block", width: "100%", height: "100%", objectFit: "cover" }}
						/>
					</div>
				</section>
				{/* PRODUCT GRID */}
				<section id="product" style={{ maxWidth: "1280px", margin: "0 auto", padding: "112px 32px 0" }}>
					<div style={{ display: "flex", alignItems: "center", gap: "8px", fontSize: "13px", color: "#a3a3a3", marginBottom: "14px" }}>
						<span style={{ width: "8px", height: "8px", border: "1px solid #fff" }}></span>
						{"Browser automation"}
					</div>
					<h2 style={{ margin: "0 0 40px", fontSize: "40px", lineHeight: "1.1", letterSpacing: "-1.2px", fontWeight: "500" }}>
						{"Everything your agent needs from a page."}
					</h2>
					<div
						style={{
							display: "grid",
							gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 480px), 1fr))",
							gap: "1px",
							background: "#1f1f1f",
							border: "1px solid #1f1f1f"
						}}
					>
						<div
							style={{ background: "#0a0a0a", padding: "24px", display: "flex", flexDirection: "column", gap: "16px", minHeight: "340px" }}
						>
							<div className="mono" style={{ fontSize: "12px", display: "flex", gap: "10px", alignItems: "center" }}>
								<span style={{ width: "14px", height: "14px", border: "1px solid #fff", display: "inline-block" }}></span>
								<span style={{ fontWeight: "500" }}>{"LOOK"}</span>
								<span style={{ color: "#555" }}>{"|"}</span>
								<span style={{ color: "#a3a3a3" }}>{"Text view"}</span>
							</div>
							<p style={{ margin: "0", fontSize: "15px", lineHeight: "1.55", color: "#bdbdbd", maxWidth: "420px" }}>
								{"Your agent reads a whole page in about 1 KB, with every button numbered so it knows what it can press."}
							</p>
							<pre
								className="mono"
								style={{
									flex: "1",
									background: "#000",
									border: "1px solid #1f1f1f",
									padding: "16px",
									fontSize: "12px",
									lineHeight: "1.7",
									color: "#777"
								}}
							>
								{"heading "}
								<span style={{ color: "#fff" }}>{'"Reports"'}</span>
								{"\n"}
								<span style={{ color: "#fff" }}>{"[24]"}</span>
								{' button "Export CSV"\nrow "Churn by plan"\n  '}
								<span style={{ color: "#fff" }}>{"[96]"}</span>
								{' button "Delete"'}
							</pre>
						</div>
						<div
							style={{ background: "#0a0a0a", padding: "24px", display: "flex", flexDirection: "column", gap: "16px", minHeight: "340px" }}
						>
							<div className="mono" style={{ fontSize: "12px", display: "flex", gap: "10px", alignItems: "center" }}>
								<span style={{ width: "14px", height: "14px", border: "1px solid #fff", display: "inline-block" }}></span>
								<span style={{ fontWeight: "500" }}>{"ACT"}</span>
								<span style={{ color: "#555" }}>{"|"}</span>
								<span style={{ color: "#a3a3a3" }}>{"Input"}</span>
							</div>
							<p style={{ margin: "0", fontSize: "15px", lineHeight: "1.55", color: "#bdbdbd", maxWidth: "420px" }}>
								{
									"Your agent clicks and types the way a person does. When a dialog is in the way, it is told so before it presses the wrong thing."
								}
							</p>
							<div
								style={{
									flex: "1",
									background: "#000",
									border: "1px solid #1f1f1f",
									position: "relative",
									display: "flex",
									alignItems: "center",
									justifyContent: "center",
									gap: "12px",
									minHeight: "120px"
								}}
							>
								<span style={{ border: "1px solid #333", padding: "8px 14px", fontSize: "13px", color: "#8a8a8a" }}>{"Cancel"}</span>
								<span
									style={{
										background: "#fff",
										color: "#000",
										padding: "8px 14px",
										fontSize: "13px",
										fontWeight: "500",
										position: "relative"
									}}
								>
									{"Export CSV "}
									<svg
										width="22"
										height="22"
										viewBox="0 0 22 22"
										aria-hidden="true"
										style={{ position: "absolute", right: "-14px", bottom: "-16px" }}
									>
										<path d="M2 2l7 17 2.5-7 7-2.5z" fill="#000" stroke="#fff" strokeWidth="1.4" strokeLinejoin="round" />
									</svg>
								</span>
								<span className="mono" style={{ position: "absolute", left: "14px", bottom: "10px", fontSize: "11px", color: "#777" }}>
									{"click [24] → changed"}
								</span>
							</div>
						</div>
						<div
							style={{ background: "#0a0a0a", padding: "24px", display: "flex", flexDirection: "column", gap: "16px", minHeight: "340px" }}
						>
							<div className="mono" style={{ fontSize: "12px", display: "flex", gap: "10px", alignItems: "center" }}>
								<span style={{ width: "14px", height: "14px", border: "1px solid #fff", display: "inline-block" }}></span>
								<span style={{ fontWeight: "500" }}>{"SNAPSHOT"}</span>
								<span style={{ color: "#555" }}>{"|"}</span>
								<span style={{ color: "#a3a3a3" }}>{"Raw page"}</span>
							</div>
							<p style={{ margin: "0", fontSize: "15px", lineHeight: "1.55", color: "#bdbdbd", maxWidth: "420px" }}>
								{
									"You get the page itself: DOM with styles, accessibility tree, screenshot, images and fonts. Passwords are removed before it reaches you."
								}
							</p>
							<div
								style={{
									flex: "1",
									background: "#000",
									border: "1px solid #1f1f1f",
									position: "relative",
									minHeight: "120px",
									overflow: "hidden"
								}}
							>
								<div
									style={{ position: "absolute", left: "40px", top: "22px", width: "180px", height: "96px", border: "1px solid #333" }}
								></div>
								<div
									style={{
										position: "absolute",
										left: "62px",
										top: "34px",
										width: "180px",
										height: "96px",
										border: "1px solid #666",
										background: "#000"
									}}
								></div>
								<div
									style={{
										position: "absolute",
										left: "84px",
										top: "46px",
										width: "180px",
										height: "96px",
										border: "1px solid #fff",
										background: "#000",
										padding: "10px",
										boxSizing: "border-box",
										display: "flex",
										flexDirection: "column",
										gap: "6px"
									}}
								>
									<span style={{ height: "6px", width: "60%", background: "#fff" }}></span>
									<span style={{ height: "4px", width: "85%", background: "#444" }}></span>
									<span style={{ height: "4px", width: "70%", background: "#444" }}></span>
								</div>
								<div
									className="mono"
									style={{
										position: "absolute",
										right: "16px",
										top: "22px",
										fontSize: "11px",
										lineHeight: "2",
										color: "#777",
										textAlign: "right"
									}}
								>
									{"dom.json"}
									<br />
									{"ax.json"}
									<br />
									{"screen.png"}
									<br />
									{"fonts/"}
								</div>
							</div>
						</div>
						<div
							style={{ background: "#0a0a0a", padding: "24px", display: "flex", flexDirection: "column", gap: "16px", minHeight: "340px" }}
						>
							<div className="mono" style={{ fontSize: "12px", display: "flex", gap: "10px", alignItems: "center" }}>
								<span style={{ width: "14px", height: "14px", border: "1px solid #fff", display: "inline-block" }}></span>
								<span style={{ fontWeight: "500" }}>{"LIVE VIEW"}</span>
								<span style={{ color: "#555" }}>{"|"}</span>
								<span style={{ color: "#a3a3a3" }}>{"Embed"}</span>
							</div>
							<p style={{ margin: "0", fontSize: "15px", lineHeight: "1.55", color: "#bdbdbd", maxWidth: "420px" }}>
								{
									"Put the session inside your product with one iframe. When SSO or a code needs a person, your user steps in and hands it back."
								}
							</p>
							<div
								style={{
									flex: "1",
									background: "#000",
									border: "1px solid #1f1f1f",
									display: "flex",
									flexDirection: "column",
									minHeight: "120px"
								}}
							>
								<div
									style={{
										height: "22px",
										borderBottom: "1px solid #1f1f1f",
										display: "flex",
										alignItems: "center",
										gap: "5px",
										padding: "0 10px"
									}}
								>
									<span style={{ width: "6px", height: "6px", borderRadius: "50%", border: "1px solid #555" }}></span>
									<span style={{ width: "6px", height: "6px", borderRadius: "50%", border: "1px solid #555" }}></span>
									<span className="mono" style={{ marginLeft: "auto", fontSize: "10px", color: "#fff" }}>
										{"● LIVE"}
									</span>
								</div>
								<div style={{ flex: "1", display: "flex", alignItems: "center", justifyContent: "center", gap: "12px", padding: "14px" }}>
									<span className="mono" style={{ fontSize: "11px", color: "#8a8a8a" }}>
										{"SSO approval needed"}
									</span>
									<span style={{ background: "#fff", color: "#000", fontSize: "12px", fontWeight: "500", padding: "6px 12px" }}>
										{"Take over"}
									</span>
								</div>
							</div>
						</div>
					</div>
				</section>
				{/* MCP */}
				<section id="mcp" style={{ maxWidth: "1280px", margin: "0 auto", padding: "112px 32px 0" }}>
					<div style={{ display: "flex", flexWrap: "wrap", gap: "32px 64px", alignItems: "flex-end", marginBottom: "32px" }}>
						<div style={{ flex: "1 1 520px" }}>
							<div style={{ display: "flex", alignItems: "center", gap: "8px", fontSize: "13px", color: "#a3a3a3", marginBottom: "14px" }}>
								<span style={{ width: "8px", height: "8px", border: "1px solid #fff" }}></span>
								{"Browser MCP"}
							</div>
							<h2
								style={{ margin: "0", fontSize: "40px", lineHeight: "1.1", letterSpacing: "-1.2px", fontWeight: "500", maxWidth: "680px" }}
							>
								{"A browser MCP that signs in to your apps."}
							</h2>
						</div>
						<p style={{ flex: "1 1 380px", margin: "0", fontSize: "16px", lineHeight: "1.6", color: "#a3a3a3", maxWidth: "480px" }}>
							{
								"Add one line and your agent can open your app already signed in, read it, click through it and bring back what it finds. One address works in every MCP client."
							}
						</p>
					</div>
					<div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: "8px", marginBottom: "16px" }}>
						<span
							className="mono"
							style={{ fontSize: "11px", letterSpacing: "1px", textTransform: "uppercase", color: "#8a8a8a", marginRight: "8px" }}
						>
							{"Works with"}
						</span>
						<span
							style={{
								border: "1px solid #2a2a2a",
								background: "#0a0a0a",
								padding: "7px 12px",
								fontSize: "14px",
								color: "#fff",
								whiteSpace: "nowrap"
							}}
						>
							{"Claude Code"}
						</span>
						<span
							style={{
								border: "1px solid #2a2a2a",
								background: "#0a0a0a",
								padding: "7px 12px",
								fontSize: "14px",
								color: "#fff",
								whiteSpace: "nowrap"
							}}
						>
							{"Claude Desktop"}
						</span>
						<span
							style={{
								border: "1px solid #2a2a2a",
								background: "#0a0a0a",
								padding: "7px 12px",
								fontSize: "14px",
								color: "#fff",
								whiteSpace: "nowrap"
							}}
						>
							{"Cursor"}
						</span>
						<span
							style={{
								border: "1px solid #2a2a2a",
								background: "#0a0a0a",
								padding: "7px 12px",
								fontSize: "14px",
								color: "#fff",
								whiteSpace: "nowrap"
							}}
						>
							{"Codex"}
						</span>
						<span
							style={{
								border: "1px solid #2a2a2a",
								background: "#0a0a0a",
								padding: "7px 12px",
								fontSize: "14px",
								color: "#fff",
								whiteSpace: "nowrap"
							}}
						>
							{"Windsurf"}
						</span>
						<span
							style={{
								border: "1px solid #2a2a2a",
								background: "#0a0a0a",
								padding: "7px 12px",
								fontSize: "14px",
								color: "#fff",
								whiteSpace: "nowrap"
							}}
						>
							{"VS Code"}
						</span>
						<span
							style={{
								border: "1px solid #2a2a2a",
								background: "#0a0a0a",
								padding: "7px 12px",
								fontSize: "14px",
								color: "#fff",
								whiteSpace: "nowrap"
							}}
						>
							{"Gemini CLI"}
						</span>
						<span
							style={{
								border: "1px solid #2a2a2a",
								background: "#0a0a0a",
								padding: "7px 12px",
								fontSize: "14px",
								color: "#fff",
								whiteSpace: "nowrap"
							}}
						>
							{"Zed"}
						</span>
						<span
							style={{
								border: "1px solid #2a2a2a",
								background: "#0a0a0a",
								padding: "7px 12px",
								fontSize: "14px",
								color: "#fff",
								whiteSpace: "nowrap"
							}}
						>
							{"Hermes"}
						</span>
						<span style={{ padding: "7px 4px", fontSize: "14px", color: "#a3a3a3", whiteSpace: "nowrap" }}>{"and any MCP client"}</span>
					</div>
					<div style={{ border: "1px solid #1f1f1f", background: "#0a0a0a" }}>
						<div
							style={{
								padding: "22px 24px",
								borderBottom: "1px solid #1f1f1f",
								display: "flex",
								flexWrap: "wrap",
								gap: "12px",
								alignItems: "center",
								justifyContent: "space-between"
							}}
						>
							<pre className="mono" style={{ fontSize: "14px", color: "#e5e5e5", flex: "1 1 auto", minWidth: "0" }}>
								<span style={{ color: "#777" }}>{"$"}</span>
								{" claude mcp add --transport http trased https://api.trased.dev/mcp"}
							</pre>
							<span className="mono" style={{ fontSize: "11px", color: "#777" }}>
								{"OAuth or API key"}
							</span>
						</div>
						<div
							className="mono"
							style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 200px), 1fr))", fontSize: "12.5px" }}
						>
							<div style={{ padding: "18px 24px", borderRight: "1px solid #1f1f1f" }}>
								<div style={{ color: "#fff", marginBottom: "6px" }}>{"open"}</div>
								<div style={{ color: "#8a8a8a", fontFamily: "'IBM Plex Sans', sans-serif", fontSize: "13px" }}>
									{"Start Chrome on a connected app"}
								</div>
							</div>
							<div style={{ padding: "18px 24px", borderRight: "1px solid #1f1f1f" }}>
								<div style={{ color: "#fff", marginBottom: "6px" }}>{"look · click · type"}</div>
								<div style={{ color: "#8a8a8a", fontFamily: "'IBM Plex Sans', sans-serif", fontSize: "13px" }}>
									{"Read the page, click and type by id"}
								</div>
							</div>
							<div style={{ padding: "18px 24px", borderRight: "1px solid #1f1f1f" }}>
								<div style={{ color: "#fff", marginBottom: "6px" }}>{"read · screenshot"}</div>
								<div style={{ color: "#8a8a8a", fontFamily: "'IBM Plex Sans', sans-serif", fontSize: "13px" }}>
									{"The page as markdown, and as an image"}
								</div>
							</div>
							<div style={{ padding: "18px 24px" }}>
								<div style={{ color: "#fff", marginBottom: "6px" }}>{"close"}</div>
								<div style={{ color: "#8a8a8a", fontFamily: "'IBM Plex Sans', sans-serif", fontSize: "13px" }}>{"Wipe the browser"}</div>
							</div>
						</div>
					</div>
				</section>
				{/* AGENT VIEW */}
				<section id="agent" style={{ maxWidth: "1280px", margin: "0 auto", padding: "112px 32px 0" }}>
					<div
						style={{
							display: "flex",
							justifyContent: "space-between",
							alignItems: "flex-end",
							gap: "24px",
							flexWrap: "wrap",
							marginBottom: "28px"
						}}
					>
						<div>
							<div style={{ display: "flex", alignItems: "center", gap: "8px", fontSize: "13px", color: "#a3a3a3", marginBottom: "14px" }}>
								<span style={{ width: "8px", height: "8px", border: "1px solid #fff" }}></span>
								{"Agent view"}
							</div>
							<h2 style={{ margin: "0", fontSize: "40px", lineHeight: "1.1", letterSpacing: "-1.2px", fontWeight: "500" }}>
								{"What your user sees. What your agent reads."}
							</h2>
						</div>
						<div
							role="group"
							aria-label="View"
							style={{ display: "flex", border: "1px solid #333", borderRadius: "4px", overflow: "hidden", fontSize: "13px" }}
						>
							<button
								type="button"
								onClick={showHuman}
								style={{ height: "36px", padding: "0 16px", border: "0", cursor: "pointer", font: "inherit", background: hBg, color: hFg }}
							>
								{"Your user"}
							</button>
							<button
								type="button"
								onClick={showAgent}
								style={{ height: "36px", padding: "0 16px", border: "0", cursor: "pointer", font: "inherit", background: aBg, color: aFg }}
							>
								{"Your agent"}
							</button>
						</div>
					</div>
					<div style={{ display: "flex", flexWrap: "wrap", border: "1px solid #1f1f1f", background: "#0a0a0a" }}>
						<div className={modeClass} style={{ flex: "999 1 700px", minWidth: "0", borderRight: "1px solid #1f1f1f" }}>
							<div
								style={{
									height: "36px",
									display: "flex",
									alignItems: "center",
									gap: "6px",
									padding: "0 14px",
									borderBottom: "1px solid #1f1f1f"
								}}
							>
								<span style={{ width: "9px", height: "9px", borderRadius: "50%", border: "1px solid #444" }}></span>
								<span style={{ width: "9px", height: "9px", borderRadius: "50%", border: "1px solid #444" }}></span>
								<span style={{ width: "9px", height: "9px", borderRadius: "50%", border: "1px solid #444" }}></span>
								<span className="mono" style={{ marginLeft: "12px", fontSize: "11px", color: "#8a8a8a" }}>
									{"app.acme.test/reports"}
								</span>
							</div>
							<div style={{ display: "flex", minHeight: "440px" }}>
								<div
									style={{
										flex: "0 0 150px",
										borderRight: "1px solid #1a1a1a",
										padding: "20px 14px",
										display: "flex",
										flexDirection: "column",
										gap: "6px",
										fontSize: "13px"
									}}
								>
									<div className="fx dim" style={{ fontWeight: "600", marginBottom: "12px" }}>
										{"Acme"}
									</div>
									<span className="ix fx" style={{ padding: "6px 10px", background: "#1a1a1a" }}>
										<span className="tag">{"39"}</span>
										{"Reports"}
									</span>
									<span className="ix fx" style={{ padding: "6px 10px", color: "#8a8a8a" }}>
										<span className="tag">{"41"}</span>
										{"Settings"}
									</span>
									<span className="ix fx" style={{ padding: "6px 10px", color: "#8a8a8a" }}>
										<span className="tag">{"43"}</span>
										{"Partners"}
									</span>
								</div>
								<div
									style={{ flex: "1 1 auto", minWidth: "0", padding: "22px 24px", display: "flex", flexDirection: "column", gap: "18px" }}
								>
									<div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "12px", flexWrap: "wrap" }}>
										<div className="fx dim" style={{ fontSize: "20px", fontWeight: "600" }}>
											{"Reports"}
										</div>
										<div style={{ display: "flex", gap: "10px", fontSize: "12px" }}>
											<span className="ix fx" style={{ border: "1px solid #333", padding: "6px 12px", color: "#bdbdbd" }}>
												<span className="tag">{"20"}</span>
												{"Q3 ▾"}
											</span>
											<span className="ix fx" style={{ background: "#fff", color: "#000", padding: "6px 12px", fontWeight: "600" }}>
												<span className="tag">{"24"}</span>
												{"Export CSV"}
											</span>
											<span className="ix fx" style={{ border: "1px solid #333", padding: "6px 12px" }}>
												<span className="tag">{"25"}</span>
												{"New report"}
											</span>
										</div>
									</div>
									<div
										className="fx dim"
										style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 140px), 1fr))", gap: "10px" }}
									>
										<div
											style={{
												background: "#f2f2f2",
												color: "#000",
												padding: "14px",
												display: "flex",
												flexDirection: "column",
												gap: "4px"
											}}
										>
											<span style={{ fontSize: "11px" }}>{"Revenue"}</span>
											<span style={{ fontSize: "28px", fontWeight: "500", letterSpacing: "-0.8px" }}>{"$1.24M"}</span>
											<span style={{ fontSize: "11px" }}>{"+12% vs Q2"}</span>
										</div>
										<div style={{ border: "1px solid #262626", padding: "14px", display: "flex", flexDirection: "column", gap: "8px" }}>
											<span style={{ fontSize: "11px", color: "#9a9a9a" }}>{"Active users"}</span>
											<div style={{ height: "46px", display: "flex", alignItems: "flex-end", gap: "5px" }}>
												<span style={{ flex: "1", height: "40%", background: "#3a3a3a" }}></span>
												<span style={{ flex: "1", height: "62%", background: "#4a4a4a" }}></span>
												<span style={{ flex: "1", height: "50%", background: "#3a3a3a" }}></span>
												<span style={{ flex: "1", height: "88%", background: "#d4d4d4" }}></span>
												<span style={{ flex: "1", height: "72%", background: "#6a6a6a" }}></span>
											</div>
										</div>
										<div style={{ border: "1px solid #262626", padding: "14px", display: "flex", flexDirection: "column", gap: "8px" }}>
											<span style={{ fontSize: "11px", color: "#9a9a9a" }}>{"Churn"}</span>
											<svg viewBox="0 0 160 46" style={{ width: "100%", height: "46px" }} aria-hidden="true">
												<polyline points="0,34 26,28 52,31 78,18 104,23 130,9 160,13" fill="none" stroke="#fff" strokeWidth="1.5" />
											</svg>
										</div>
									</div>
									<div style={{ border: "1px solid #1f1f1f", fontSize: "12.5px" }}>
										<div
											style={{
												display: "grid",
												gridTemplateColumns: "2fr 1fr 1fr 80px",
												alignItems: "center",
												padding: "9px 12px",
												borderBottom: "1px solid #1a1a1a"
											}}
										>
											<span className="fx dim">{"Churn by plan"}</span>
											<span className="fx dim">{"● Live"}</span>
											<span className="fx dim" style={{ color: "#8a8a8a" }}>
												{"2 days ago"}
											</span>
											<span className="ix fx" style={{ justifySelf: "start", border: "1px solid #333", padding: "4px 9px" }}>
												<span className="tag">{"96"}</span>
												{"Delete"}
											</span>
										</div>
										<div
											style={{
												display: "grid",
												gridTemplateColumns: "2fr 1fr 1fr 80px",
												alignItems: "center",
												padding: "9px 12px",
												borderBottom: "1px solid #1a1a1a"
											}}
										>
											<span className="fx dim">{"Revenue by region"}</span>
											<span className="fx dim">{"● Live"}</span>
											<span className="fx dim" style={{ color: "#8a8a8a" }}>
												{"5 days ago"}
											</span>
											<span className="ix fx" style={{ justifySelf: "start", border: "1px solid #333", padding: "4px 9px" }}>
												<span className="tag">{"107"}</span>
												{"Delete"}
											</span>
										</div>
										<div style={{ display: "grid", gridTemplateColumns: "2fr 1fr 1fr 80px", alignItems: "center", padding: "9px 12px" }}>
											<span className="fx dim">{"Trial conversion"}</span>
											<span className="fx dim" style={{ color: "#8a8a8a" }}>
												{"○ Draft"}
											</span>
											<span className="fx dim" style={{ color: "#8a8a8a" }}>
												{"1 week ago"}
											</span>
											<span className="ix fx" style={{ justifySelf: "start", border: "1px solid #333", padding: "4px 9px" }}>
												<span className="tag">{"118"}</span>
												{"Delete"}
											</span>
										</div>
									</div>
								</div>
							</div>
						</div>
						<div
							style={{
								flex: "1 1 320px",
								minWidth: "0",
								padding: "20px 22px",
								display: "flex",
								flexDirection: "column",
								gap: "14px",
								background: "#000"
							}}
						>
							<div className="mono" style={{ fontSize: "11px", color: "#8a8a8a", display: "flex", justifyContent: "space-between" }}>
								<span>{"GET /look"}</span>
								<span>{"1.0 KB"}</span>
							</div>
							<pre className="mono" style={{ fontSize: "12px", lineHeight: "1.75", color: "#777" }}>
								{"heading "}
								<span style={{ color: "#fff" }}>{'"Reports"'}</span>
								{"\n"}
								<span style={{ color: "#fff" }}>{"[39]"}</span>
								{' link "Reports" current\n'}
								<span style={{ color: "#fff" }}>{"[41]"}</span>
								{' link "Settings"\n'}
								<span style={{ color: "#fff" }}>{"[43]"}</span>
								{' link "Partners"\n'}
								<span style={{ color: "#fff" }}>{"[20]"}</span>
								{' combobox "Range" = Q3\n'}
								<span style={{ color: "#fff" }}>{"[24]"}</span>
								{' button "Export CSV"\n'}
								<span style={{ color: "#fff" }}>{"[25]"}</span>
								{' button "New report"\ntable "Reports"\n  row "Churn by plan"\n    '}
								<span style={{ color: "#fff" }}>{"[96]"}</span>
								{' button "Delete"\n  row "Revenue by region"\n    '}
								<span style={{ color: "#fff" }}>{"[107]"}</span>
								{' button "Delete"\n  row "Trial conversion"\n    '}
								<span style={{ color: "#fff" }}>{"[118]"}</span>
								{' button "Delete"'}
							</pre>
						</div>
					</div>
				</section>
				{/* STATS */}
				<section style={{ maxWidth: "1280px", margin: "0 auto", padding: "112px 32px 0" }}>
					<div style={{ display: "flex", alignItems: "center", gap: "8px", fontSize: "13px", color: "#a3a3a3", marginBottom: "14px" }}>
						<span style={{ width: "8px", height: "8px", border: "1px solid #fff" }}></span>
						{"Measured in our test runs"}
					</div>
					<h2 style={{ margin: "0 0 32px", fontSize: "40px", lineHeight: "1.1", letterSpacing: "-1.2px", fontWeight: "500" }}>
						{"Your agent doesn't wait on the browser."}
					</h2>
					<div
						style={{
							display: "grid",
							gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 230px), 1fr))",
							border: "1px solid #1f1f1f",
							background: "#0a0a0a",
							position: "relative",
							overflow: "hidden"
						}}
					>
						<svg
							viewBox="0 0 600 160"
							preserveAspectRatio="none"
							aria-hidden="true"
							style={{ position: "absolute", right: "0", bottom: "0", width: "55%", height: "100%", opacity: "0.5" }}
						>
							<g stroke="#2a2a2a" strokeWidth="1" fill="none">
								<path d="M0 160L600 20M80 160L600 50M160 160L600 80M240 160L600 105M320 160L600 125M400 160L600 140M480 160L600 152" />
								<path d="M600 20L600 160M520 39L520 160M440 58L440 160M360 76L360 160M280 95L280 160M200 113L200 160M120 132L120 160" />
							</g>
						</svg>
						<div style={{ padding: "28px 24px", borderRight: "1px solid #1f1f1f", position: "relative" }}>
							<div style={{ fontSize: "36px", fontWeight: "500", letterSpacing: "-1px" }}>{"26 ms"}</div>
							<div style={{ fontSize: "13px", color: "#8a8a8a", marginTop: "6px" }}>{"to read a page as text"}</div>
						</div>
						<div style={{ padding: "28px 24px", borderRight: "1px solid #1f1f1f", position: "relative" }}>
							<div style={{ fontSize: "36px", fontWeight: "500", letterSpacing: "-1px" }}>{"1 KB"}</div>
							<div style={{ fontSize: "13px", color: "#8a8a8a", marginTop: "6px" }}>{"per look on a dashboard"}</div>
						</div>
						<div style={{ padding: "28px 24px", borderRight: "1px solid #1f1f1f", position: "relative" }}>
							<div style={{ fontSize: "36px", fontWeight: "500", letterSpacing: "-1px" }}>{"2.2 ms"}</div>
							<div style={{ fontSize: "13px", color: "#8a8a8a", marginTop: "6px" }}>{"for a full DOM snapshot"}</div>
						</div>
						<div style={{ padding: "28px 24px", position: "relative" }}>
							<div style={{ fontSize: "36px", fontWeight: "500", letterSpacing: "-1px" }}>{"60 fps"}</div>
							<div style={{ fontSize: "13px", color: "#8a8a8a", marginTop: "6px" }}>{"live view while the page moves"}</div>
						</div>
					</div>
				</section>
				{/* GUARD */}
				<section id="guard" style={{ maxWidth: "1280px", margin: "0 auto", padding: "112px 32px 0" }}>
					<div style={{ display: "flex", flexWrap: "wrap", gap: "24px 64px", alignItems: "flex-end", marginBottom: "32px" }}>
						<div style={{ flex: "1 1 520px" }}>
							<div style={{ display: "flex", alignItems: "center", gap: "8px", fontSize: "13px", color: "#a3a3a3", marginBottom: "14px" }}>
								<span style={{ width: "8px", height: "8px", border: "1px solid #fff" }}></span>
								{"Security"}
							</div>
							<h2 style={{ margin: "0", fontSize: "40px", lineHeight: "1.1", letterSpacing: "-1.2px", fontWeight: "500" }}>
								{"You decide what your agent is allowed to do."}
							</h2>
						</div>
						<p style={{ flex: "1 1 380px", margin: "0", fontSize: "16px", lineHeight: "1.6", color: "#a3a3a3", maxWidth: "480px" }}>
							{
								"Keep a connection on its own site, make it read-only, or hold destructive clicks for a person. Every refusal is in the session log for your security review."
							}
						</p>
					</div>
					<div className="mono guard" style={{ border: "1px solid #1f1f1f", background: "#0a0a0a", fontSize: "12.5px" }}>
						<div
							style={{
								display: "grid",
								gridTemplateColumns: "minmax(0, 1.2fr) minmax(0, 0.8fr) 1px minmax(0, 1.3fr)",
								padding: "12px 20px",
								fontSize: "10.5px",
								letterSpacing: "1px",
								color: "#777",
								borderBottom: "1px solid #1f1f1f"
							}}
						>
							<span>{"FROM THE BROWSER"}</span>
							<span></span>
							<span></span>
							<span style={{ paddingLeft: "20px" }}>{"GUARD"}</span>
						</div>
						<div
							style={{
								display: "grid",
								gridTemplateColumns: "minmax(0, 1.2fr) minmax(0, 0.8fr) 1px minmax(0, 1.3fr)",
								alignItems: "center",
								minHeight: "48px",
								padding: "0 20px",
								borderBottom: "1px solid #161616"
							}}
						>
							<span>{"GET /reports"}</span>
							<span style={{ borderTop: "1px solid #fff", marginLeft: "16px" }}></span>
							<span style={{ background: "#fff", alignSelf: "stretch" }}></span>
							<span style={{ display: "flex", alignItems: "center", gap: "10px" }}>
								<span style={{ flex: "0 0 56px", borderTop: "1px solid #fff" }}></span>
								<span style={{ color: "#a3a3a3" }}>{"200 · app.acme.test"}</span>
							</span>
						</div>
						<div
							style={{
								display: "grid",
								gridTemplateColumns: "minmax(0, 1.2fr) minmax(0, 0.8fr) 1px minmax(0, 1.3fr)",
								alignItems: "center",
								minHeight: "48px",
								padding: "0 20px",
								borderBottom: "1px solid #161616"
							}}
						>
							<span>{"DELETE /api/reports/1"}</span>
							<span style={{ borderTop: "1px dashed #555", marginLeft: "16px" }}></span>
							<span style={{ background: "#fff", alignSelf: "stretch" }}></span>
							<span style={{ paddingLeft: "20px", display: "flex", gap: "12px", alignItems: "center" }}>
								<span style={{ background: "#fff", color: "#000", padding: "2px 7px", fontSize: "11px" }}>{"REFUSED"}</span>
								<span style={{ color: "#8a8a8a" }}>{"read-only session"}</span>
							</span>
						</div>
						<div
							style={{
								display: "grid",
								gridTemplateColumns: "minmax(0, 1.2fr) minmax(0, 0.8fr) 1px minmax(0, 1.3fr)",
								alignItems: "center",
								minHeight: "48px",
								padding: "0 20px",
								borderBottom: "1px solid #161616"
							}}
						>
							<span>
								{"POST /beacon "}
								<span style={{ color: "#777" }}>{"· worker"}</span>
							</span>
							<span style={{ borderTop: "1px dashed #555", marginLeft: "16px" }}></span>
							<span style={{ background: "#fff", alignSelf: "stretch" }}></span>
							<span style={{ paddingLeft: "20px", display: "flex", gap: "12px", alignItems: "center" }}>
								<span style={{ background: "#fff", color: "#000", padding: "2px 7px", fontSize: "11px" }}>{"REFUSED"}</span>
								<span style={{ color: "#8a8a8a" }}>{"read-only, workers too"}</span>
							</span>
						</div>
						<div
							style={{
								display: "grid",
								gridTemplateColumns: "minmax(0, 1.2fr) minmax(0, 0.8fr) 1px minmax(0, 1.3fr)",
								alignItems: "center",
								minHeight: "48px",
								padding: "0 20px",
								borderBottom: "1px solid #161616"
							}}
						>
							<span>{"NAVIGATE partner.example.com"}</span>
							<span style={{ borderTop: "1px dashed #555", marginLeft: "16px" }}></span>
							<span style={{ background: "#fff", alignSelf: "stretch" }}></span>
							<span style={{ paddingLeft: "20px", display: "flex", gap: "12px", alignItems: "center" }}>
								<span style={{ background: "#fff", color: "#000", padding: "2px 7px", fontSize: "11px" }}>{"REFUSED"}</span>
								<span style={{ color: "#8a8a8a" }}>{"outside allowed origins"}</span>
							</span>
						</div>
						<div
							style={{
								display: "grid",
								gridTemplateColumns: "minmax(0, 1.2fr) minmax(0, 0.8fr) 1px minmax(0, 1.3fr)",
								alignItems: "center",
								minHeight: "48px",
								padding: "0 20px",
								borderBottom: "1px solid #161616"
							}}
						>
							<span>{'CLICK "Delete workspace"'}</span>
							<span style={{ borderTop: "1px dashed #555", marginLeft: "16px" }}></span>
							<span style={{ background: "#fff", alignSelf: "stretch" }}></span>
							<span style={{ paddingLeft: "20px", display: "flex", gap: "12px", alignItems: "center" }}>
								<span style={{ border: "1px solid #fff", padding: "1px 7px", fontSize: "11px" }}>{"HELD"}</span>
								<span style={{ color: "#8a8a8a" }}>{"waiting for a person"}</span>
							</span>
						</div>
						<div
							style={{
								display: "grid",
								gridTemplateColumns: "minmax(0, 1.2fr) minmax(0, 0.8fr) 1px minmax(0, 1.3fr)",
								alignItems: "center",
								minHeight: "48px",
								padding: "0 20px"
							}}
						>
							<span>{"GET http://192.168.1.1/"}</span>
							<span style={{ borderTop: "1px dashed #555", marginLeft: "16px" }}></span>
							<span style={{ background: "#fff", alignSelf: "stretch" }}></span>
							<span style={{ paddingLeft: "20px", display: "flex", gap: "12px", alignItems: "center" }}>
								<span style={{ background: "#fff", color: "#000", padding: "2px 7px", fontSize: "11px" }}>{"REFUSED"}</span>
								<span style={{ color: "#8a8a8a" }}>{"private network"}</span>
							</span>
						</div>
					</div>
				</section>
				{/* GET STARTED */}
				<section id="pricing" style={{ maxWidth: "1280px", margin: "0 auto", padding: "128px 32px 120px" }}>
					<div
						className="mono"
						style={{ fontSize: "12px", letterSpacing: "0.08em", textTransform: "uppercase", color: "#8a8a8a", marginBottom: "18px" }}
					>
						{"Pricing"}
					</div>
					<h2 style={{ margin: "0 0 14px", fontSize: "40px", lineHeight: "1.1", letterSpacing: "-1.2px", fontWeight: "500" }}>
						{"Start free. Upgrade when your agent gets busy."}
					</h2>
					<p style={{ margin: "0 0 44px", fontSize: "17px", color: "#a3a3a3", maxWidth: "640px" }}>
						{"You pay for the minutes a browser is open. Reading a page or taking a screenshot uses about ten seconds."}
					</p>
					<div style={{ border: "1px solid #1f1f1f", position: "relative", display: "flex", flexWrap: "wrap" }}>
						<span style={{ position: "absolute", top: "-1px", left: "-1px", width: "18px", height: "2px", background: "#fff" }}></span>
						<div style={{ flex: "1 1 250px", padding: "32px 26px 36px", display: "flex", flexDirection: "column" }}>
							<div className="mono" style={{ fontSize: "12px", letterSpacing: "0.08em", textTransform: "uppercase", color: "#8a8a8a" }}>
								{"Free"}
							</div>
							<div style={{ margin: "18px 0 6px", display: "flex", alignItems: "baseline", gap: "8px" }}>
								<span style={{ fontSize: "48px", lineHeight: "1", letterSpacing: "-1.6px", fontWeight: "500" }}>{"$0"}</span>
								<span style={{ fontSize: "14px", color: "#8a8a8a" }}>{"a month"}</span>
							</div>
							<p style={{ margin: "0 0 26px", fontSize: "15px", color: "#a3a3a3" }}>{"Build and test your integration."}</p>
							<div style={{ display: "flex", flexDirection: "column", gap: "12px", fontSize: "15px", marginBottom: "32px" }}>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"100 browser minutes a month"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"1 browser at a time"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"REST API and MCP server"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"Screenshots, markdown, cookie banners handled"}
								</span>
							</div>
							<a
								href="/login"
								style={{
									marginTop: "auto",
									display: "inline-flex",
									alignItems: "center",
									justifyContent: "center",
									gap: "8px",
									height: "44px",
									padding: "0 16px",
									background: "#1c1c1c",
									color: "#fff",
									borderRadius: "4px",
									fontSize: "14px",
									fontWeight: "500"
								}}
							>
								{"Start free "}
								<svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
									<path d="M3.5 1.5L7 5 3.5 8.5" fill="none" stroke="#fff" strokeWidth="1.4" />
								</svg>
							</a>
						</div>
						<div
							style={{
								flex: "1 1 250px",
								borderLeft: "1px solid #1f1f1f",
								padding: "32px 26px 36px",
								display: "flex",
								flexDirection: "column"
							}}
						>
							<div className="mono" style={{ fontSize: "12px", letterSpacing: "0.08em", textTransform: "uppercase", color: "#8a8a8a" }}>
								{"Starter"}
							</div>
							<div style={{ margin: "18px 0 6px", display: "flex", alignItems: "baseline", gap: "8px" }}>
								<span style={{ fontSize: "48px", lineHeight: "1", letterSpacing: "-1.6px", fontWeight: "500" }}>{"$19"}</span>
								<span style={{ fontSize: "14px", color: "#8a8a8a" }}>{"a month"}</span>
							</div>
							<p style={{ margin: "0 0 26px", fontSize: "15px", color: "#a3a3a3" }}>{"For one agent doing real work."}</p>
							<div style={{ display: "flex", flexDirection: "column", gap: "12px", fontSize: "15px", marginBottom: "32px" }}>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"100 browser hours a month"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"2 browsers at a time"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"Everything in Free"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"Cancel any time"}
								</span>
							</div>
							<a
								href="/login?plan=starter"
								style={{
									marginTop: "auto",
									display: "inline-flex",
									alignItems: "center",
									justifyContent: "center",
									gap: "8px",
									height: "44px",
									padding: "0 16px",
									background: "#fff",
									color: "#000",
									borderRadius: "4px",
									fontSize: "14px",
									fontWeight: "500"
								}}
							>
								{"Start with Starter "}
								<svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
									<path d="M3.5 1.5L7 5 3.5 8.5" fill="none" stroke="#000" strokeWidth="1.4" />
								</svg>
							</a>
						</div>
						<div
							style={{
								flex: "1 1 250px",
								borderLeft: "1px solid #1f1f1f",
								padding: "32px 26px 36px",
								display: "flex",
								flexDirection: "column"
							}}
						>
							<div className="mono" style={{ fontSize: "12px", letterSpacing: "0.08em", textTransform: "uppercase", color: "#8a8a8a" }}>
								{"Pro"}
							</div>
							<div style={{ margin: "18px 0 6px", display: "flex", alignItems: "baseline", gap: "8px" }}>
								<span style={{ fontSize: "48px", lineHeight: "1", letterSpacing: "-1.6px", fontWeight: "500" }}>{"$79"}</span>
								<span style={{ fontSize: "14px", color: "#8a8a8a" }}>{"a month"}</span>
							</div>
							<p style={{ margin: "0 0 26px", fontSize: "15px", color: "#a3a3a3" }}>{"For agents that run all day."}</p>
							<div style={{ display: "flex", flexDirection: "column", gap: "12px", fontSize: "15px", marginBottom: "32px" }}>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"500 browser hours a month"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"5 browsers at a time"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"Everything in Starter"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="#fff" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#000" strokeWidth="1.6" />
									</svg>
									{"Email support from the people who build it"}
								</span>
							</div>
							<a
								href="/login?plan=pro"
								style={{
									marginTop: "auto",
									display: "inline-flex",
									alignItems: "center",
									justifyContent: "center",
									gap: "8px",
									height: "44px",
									padding: "0 16px",
									background: "#1c1c1c",
									color: "#fff",
									borderRadius: "4px",
									fontSize: "14px",
									fontWeight: "500"
								}}
							>
								{"Start with Pro "}
								<svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
									<path d="M3.5 1.5L7 5 3.5 8.5" fill="none" stroke="#fff" strokeWidth="1.4" />
								</svg>
							</a>
						</div>
						<div
							style={{
								flex: "1 1 250px",
								borderLeft: "1px solid #1f1f1f",
								padding: "32px 26px 36px",
								display: "flex",
								flexDirection: "column"
							}}
						>
							<div className="mono" style={{ fontSize: "12px", letterSpacing: "0.08em", textTransform: "uppercase", color: "#8a8a8a" }}>
								{"Custom"}
							</div>
							<div style={{ margin: "18px 0 6px", display: "flex", alignItems: "baseline", gap: "8px" }}>
								<span style={{ fontSize: "30px", lineHeight: "48px", letterSpacing: "-0.8px", fontWeight: "500" }}>{"Talk to us"}</span>
							</div>
							<p style={{ margin: "0 0 26px", fontSize: "15px", color: "#a3a3a3" }}>{"For products that give their own customers a browser."}</p>
							<div style={{ display: "flex", flexDirection: "column", gap: "12px", fontSize: "15px", marginBottom: "32px" }}>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="none" stroke="#666" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#d4d4d4" strokeWidth="1.6" />
									</svg>
									{"Browsers at a time sized to your product"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="none" stroke="#666" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#d4d4d4" strokeWidth="1.6" />
									</svg>
									{"Browser hours priced by volume"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="none" stroke="#666" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#d4d4d4" strokeWidth="1.6" />
									</svg>
									{"Everything in Pro"}
								</span>
								<span style={{ display: "flex", gap: "12px", alignItems: "center" }}>
									<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" style={{ flex: "none" }}>
										<rect x="0.5" y="0.5" width="15" height="15" fill="none" stroke="#666" />
										<path d="M4 8.2l2.6 2.4L12 5.4" fill="none" stroke="#d4d4d4" strokeWidth="1.6" />
									</svg>
									{"A direct line to the founder"}
								</span>
							</div>
							<a
								href="mailto:founders@trased.dev?subject=Trased%20Custom"
								style={{
									marginTop: "auto",
									display: "inline-flex",
									alignItems: "center",
									justifyContent: "center",
									gap: "8px",
									height: "44px",
									padding: "0 16px",
									background: "transparent",
									border: "1px solid #3a3a3a",
									color: "#fff",
									borderRadius: "4px",
									fontSize: "14px",
									fontWeight: "500"
								}}
							>
								{"Talk to us "}
								<svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
									<path d="M3.5 1.5L7 5 3.5 8.5" fill="none" stroke="#fff" strokeWidth="1.4" />
								</svg>
							</a>
						</div>
					</div>
				</section>
				{/* FOOTER */}
				<footer style={{ borderTop: "1px solid #1a1a1a", position: "relative", overflow: "hidden" }}>
					<WaveField phase={2.3} horizonAt={0.08} style={{ display: "block", width: "100%", height: "320px" }} />
					<div
						style={{
							maxWidth: "1280px",
							margin: "0 auto",
							padding: "56px 32px 40px",
							display: "flex",
							flexWrap: "wrap",
							justifyContent: "space-between",
							gap: "40px"
						}}
					>
						<div style={{ flex: "1 1 320px", maxWidth: "380px" }}>
							<div style={{ display: "flex", alignItems: "center", gap: "9px", marginBottom: "14px" }}>
								<svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
									<path d="M9 0v18M0 9h18" stroke="#fff" strokeWidth="1.4" />
									<rect x="4.5" y="4.5" width="9" height="9" fill="#000" stroke="#fff" strokeWidth="1.4" />
								</svg>
								<span style={{ fontSize: "17px", fontWeight: "600" }}>{"trased"}</span>
							</div>
							<p style={{ margin: "0", fontSize: "14px", lineHeight: "1.6", color: "#8a8a8a" }}>
								{"Cloud browsers and a browser MCP for AI agents."}
							</p>
						</div>
						<div style={{ display: "flex", gap: "64px", flexWrap: "wrap", fontSize: "14px" }}>
							<div style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
								<span style={{ color: "#8a8a8a", fontSize: "13px" }}>{"Product"}</span>
								<a href="#product">{"The API"}</a>
								<a href="#mcp">{"Browser MCP"}</a>
								<a href="#agent">{"Agent view"}</a>
								<a href="#guard">{"Security"}</a>
							</div>
							<div style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
								<span style={{ color: "#8a8a8a", fontSize: "13px" }}>{"Developers"}</span>
								<a href="/docs/api">{"Docs"}</a>
								<a href="/browser-mcp">{"Browser MCP setup"}</a>
								<a href="/pricing">{"Pricing"}</a>
								<a href="/login">{"Sign in"}</a>
							</div>
							<div style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
								<span style={{ color: "#8a8a8a", fontSize: "13px" }}>{"Guides"}</span>
								<a href="/cloud-browser-for-ai-agents">{"Cloud browser for AI agents"}</a>
								<a href="/playwright-mcp-alternative">{"Playwright MCP alternative"}</a>
								<a href="/browserbase-alternative">{"Browserbase alternative"}</a>
								<a href="/url-to-markdown-api">{"URL to markdown API"}</a>
								<a href="/website-screenshot-api">{"Website screenshot API"}</a>
							</div>
						</div>
					</div>
					<div
						className="mono"
						style={{
							maxWidth: "1280px",
							margin: "0 auto",
							padding: "18px 32px 32px",
							display: "flex",
							justifyContent: "space-between",
							gap: "16px",
							flexWrap: "wrap",
							fontSize: "11.5px",
							color: "#777",
							borderTop: "1px solid #141414"
						}}
					>
						<span>{"trased.dev"}</span>
						<span style={{ display: "flex", gap: "18px", flexWrap: "wrap" }}>
							<a href="/changelog" style={{ color: "#777" }}>
								{"Changelog"}
							</a>
							<a href="/privacy-policy" style={{ color: "#777" }}>
								{"Privacy"}
							</a>
							<a href="/terms" style={{ color: "#777" }}>
								{"Terms"}
							</a>
							<span>{"© 2026 Trased"}</span>
						</span>
					</div>
				</footer>
			</div>
		</>
	);
}
