import type { ReactNode } from "react";

export const EMAIL = "founders@trased.dev";

export function Updated({ date }: { date: string }) {
	return <p className="mt-10 text-sm text-neutral-500">Last updated: {date}</p>;
}

export function Section({ title, children }: { title: string; children: ReactNode }) {
	return (
		<section className="mt-10 max-w-[720px]">
			<h2 className="text-lg font-medium tracking-tight text-white">{title}</h2>
			<div className="mt-3 space-y-3 text-[15px] leading-relaxed text-neutral-300 [&_a]:underline [&_ul]:list-disc [&_ul]:space-y-1.5 [&_ul]:pl-5">
				{children}
			</div>
		</section>
	);
}

export function Mail() {
	return <a href={`mailto:${EMAIL}`}>{EMAIL}</a>;
}
