import { Plus } from "lucide-react";
import { useState } from "react";
import type { MetaFunction } from "react-router";
import { Link } from "react-router";
import { CreateKey } from "~/components/app/create-key";
import { BTN, ConfirmButtons, Empty, PageHeader, Panel, Problem, day, when } from "~/components/app/ui";
import { call, type Key } from "~/lib/api";
import { useApp, useLoad, Waiting } from "./shell";

export const meta: MetaFunction = () => [{ title: "API keys: Trased" }, { name: "robots", content: "noindex" }];

export default function Keys() {
	const { fail } = useApp();
	const { data: keys, problem, setProblem, reload } = useLoad(async () => (await call<{ keys: Key[] }>("GET", "/api/keys")).keys);
	const [creating, setCreating] = useState(false);
	const [busy, setBusy] = useState<string | null>(null);
	// The key whose Revoke was pressed and is waiting for a second, deliberate press.
	const [confirming, setConfirming] = useState<string | null>(null);

	const revoke = async (key: Key) => {
		setBusy(key.id);
		try {
			await call("DELETE", `/api/keys/${key.id}`);
			setConfirming(null);
			await reload();
		} catch (err) {
			setProblem(fail(err));
		} finally {
			setBusy(null);
		}
	};

	const create = (
		<button type="button" onClick={() => setCreating(true)} className={BTN.primary}>
			<Plus size={16} aria-hidden="true" />
			Create key
		</button>
	);

	return (
		<>
			<PageHeader
				title="API keys"
				lead={
					<>
						One key for each agent or app that uses Trased. A key is also how the{" "}
						<Link to="/vault" className="text-white underline underline-offset-2">
							vault
						</Link>{" "}
						knows which agent is asking for a login.
					</>
				}
				action={keys && keys.length > 0 ? create : undefined}
			/>
			<div className="mt-8">
				{!keys ? (
					<Waiting problem={problem} />
				) : (
					<>
						{problem && (
							<div className="mb-4">
								<Problem>{problem}</Problem>
							</div>
						)}
						{keys.length === 0 ? (
							<Empty title="No keys yet" action={create}>
								Create your first key to connect an agent or call the API.
							</Empty>
						) : (
							<Panel>
								<ul className="divide-y divide-neutral-900" aria-label="API keys">
									{keys.map((k) => (
										<li key={k.id} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-3 px-4 py-3.5 sm:px-5">
											<div className="min-w-0">
												<div className="truncate font-medium">{k.name}</div>
												<div className="mt-0.5 text-[13px] text-neutral-500">
													{confirming === k.id
														? "Anything using this key stops working straight away."
														: `Created ${day(k.created_at)} · ${k.last_used_at ? `last opened a browser ${when(k.last_used_at)}` : "ready to use"}`}
												</div>
											</div>
											<ConfirmButtons
												asking={confirming === k.id}
												busy={busy === k.id}
												disabled={busy !== null}
												label="Revoke"
												confirmLabel="Revoke key"
												busyLabel="Revoking…"
												onAsk={() => setConfirming(k.id)}
												onConfirm={() => revoke(k)}
												onCancel={() => setConfirming(null)}
											/>
										</li>
									))}
								</ul>
							</Panel>
						)}
					</>
				)}
			</div>
			<CreateKey open={creating} onOpenChange={setCreating} onMade={reload} />
		</>
	);
}
