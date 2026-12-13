import type { MetaFunction } from "react-router";
import { useLocation } from "react-router";
import SitePage, { Code, H2, P, pageMeta } from "~/components/site-page";
import { getLandingPage, pageName, type LandingPage, type LandingSection } from "~/lib/landing-pages";
import { SITE } from "~/lib/site";

function schema(page: LandingPage) {
	const url = `${SITE}${page.path}`;
	return {
		"@context": "https://schema.org",
		"@graph": [
			{ "@type": "WebPage", "@id": url, url, name: page.title, description: page.description, dateModified: page.updated },
			{
				"@type": "BreadcrumbList",
				itemListElement: [
					{ "@type": "ListItem", position: 1, name: "Trased", item: `${SITE}/` },
					{ "@type": "ListItem", position: 2, name: page.name, item: url }
				]
			},
			{
				"@type": "FAQPage",
				mainEntity: page.faq.map((f) => ({ "@type": "Question", name: f.q, acceptedAnswer: { "@type": "Answer", text: f.a } }))
			}
		]
	};
}

export const meta: MetaFunction = ({ location }) => {
	const page = getLandingPage(location.pathname);
	if (!page) return [{ title: "Trased" }];
	return pageMeta(page.path, page.title, page.description, [{ "script:ld+json": schema(page) }]);
};

const slug = (text: string) =>
	text
		.toLowerCase()
		.replace(/[^a-z0-9]+/g, "-")
		.replace(/^-|-$/g, "");

function Section({ s }: { s: LandingSection }) {
	return (
		<section aria-labelledby={slug(s.heading)}>
			<H2 id={slug(s.heading)}>{s.heading}</H2>
			{s.body?.map((p) => (
				<P key={p}>{p}</P>
			))}
			{s.steps && (
				<ol className="mt-6 max-w-[760px] divide-y divide-neutral-900 border-y border-neutral-900">
					{s.steps.map((step, i) => (
						<li key={step.title} className="grid gap-1 py-4 sm:grid-cols-[48px_200px_1fr] sm:gap-4">
							<span className="font-mono text-sm text-neutral-500">{String(i + 1).padStart(2, "0")}</span>
							<span className="font-medium">{step.title}</span>
							<span className="text-neutral-400">{step.body}</span>
						</li>
					))}
				</ol>
			)}
			{s.bullets && (
				<ul className="mt-5 max-w-[720px] space-y-3">
					{s.bullets.map((b) => (
						<li key={b} className="flex gap-3 text-neutral-300">
							<span
								aria-hidden="true"
								className="mt-[5px] grid h-4 w-4 shrink-0 place-items-center bg-white text-[11px] leading-none font-bold text-black"
							>
								✓
							</span>
							{b}
						</li>
					))}
				</ul>
			)}
			{s.code && <Code label={s.code.label}>{s.code.text}</Code>}
			{s.table && (
				<>
					<div className="mt-6 max-w-[900px] overflow-x-auto rounded border border-neutral-800">
						<table className="w-full min-w-[560px] text-left text-[15px]">
							<thead className="border-b border-neutral-800">
								<tr>
									{s.table.columns.map((c, i) => (
										<th key={i} scope="col" className="px-4 py-3 font-mono text-xs font-normal tracking-widest text-neutral-500 uppercase">
											{c}
										</th>
									))}
								</tr>
							</thead>
							<tbody className="divide-y divide-neutral-900">
								{s.table.rows.map((row) => (
									<tr key={row[0]}>
										{row.map((cell, i) =>
											i === 0 ? (
												<th key={i} scope="row" className="px-4 py-3 align-top font-medium text-white">
													{cell}
												</th>
											) : (
												<td
													key={i}
													className={`px-4 py-3 align-top ${i === row.length - 1 && row.length > 2 ? "text-white" : "text-neutral-400"}`}
												>
													{cell.startsWith("/") ? (
														<a href={cell} className="underline">
															{pageName(cell)}
														</a>
													) : (
														cell
													)}
												</td>
											)
										)}
									</tr>
								))}
							</tbody>
						</table>
					</div>
					{s.table.note && <p className="mt-3 text-sm text-neutral-500">{s.table.note}</p>}
				</>
			)}
		</section>
	);
}

export default function Landing() {
	const page = getLandingPage(useLocation().pathname);
	if (!page) return null;
	return (
		<SitePage eyebrow={page.eyebrow} title={page.h1} lead={page.answer}>
			<div className="mt-8 flex flex-wrap items-center gap-4">
				<a href="/login" className="inline-flex h-11 items-center rounded bg-white px-5 text-sm font-medium text-black hover:opacity-90">
					Start free
				</a>
				<a href="/docs/api" className="text-sm text-neutral-300 underline">
					Read the API reference
				</a>
				<span className="text-sm text-neutral-500">100 browser minutes free every month. No card needed.</span>
			</div>

			{page.sections.map((s) => (
				<Section key={s.heading} s={s} />
			))}

			<section aria-labelledby="questions">
				<H2 id="questions">Questions</H2>
				<dl className="mt-2 max-w-[760px] divide-y divide-neutral-900">
					{page.faq.map((f) => (
						<div key={f.q} className="py-6">
							<dt className="text-lg font-medium">{f.q}</dt>
							<dd className="mt-2 leading-relaxed text-neutral-400">{f.a}</dd>
						</div>
					))}
				</dl>
			</section>

			<nav aria-label="Related" className="mt-12 flex flex-wrap gap-x-6 gap-y-2 border-t border-neutral-900 pt-6 text-sm">
				<span className="text-neutral-500">Related</span>
				{page.related.map((path) => (
					<a key={path} href={path} className="text-neutral-300 underline hover:text-white">
						{pageName(path)}
					</a>
				))}
			</nav>
		</SitePage>
	);
}
