import { useEffect, useState, type FormEvent } from "react";
import { BTN, Copy, FIELD, Modal } from "~/components/app/ui";
import { API, ApiError, call } from "~/lib/api";
import { capture } from "~/lib/posthog.client";

/** Makes an API key. The key is shown once, here, and is gone when the window closes. */
export function CreateKey({ open, onOpenChange, onMade }: { open: boolean; onOpenChange: (open: boolean) => void; onMade: () => void }) {
	const [name, setName] = useState("");
	const [busy, setBusy] = useState(false);
	const [problem, setProblem] = useState<string | null>(null);
	const [made, setMade] = useState<{ name: string; key: string } | null>(null);

	useEffect(() => {
		if (open) return;
		setName("");
		setProblem(null);
		setMade(null);
	}, [open]);

	const create = async (e: FormEvent) => {
		e.preventDefault();
		setBusy(true);
		setProblem(null);
		try {
			setMade(await call<{ name: string; key: string }>("POST", "/api/keys", { name }));
			capture("api_key_created");
			onMade();
		} catch (err) {
			setProblem(err instanceof ApiError ? err.message : "That did not go through. Try again in a moment.");
		} finally {
			setBusy(false);
		}
	};

	if (made) {
		const curl = `curl -X POST ${API}/v1/capture \\\n  -H "Authorization: Bearer ${made.key}" \\\n  -H "Content-Type: application/json" \\\n  -d '{"url": "https://example.com", "markdown": true}'`;
		return (
			<Modal open={open} onOpenChange={onOpenChange} title="Your new key" lead={`Copy ${made.name} now and keep it somewhere safe. It is shown this once.`}>
				<div className="flex items-center gap-2 rounded-md border border-neutral-700 bg-black py-1.5 pl-3 pr-1.5" data-testid="new-key">
					<code className="min-w-0 flex-1 overflow-x-auto whitespace-nowrap font-mono text-[13px]">{made.key}</code>
					<Copy text={made.key} />
				</div>
				<div className="mt-5 text-[13px] text-neutral-400">Try it: read a page as markdown</div>
				<div className="mt-2 rounded-md border border-neutral-800 bg-black">
					<pre className="overflow-x-auto p-3 font-mono text-xs leading-relaxed text-neutral-200">{curl}</pre>
					<div className="flex justify-end border-t border-neutral-900 p-1.5">
						<Copy text={curl} label="Copy command" />
					</div>
				</div>
				<div className="mt-6 flex justify-end">
					<button type="button" onClick={() => onOpenChange(false)} className={BTN.primary}>
						Done
					</button>
				</div>
			</Modal>
		);
	}

	return (
		<Modal
			open={open}
			onOpenChange={onOpenChange}
			title="Create an API key"
			lead="A key is how one agent or app reaches Trased. Give each its own, so you can tell them apart and switch one off without touching the rest."
		>
			<form onSubmit={create}>
				<label className="block text-[13px] text-neutral-300">
					Name
					<input value={name} onChange={(e) => setName(e.target.value)} maxLength={60} autoFocus placeholder="production" autoComplete="off" className={FIELD} />
				</label>
				{problem && (
					<p className="mt-3 text-sm text-red-300" role="alert">
						{problem}
					</p>
				)}
				<div className="mt-6 flex justify-end gap-2">
					<button type="button" onClick={() => onOpenChange(false)} className={BTN.plain}>
						Cancel
					</button>
					<button type="submit" disabled={busy} className={BTN.primary}>
						{busy ? "Creating…" : "Create key"}
					</button>
				</div>
			</form>
		</Modal>
	);
}
