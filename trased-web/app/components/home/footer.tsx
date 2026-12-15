import { openCookieSettings } from "~/lib/consent";
import WaveField from "~/components/wave-field";

/** The homepage footer: the wave, the link columns, the legal line. */
export default function Footer() {
	return (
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
						<a href="#teams">{"The API"}</a>
						<a href="#connect">{"Browser MCP"}</a>
						<a href="#agent">{"Agent view"}</a>
						<a href="#signin">{"Sign-in"}</a>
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
					<button type="button" onClick={openCookieSettings} style={{ color: "#777", background: "none", border: 0, padding: 0, font: "inherit", cursor: "pointer" }}>
						{"Cookie settings"}
					</button>
					<span>{"© 2026 Trased"}</span>
				</span>
			</div>
		</footer>
	);
}
