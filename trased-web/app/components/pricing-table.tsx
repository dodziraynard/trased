import { CUSTOM, PLANS } from "~/lib/plans";

/** The plans side by side, with the Custom column. The homepage and the pricing page both show this. */
export default function PricingTable() {
	return (
		<div className="grid gap-px overflow-hidden rounded border border-neutral-800 bg-neutral-800 md:grid-cols-2 xl:grid-cols-4">
			{PLANS.map((p) => (
				<section key={p.id} aria-labelledby={`plan-${p.id}`} className="flex flex-col bg-black p-7">
					<h3 id={`plan-${p.id}`} className="font-mono text-xs uppercase tracking-widest text-neutral-500">
						{p.name}
					</h3>
					<p className="mt-4 flex h-12 items-baseline gap-2">
						<span className="text-5xl font-medium tracking-tight">${p.price}</span>
						<span className="text-sm text-neutral-500">a month</span>
					</p>
					<p className="mt-2 text-neutral-400 xl:min-h-12">{p.lead}</p>
					<ul className="mt-6 mb-8 space-y-3 text-[15px]">
						{[p.time, p.browsers, ...p.extras].map((line) => (
							<li key={line} className="flex gap-3">
								<span aria-hidden="true" className="mt-[3px] grid h-4 w-4 shrink-0 place-items-center bg-white text-[11px] leading-none font-bold text-black">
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
				<h3 id="plan-custom" className="font-mono text-xs uppercase tracking-widest text-neutral-500">
					{CUSTOM.name}
				</h3>
				<p className="mt-4 flex h-12 items-end">
					<span className="text-3xl font-medium tracking-tight">{CUSTOM.price}</span>
				</p>
				<p className="mt-2 text-neutral-400 xl:min-h-12">{CUSTOM.lead}</p>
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
				<a href={CUSTOM.href} className="mt-auto inline-flex h-11 items-center justify-center rounded border border-neutral-700 text-sm font-medium text-white hover:opacity-90">
					{CUSTOM.cta}
				</a>
			</section>
		</div>
	);
}
