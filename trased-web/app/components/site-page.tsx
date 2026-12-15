import { openCookieSettings } from "~/lib/consent";
import { useEffect, useState, type ReactNode } from "react";
import { Link, type MetaDescriptor } from "react-router";
import { session } from "~/lib/api";
import { landingPages } from "~/lib/landing-pages";
import { OG_IMAGE, SITE } from "~/lib/site";

/** Title, description, canonical and social tags for a content page. */
export function pageMeta(path: string, title: string, description: string, extra: MetaDescriptor[] = []): MetaDescriptor[] {
	const url = `${SITE}${path}`;
	return [
		{ title },
		{ name: "description", content: description },
		{ tagName: "link", rel: "canonical", href: url },
		{ property: "og:site_name", content: "Trased" },
		{ property: "og:type", content: "website" },
		{ property: "og:url", content: url },
		{ property: "og:title", content: title },
		{ property: "og:description", content: description },
		{ property: "og:image", content: OG_IMAGE },
		{ name: "twitter:card", content: "summary_large_image" },
		{ name: "twitter:title", content: title },
		{ name: "twitter:description", content: description },
		{ name: "twitter:image", content: OG_IMAGE },
		...extra
	];
}

const NAV = [
	{ to: "/browser-mcp", label: "Browser MCP" },
	{ to: "/docs/api", label: "Docs" },
	{ to: "/pricing", label: "Pricing" }
];

/** The frame every content page shares: header, a readable column, footer. */
export default function SitePage({
	eyebrow,
	title,
	lead,
	children
}: {
	eyebrow: string;
	title: string;
	lead: string;
	children: ReactNode;
}) {
	const [signedIn, setSignedIn] = useState(false);
	useEffect(() => setSignedIn(Boolean(session())), []);
	return (
		<div className="min-h-screen bg-black font-sans text-white">
			<header className="border-b border-neutral-900">
				<div className="mx-auto flex h-14 max-w-[1080px] items-center justify-between gap-4 px-5 sm:px-8">
					<a href="/" aria-label="Trased home" className="text-[17px] font-semibold tracking-tight">
						trased
					</a>
					<nav aria-label="Main" className="flex items-center gap-5 text-sm sm:gap-7">
						{NAV.map((n) => (
							<Link key={n.to} to={n.to} className="hidden text-neutral-400 hover:text-white sm:inline">
								{n.label}
							</Link>
						))}
						<a
							href={signedIn ? "/dashboard" : "/login"}
							className="inline-flex h-8 items-center rounded bg-white px-3 text-[13px] font-medium whitespace-nowrap text-black hover:opacity-90"
						>
							{signedIn ? "Dashboard" : "Start free"}
						</a>
					</nav>
				</div>
			</header>
			<main className="mx-auto max-w-[1080px] px-5 pt-14 pb-24 sm:px-8 sm:pt-20">
				<p className="font-mono text-xs uppercase tracking-widest text-neutral-500">{eyebrow}</p>
				<h1 className="mt-4 max-w-[760px] text-[34px] leading-[1.1] font-medium tracking-tight sm:text-[48px]">{title}</h1>
				<p className="mt-5 max-w-[640px] text-[17px] leading-relaxed text-neutral-400">{lead}</p>
				{children}
			</main>
			<footer className="border-t border-neutral-900">
				<nav aria-label="Guides" className="mx-auto flex max-w-[1080px] flex-wrap gap-x-6 gap-y-2 px-5 pt-8 text-sm sm:px-8">
					{landingPages.map((p) => (
						<a key={p.path} href={p.path} className="text-neutral-500 hover:text-white">
							{p.name}
						</a>
					))}
				</nav>
				<div className="mx-auto flex max-w-[1080px] flex-wrap items-center justify-between gap-4 px-5 py-8 text-sm text-neutral-500 sm:px-8">
					<span>© 2026 Trased</span>
					<nav aria-label="Footer" className="flex flex-wrap gap-5">
						{NAV.map((n) => (
							<Link key={n.to} to={n.to} className="text-neutral-400 hover:text-white">
								{n.label}
							</Link>
						))}
						<Link to="/changelog" className="text-neutral-400 hover:text-white">
							Changelog
						</Link>
						<Link to="/privacy-policy" className="text-neutral-400 hover:text-white">
							Privacy
						</Link>
						<Link to="/terms" className="text-neutral-400 hover:text-white">
							Terms
						</Link>
						<button type="button" onClick={openCookieSettings} className="cursor-pointer text-neutral-400 hover:text-white">
							Cookie settings
						</button>
						<a href="mailto:founders@trased.dev" className="text-neutral-400 hover:text-white">
							founders@trased.dev
						</a>
					</nav>
				</div>
			</footer>
		</div>
	);
}

export function H2({ id, children }: { id: string; children: ReactNode }) {
	return (
		<h2 id={id} className="mt-16 scroll-mt-6 text-2xl font-medium tracking-tight sm:text-[28px]">
			{children}
		</h2>
	);
}

export function P({ children }: { children: ReactNode }) {
	return <p className="mt-4 max-w-[720px] leading-relaxed text-neutral-300">{children}</p>;
}

export function Code({ label, children }: { label?: string; children: string }) {
	return (
		<div className="mt-5 max-w-[820px] overflow-hidden rounded border border-neutral-800 bg-neutral-950">
			{label && <div className="border-b border-neutral-900 px-4 py-2 font-mono text-xs text-neutral-500">{label}</div>}
			<pre
				className="overflow-x-auto p-4 font-mono text-[13px] leading-relaxed text-neutral-200"
				style={{ whiteSpace: "pre", wordBreak: "normal" }}
			>
				{children}
			</pre>
		</div>
	);
}
