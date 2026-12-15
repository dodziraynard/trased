import type { MetaFunction } from "react-router";
import SitePage, { pageMeta } from "~/components/site-page";
import { changeId, changelog, changelogByDay, longDate, type ChangeTag } from "~/content/changelog";
import { SITE } from "~/lib/site";

export const meta: MetaFunction = () =>
	pageMeta("/changelog", "Changelog | Trased", "What's new in Trased: every feature, improvement and fix, newest first.", [
		{ tagName: "link", rel: "alternate", type: "application/atom+xml", title: "Trased changelog", href: `${SITE}/changelog.xml` }
	]);

const TAG_STYLE: Record<ChangeTag, string> = {
	New: "border-white bg-white text-black",
	Improved: "border-neutral-600 text-neutral-200",
	Fixed: "border-neutral-800 text-neutral-400"
};

export default function Changelog() {
	const days = changelogByDay();
	return (
		<SitePage eyebrow="Changelog" title="What's new in Trased" lead="Every feature, improvement and fix, newest first.">
			<p className="mt-6 flex flex-wrap items-center gap-x-5 gap-y-2 text-sm text-neutral-500">
				<span>
					{changelog.length} changes since {longDate(days[days.length - 1].date)}
				</span>
				<a href="/changelog.xml" className="text-neutral-300 underline underline-offset-4 hover:text-white">
					Follow by feed
				</a>
			</p>

			<div className="mt-12 border-t border-neutral-900">
				{days.map((day, i) => (
					<section
						key={day.date}
						aria-labelledby={`day-${day.date}`}
						className="grid gap-x-10 border-b border-neutral-900 py-10 md:grid-cols-[200px_minmax(0,1fr)]"
					>
						<div className="md:sticky md:top-6 md:self-start">
							<h2 id={`day-${day.date}`} className="app-h scroll-mt-6 font-mono text-[13px] tracking-wide text-neutral-300 uppercase">
								<time dateTime={day.date}>{longDate(day.date)}</time>
							</h2>
							<p className="mt-2 flex items-center gap-3 text-sm text-neutral-500">
								{i === 0 && <span className="rounded-full border border-neutral-700 px-2 py-0.5 text-[11px] text-neutral-300">Latest</span>}
								<span>
									{day.changes.length} {day.changes.length === 1 ? "change" : "changes"}
								</span>
							</p>
						</div>

						<ul className="mt-8 space-y-10 md:mt-0">
							{day.changes.map((c) => {
								const id = changeId(c);
								return (
									<li key={id} id={id} className="scroll-mt-6 max-w-[680px]">
										<span
											className={`inline-block rounded-sm border px-1.5 py-0.5 font-mono text-[10.5px] leading-none tracking-widest uppercase ${TAG_STYLE[c.tag]}`}
										>
											{c.tag}
										</span>
										<h3 className="mt-3 text-[20px] leading-snug font-medium tracking-tight sm:text-[22px]">
											<a href={`#${id}`} className="hover:underline hover:underline-offset-4">
												{c.title}
											</a>
										</h3>
										<p className="mt-2 leading-relaxed text-neutral-300">{c.body}</p>
										{c.more && (
											<details className="group mt-3">
												<summary className="cursor-pointer list-none text-sm text-neutral-500 hover:text-white [&::-webkit-details-marker]:hidden">
													<span className="group-open:hidden">More detail +</span>
													<span className="hidden group-open:inline">Less detail −</span>
												</summary>
												<p className="mt-2 text-[15px] leading-relaxed text-neutral-400">{c.more}</p>
											</details>
										)}
										{c.link && (
											<p className="mt-3 text-sm">
												<a href={c.link.href} className="text-neutral-200 underline underline-offset-4 hover:text-white">
													{c.link.label} →
												</a>
											</p>
										)}
									</li>
								);
							})}
						</ul>
					</section>
				))}
			</div>

			<p className="mt-10 max-w-[640px] text-sm leading-relaxed text-neutral-500">
				Want something that isn't here yet? Write to{" "}
				<a href="mailto:founders@trased.dev" className="text-neutral-300 underline underline-offset-4 hover:text-white">
					founders@trased.dev
				</a>
				.
			</p>
		</SitePage>
	);
}
