import type { MetaFunction } from "react-router";
import SitePage, { H2, pageMeta } from "~/components/site-page";
import { CUSTOM, PLANS } from "~/lib/plans";
import { SITE } from "~/lib/site";

const TITLE = "Pricing: Trased cloud browsers for AI agents";
const DESCRIPTION =
	"Start free with 100 browser minutes a month. Starter is $19 for 100 browser hours, Pro is $79 for 500. You pay for the minutes a browser is open.";

const FAQ = [
	[
		"What is a browser minute?",
		"A minute that a browser session is open for you, counted to the second. Reading a page as markdown or taking a screenshot with one call uses about ten seconds."
	],
	[
		"What happens when I reach my plan's limit?",
		"New sessions are refused with a clear message until the next month starts or you upgrade. Sessions already open are not cut off."
	],
	[
		'What does "browsers at a time" mean?',
		"How many sessions your account can have open at once. A capture call holds one browser for the few seconds it runs."
	],
	[
		"Do the plans differ in features?",
		"No. Every plan has the REST API, the MCP server, screenshots, markdown, raw snapshots, cookie-banner handling and ad blocking. Plans differ in browser time and in how many browsers run at once."
	],
	["Can I cancel?", "Yes, at any time from your dashboard. You keep the plan until the end of the period you paid for, then move to Free."]
] as const;

export const meta: MetaFunction = () =>
	pageMeta("/pricing", TITLE, DESCRIPTION, [
		{
			"script:ld+json": {
				"@context": "https://schema.org",
				"@type": "Product",
				name: "Trased",
				description: "Cloud browsers and a browser MCP for AI agents.",
				url: `${SITE}/pricing`,
				offers: PLANS.map((p) => ({ "@type": "Offer", name: p.name, price: String(p.price), priceCurrency: "USD", url: `${SITE}/pricing` }))
			}
		},
		{
			"script:ld+json": {
				"@context": "https://schema.org",
				"@type": "FAQPage",
				mainEntity: FAQ.map(([q, a]) => ({ "@type": "Question", name: q, acceptedAnswer: { "@type": "Answer", text: a } }))
			}
		}
	]);

export default function Pricing() {
	return (
		<SitePage
			eyebrow="Pricing"
			title="Start free. Upgrade when your agent gets busy."
			lead="You pay for the minutes a browser is open. Reading a page or taking a screenshot uses about ten seconds."
		>
			<div className="mt-12 grid gap-px overflow-hidden rounded border border-neutral-800 bg-neutral-800 md:grid-cols-2 xl:grid-cols-4">
				{PLANS.map((p) => (
					<section key={p.id} aria-labelledby={`plan-${p.id}`} className="flex flex-col bg-black p-7">
						<h2 id={`plan-${p.id}`} className="font-mono text-xs uppercase tracking-widest text-neutral-500">
							{p.name}
						</h2>
						<p className="mt-4 flex items-baseline gap-2">
							<span className="text-5xl font-medium tracking-tight">${p.price}</span>
							<span className="text-sm text-neutral-500">a month</span>
						</p>
						<p className="mt-2 text-neutral-400">{p.lead}</p>
						<ul className="mt-6 mb-8 space-y-3 text-[15px]">
							{[p.time, p.browsers, "REST API and MCP server", "Screenshots, markdown and raw snapshots"].map((line) => (
								<li key={line} className="flex gap-3">
									<span
										aria-hidden="true"
										className="mt-[3px] grid h-4 w-4 shrink-0 place-items-center bg-white text-[11px] leading-none font-bold text-black"
									>
										✓
									</span>
									{line}
								</li>
							))}
						</ul>
						<a
							href={p.href}
							className={`mt-auto inline-flex h-11 items-center justify-center rounded text-sm font-medium hover:opacity-90 ${p.id === "starter" ? "bg-white text-black" : "bg-neutral-900 text-white"}`}
						>
							{p.cta}
						</a>
					</section>
				))}
				<section aria-labelledby="plan-custom" className="flex flex-col bg-black p-7">
					<h2 id="plan-custom" className="font-mono text-xs uppercase tracking-widest text-neutral-500">
						{CUSTOM.name}
					</h2>
					<p className="mt-4 flex h-12 items-end">
						<span className="text-3xl font-medium tracking-tight">{CUSTOM.price}</span>
					</p>
					<p className="mt-2 text-neutral-400">{CUSTOM.lead}</p>
					<ul className="mt-6 mb-8 space-y-3 text-[15px]">
						{CUSTOM.lines.map((line) => (
							<li key={line} className="flex gap-3">
								<span
									aria-hidden="true"
									className="mt-[3px] grid h-4 w-4 shrink-0 place-items-center border border-neutral-600 text-[11px] leading-none font-bold text-neutral-300"
								>
									✓
								</span>
								{line}
							</li>
						))}
					</ul>
					<a
						href={CUSTOM.href}
						className="mt-auto inline-flex h-11 items-center justify-center rounded border border-neutral-700 text-sm font-medium text-white hover:opacity-90"
					>
						{CUSTOM.cta}
					</a>
				</section>
			</div>

			<H2 id="questions">Questions</H2>
			<dl className="mt-2 max-w-[760px] divide-y divide-neutral-900">
				{FAQ.map(([q, a]) => (
					<div key={q} className="py-6">
						<dt className="text-lg font-medium">{q}</dt>
						<dd className="mt-2 leading-relaxed text-neutral-400">{a}</dd>
					</div>
				))}
			</dl>
		</SitePage>
	);
}
