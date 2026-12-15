import type { MetaFunction } from "react-router";
import SitePage, { H2, pageMeta } from "~/components/site-page";
import PricingTable from "~/components/pricing-table";
import { PLANS } from "~/lib/plans";
import { SITE } from "~/lib/site";

const TITLE = "Pricing: Trased cloud browsers for AI agents";
const [FREE, STARTER, PRO] = PLANS;
const DESCRIPTION = `Start free with ${FREE.time}. ${STARTER.name} is $${STARTER.price} for ${STARTER.time.replace(" a month", "")}, ${PRO.name} is $${PRO.price} for ${PRO.time.replace(" a month", "")}. You pay for the minutes a browser is open.`;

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
			<div className="mt-12">
				<PricingTable />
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
