import { useState } from "react";
import type { MetaFunction } from "react-router";
import { Link } from "react-router";
import { ConfirmButtons, Empty, PageHeader, Panel, Problem, day } from "~/components/app/ui";
import { call, type SavedProfile } from "~/lib/api";
import { useApp, useLoad, Waiting } from "./shell";

export const meta: MetaFunction = () => [{ title: "Profiles: Trased" }, { name: "robots", content: "noindex" }];

export default function Profiles() {
	const { fail } = useApp();
	const { data: profiles, problem, setProblem, reload } = useLoad(async () => (await call<{ profiles: SavedProfile[] }>("GET", "/api/profiles")).profiles);
	const [busy, setBusy] = useState<string | null>(null);
	const [confirming, setConfirming] = useState<string | null>(null);

	const remove = async (name: string) => {
		setBusy(name);
		try {
			await call("DELETE", `/api/profiles/${encodeURIComponent(name)}`);
			setConfirming(null);
			await reload();
		} catch (err) {
			setProblem(fail(err));
		} finally {
			setBusy(null);
		}
	};

	return (
		<>
			<PageHeader
				title="Profiles"
				lead={
					<>
						A profile is a browser that stays signed in. Your agent names one when it opens a session and picks up where it left off.
						Passwords live in the{" "}
						<Link to="/vault" className="text-white underline underline-offset-2">
							vault
						</Link>
						.
					</>
				}
			/>
			<div className="mt-8">
				{!profiles ? (
					<Waiting problem={problem} />
				) : (
					<>
						{problem && (
							<div className="mb-4">
								<Problem>{problem}</Problem>
							</div>
						)}
						{profiles.length === 0 ? (
							<Empty title="No profiles yet">
								One appears here the first time your agent opens a session with a profile name, such as{" "}
								<code className="font-mono text-[13px] text-neutral-200">"profile": "work"</code>.
							</Empty>
						) : (
							<Panel>
								<ul className="divide-y divide-neutral-900" aria-label="Profiles">
									{profiles.map((p) => (
										<li key={p.name} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-3 px-4 py-3.5 sm:px-5">
											<div className="min-w-0">
												<div className="truncate font-mono text-sm">{p.name}</div>
												<div className="mt-0.5 text-[13px] text-neutral-500">
													{confirming === p.name
														? "It is signed out of every site. The accounts on the sites and the logins in your vault stay as they are."
														: `${p.cookies} ${p.cookies === 1 ? "cookie" : "cookies"} · last used ${day(p.updated_at)}`}
												</div>
											</div>
											<ConfirmButtons
												asking={confirming === p.name}
												busy={busy === p.name}
												disabled={busy !== null}
												label="Delete"
												confirmLabel="Delete profile"
												busyLabel="Deleting…"
												onAsk={() => setConfirming(p.name)}
												onConfirm={() => remove(p.name)}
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
		</>
	);
}
