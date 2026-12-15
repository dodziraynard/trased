import { useEffect, useState } from "react";
import type { MetaFunction } from "react-router";
import DemoVideo from "~/components/demo-video";
import AgentView from "~/components/home/agent-view";
import Connect from "~/components/home/connect";
import Faq, { FAQ } from "~/components/home/faq";
import Footer from "~/components/home/footer";
import Hero, { Nav } from "~/components/home/hero";
import SignIn from "~/components/home/sign-in";
import Teams from "~/components/home/teams";
import { Eyebrow, Heading, WRAP } from "~/components/home/ui";
import PricingTable from "~/components/pricing-table";
import { session } from "~/lib/api";
import { PLANS } from "~/lib/plans";
import { DESCRIPTION, OG_IMAGE, SITE, TITLE } from "~/lib/site";

const PRICES = PLANS.map((p) => p.price);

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
			offers: {
				"@type": "AggregateOffer",
				lowPrice: String(Math.min(...PRICES)),
				highPrice: String(Math.max(...PRICES)),
				priceCurrency: "USD",
				offerCount: PLANS.length
			},
			publisher: { "@type": "Organization", name: "Trased", url: `${SITE}/`, email: "founders@trased.dev" }
		}
	},
	{
		"script:ld+json": {
			"@context": "https://schema.org",
			"@type": "FAQPage",
			mainEntity: FAQ.map(([q, a]) => ({ "@type": "Question", name: q, acceptedAnswer: { "@type": "Answer", text: a } }))
		}
	}
];

export default function Home() {
	// Someone already signed in is one click from their dashboard.
	const [signedIn, setSignedIn] = useState(false);
	useEffect(() => setSignedIn(Boolean(session())), []);
	const cta = signedIn ? "Dashboard" : "Start free";
	const ctaHref = signedIn ? "/dashboard" : "/login";

	return (
		<div className="bg-black font-sans text-[#f2f2f2]">
			<Nav cta={cta} ctaHref={ctaHref} />
			<Hero />

			<section id="demo" className={WRAP}>
				<Eyebrow>Demo</Eyebrow>
				<h2 className="m-0 mb-10 text-[40px] leading-[1.1] font-medium tracking-[-1.2px]">Watch your agent get past the login.</h2>
				<div className="aspect-video overflow-hidden border border-[#1f1f1f] bg-[#0a0a0a]">
					<DemoVideo src="/demo.mp4" poster="/demo-poster.jpg" style={{ display: "block", width: "100%", height: "100%", objectFit: "cover" }} />
				</div>
			</section>

			<SignIn />
			<Connect />
			<AgentView />
			<Teams />

			<section id="pricing" className={WRAP}>
				<Heading
					eyebrow="Pricing"
					title="Start free. Upgrade when your agent gets busy."
					lead="You pay for the minutes a browser is open. Reading a page or taking a screenshot uses about ten seconds."
				/>
				<PricingTable />
			</section>

			<Faq />

			<section id="start" className={`${WRAP} pb-28`}>
				<div className="grid gap-x-16 gap-y-8 border border-neutral-800 p-8 sm:p-12 lg:grid-cols-[minmax(0,1fr)_auto] lg:items-end">
					<div>
						<h2 className="m-0 max-w-[720px] text-[40px] leading-[1.1] font-medium tracking-[-1.2px] [text-wrap:balance]">Give your agent a browser it can sign in with.</h2>
						<p className="mt-4 mb-0 max-w-[560px] text-[16px] leading-[1.6] text-neutral-400">
							Free for 100 browser minutes every month. No card. Your first session is one line away.
						</p>
					</div>
					<div className="flex flex-wrap gap-3">
						<a href={ctaHref} className="inline-flex h-11 items-center rounded bg-white px-5 text-sm font-medium text-black hover:opacity-90">
							{cta}
						</a>
						<a
							href="mailto:founders@trased.dev?subject=Trased%20Custom"
							className="inline-flex h-11 items-center rounded border border-neutral-700 px-5 text-sm font-medium text-white hover:border-neutral-400"
						>
							Talk to us
						</a>
					</div>
				</div>
			</section>

			<Footer />
		</div>
	);
}
