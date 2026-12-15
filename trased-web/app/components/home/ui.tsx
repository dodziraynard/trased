import { useState, type ReactNode } from "react";

/** The small square and label that open every section. */
export function Eyebrow({ children, solid }: { children: ReactNode; solid?: boolean }) {
	return (
		<div className="mb-3.5 flex items-center gap-2 text-[13px] text-neutral-400">
			<span aria-hidden="true" className={`h-2 w-2 ${solid ? "bg-white" : "border border-white"}`} />
			{children}
		</div>
	);
}

/** A section's heading, with an optional paragraph that sits beside it on a wide screen. */
export function Heading({ eyebrow, title, lead }: { eyebrow: string; title: ReactNode; lead?: ReactNode }) {
	return (
		<div className="mb-10 grid gap-x-16 gap-y-5 lg:grid-cols-[minmax(0,1fr)_minmax(0,420px)] lg:items-end">
			<div>
				<Eyebrow>{eyebrow}</Eyebrow>
				<h2 className="m-0 max-w-[760px] text-[40px] leading-[1.1] font-medium tracking-[-1.2px] [text-wrap:balance]">{title}</h2>
			</div>
			{lead && <p className="m-0 max-w-[460px] text-[15px] leading-[1.6] text-neutral-400 lg:pb-1">{lead}</p>}
		</div>
	);
}

/** Copies its text and says so for a moment. */
export function CopyButton({ text, label = "Copy" }: { text: string; label?: string }) {
	const [copied, setCopied] = useState(false);
	const copy = async () => {
		try {
			await navigator.clipboard.writeText(text);
		} catch {
			// A browser without clipboard access: select-and-copy still works on the text itself.
			return;
		}
		setCopied(true);
		window.setTimeout(() => setCopied(false), 1600);
	};
	return (
		<button
			type="button"
			onClick={copy}
			aria-label={copied ? "Copied" : `${label}: ${text.slice(0, 60)}`}
			className="mono inline-flex h-8 min-w-[68px] shrink-0 cursor-pointer items-center justify-center rounded border border-neutral-700 bg-transparent px-3 text-[11.5px] text-neutral-200 hover:border-neutral-400"
		>
			{copied ? "Copied" : label}
		</button>
	);
}

/** Text as the product prints it: a labelled box of mono lines that scrolls sideways before it wraps code. */
export function Panel({ label, right, children, code }: { label?: ReactNode; right?: ReactNode; children: ReactNode; code?: boolean }) {
	return (
		<div className="border border-neutral-800 bg-black">
			{(label || right) && (
				<div className="mono flex min-h-10 items-center justify-between gap-3 border-b border-neutral-900 px-4 py-1 text-[11.5px] text-neutral-500">
					<span className="min-w-0 truncate">{label}</span>
					{right}
				</div>
			)}
			<pre
				className="mono overflow-x-auto p-4 text-[13px] leading-[1.75] text-neutral-400"
				style={code ? { whiteSpace: "pre", wordBreak: "normal" } : undefined}
			>
				{children}
			</pre>
		</div>
	);
}

/** White text inside a panel: the parts to read first. */
export function B({ children }: { children: ReactNode }) {
	return <span className="text-white">{children}</span>;
}

/** A row of buttons that picks one of several things to show. */
export function Tabs<T extends string>({ label, options, value, onChange }: { label: string; options: readonly T[]; value: T; onChange: (v: T) => void }) {
	return (
		<div role="tablist" aria-label={label} className="flex flex-wrap gap-px border border-neutral-800 bg-neutral-800 text-[13px] w-fit max-w-full">
			{options.map((o) => (
				<button
					key={o}
					type="button"
					role="tab"
					aria-selected={o === value}
					onClick={() => onChange(o)}
					className={`h-9 cursor-pointer border-0 px-3.5 font-[inherit] ${o === value ? "bg-white text-black" : "bg-black text-neutral-300 hover:text-white"}`}
				>
					{o}
				</button>
			))}
		</div>
	);
}

export const WRAP = "mx-auto max-w-[1280px] px-8 pt-28";
