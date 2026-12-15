import { useState } from "react";

const RETURNS = [
	["Page text", "A whole screen in about 1 KB, with a number on every control the agent can click or type into."],
	["Markdown", "The full page as clean markdown, below the fold included, for when the agent needs to read."],
	["Screenshot", "A picture of the screen or the whole page, for when layout or an image matters."]
] as const;

/** The same page twice: as a person sees it, and as the agent reads it. The switch shows either. */
export default function AgentView() {
	const [view, setView] = useState<"agent" | "human">("agent");
	const agent = view === "agent";
	const modeClass = agent ? "agent" : "human";
	const hBg = agent ? "#000" : "#fff";
	const hFg = agent ? "#fff" : "#000";
	const aBg = agent ? "#fff" : "#000";
	const aFg = agent ? "#000" : "#fff";
	const showHuman = () => setView("human");
	const showAgent = () => setView("agent");
	return (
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
						{"What your agent gets back"}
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
			<dl className="m-0 mt-px grid gap-px border border-t-0 border-neutral-800 bg-neutral-800 md:grid-cols-3" style={{ borderColor: "#1f1f1f" }}>
				{RETURNS.map(([title, body]) => (
					<div key={title} className="bg-black p-6">
						<dt className="mono text-[12px] tracking-[0.06em] text-white uppercase">{title}</dt>
						<dd className="m-0 mt-2 text-[14.5px] leading-[1.55] text-neutral-400">{body}</dd>
					</div>
				))}
			</dl>
		</section>
	);
}
