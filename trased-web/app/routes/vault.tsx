import { useEffect, useRef, useState, type FormEvent } from "react";
import type { MetaFunction } from "react-router";
import { Link, useNavigate, useSearchParams } from "react-router";
import { ApiError, call, session, setReturn, setSession, type Agent, type VaultLogin, type VaultView } from "~/lib/api";

export const meta: MetaFunction = () => [{ title: "Vault: Trased" }, { name: "robots", content: "noindex" }];

const day = (iso: string) => new Date(iso).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
const rowOf = (l: { site: string; username: string }) => `${l.site}\n${l.username}`;
const EMPTY = { site: "", username: "", password: "", agents: [] as string[] };

/** One agent as a tick box: the key's name, and the apps connected through it. */
function AgentTick({
	agent,
	checked,
	disabled,
	onChange
}: {
	agent: Agent;
	checked: boolean;
	disabled?: boolean;
	onChange: (on: boolean) => void;
}) {
	return (
		<label
			className={`flex min-h-9 cursor-pointer items-center gap-2.5 rounded border px-3 py-1.5 text-[13px] ${
				checked ? "border-neutral-500 bg-neutral-900 text-white" : "border-neutral-800 text-neutral-300 hover:border-neutral-600"
			} ${disabled ? "opacity-60" : ""}`}
		>
			<input
				type="checkbox"
				checked={checked}
				disabled={disabled}
				onChange={(e) => onChange(e.target.checked)}
				className="h-4 w-4 shrink-0 accent-white"
			/>
			<span className="min-w-0">
				<span className="break-words">{agent.name}</span>
				{agent.apps.length > 0 && <span className="text-neutral-500"> · {agent.apps.join(", ")}</span>}
			</span>
		</label>
	);
}

export default function Vault() {
	const navigate = useNavigate();
	const [params] = useSearchParams();
	const [view, setView] = useState<VaultView | null>(null);
	const [problem, setProblem] = useState<string | null>(null);
	const [busy, setBusy] = useState<string | null>(null);
	const [adding, setAdding] = useState(false);
	const [form, setFormValues] = useState(EMPTY);
	const [formProblem, setFormProblem] = useState<string | null>(null);
	// What the form said about the last try goes away as soon as it is being put right.
	const setForm = (next: typeof EMPTY) => {
		setFormValues(next);
		setFormProblem(null);
	};
	const [saved, setSaved] = useState<{ site: string; username: string; agents: string[] } | null>(null);
	// The login whose Delete was pressed and is waiting for a second, deliberate press.
	const [confirming, setConfirming] = useState<string | null>(null);
	// What an agent's link asked for: a login for a site, for that agent.
	const [asked, setAsked] = useState<{ site: string; agent: Agent | null } | null>(null);
	const opened = useRef(false);

	const fail = (err: unknown) => {
		if (err instanceof ApiError && err.status === 401) {
			setSession(null);
			setReturn(window.location.pathname + window.location.search);
			navigate("/login", { replace: true });
			return;
		}
		setProblem(err instanceof ApiError ? err.message : "That did not go through. Try again in a moment.");
	};

	const load = async () => {
		const v = await call<VaultView>("GET", "/api/vault");
		setView(v);
		return v;
	};

	useEffect(() => {
		if (!session()) {
			// The link an agent handed over survives signing in.
			setReturn(window.location.pathname + window.location.search);
			navigate("/login", { replace: true });
			return;
		}
		load()
			.then((v) => {
				if (opened.current) return;
				opened.current = true;
				const site = (params.get("add") ?? params.get("site") ?? "").trim().slice(0, 300);
				if (!site) return;
				const agent = v.agents.find((a) => a.id === params.get("agent")) ?? null;
				setAsked({ site, agent });
				// A link to a login that is here opens on it. Anything else opens the form, filled in.
				const here = params.get("site") !== null && v.logins.some((l) => l.site === site);
				if (!here && v.enabled) {
					setForm({ ...EMPTY, site, agents: agent ? [agent.id] : [] });
					setAdding(true);
				}
			})
			.catch(fail);
	}, []);

	useEffect(() => {
		if (!view || !asked || adding) return;
		document.querySelector("[data-asked]")?.scrollIntoView({ block: "center" });
	}, [view === null, asked, adding]);

	// Once the link has been acted on, it comes out of the address bar.
	const settle = () => {
		setAsked(null);
		if (window.location.search) navigate("/vault", { replace: true });
	};

	const openForm = () => {
		setForm(EMPTY);
		setFormProblem(null);
		setSaved(null);
		setAdding(true);
	};

	const closeForm = () => {
		// Nothing typed is kept once the form is put away.
		setForm(EMPTY);
		setFormProblem(null);
		setAdding(false);
	};

	const add = async (e: FormEvent) => {
		e.preventDefault();
		setBusy("add");
		setFormProblem(null);
		try {
			const made = await call<{ site: string; username: string }>("POST", "/api/vault/logins", form);
			setSaved({ ...made, agents: form.agents });
			closeForm();
			settle();
			await load();
		} catch (err) {
			// Said beside the form, where the person is looking.
			if (err instanceof ApiError && err.status !== 401) setFormProblem(err.message);
			else fail(err);
		} finally {
			setBusy(null);
		}
	};

	const setAccess = async (l: VaultLogin, agents: string[]) => {
		const row = rowOf(l);
		setBusy(`access:${row}`);
		setProblem(null);
		// Shown at once, and put right from the server afterwards.
		setView((v) => v && { ...v, logins: v.logins.map((x) => (rowOf(x) === row ? { ...x, access: agents } : x)) });
		try {
			await call("PUT", "/api/vault/logins/access", { site: l.site, username: l.username, agents });
		} catch (err) {
			fail(err);
		} finally {
			await load().catch(() => {});
			setBusy(null);
		}
	};

	const remove = async (l: VaultLogin) => {
		setBusy(`delete:${rowOf(l)}`);
		try {
			await call("DELETE", `/api/vault/logins?site=${encodeURIComponent(l.site)}&username=${encodeURIComponent(l.username)}`);
			setConfirming(null);
			await load();
		} catch (err) {
			fail(err);
		} finally {
			setBusy(null);
		}
	};

	const signOut = async () => {
		await call("POST", "/api/auth/logout").catch(() => {});
		setSession(null);
		navigate("/", { replace: true });
	};

	if (!view) {
		return (
			<main className="flex min-h-screen items-center justify-center bg-black font-sans text-neutral-400" role="status">
				{problem ?? "Loading…"}
			</main>
		);
	}

	const { logins, agents, enabled } = view;
	const nameOf = (id: string) => agents.find((a) => a.id === id)?.name;
	const field =
		"mt-1.5 h-10 w-full rounded border border-neutral-700 bg-neutral-950 px-3 text-sm text-white placeholder:text-neutral-600 focus:border-white focus:outline-none";

	return (
		<main className="min-h-screen bg-black font-sans text-white">
			<header className="border-b border-neutral-900">
				<div className="mx-auto flex h-14 max-w-[960px] items-center justify-between px-6">
					<a href="/" aria-label="Trased home" className="text-lg font-semibold tracking-tight">
						trased
					</a>
					<div className="flex items-center gap-4 text-sm">
						<Link to="/dashboard" className="text-white hover:underline">
							Dashboard
						</Link>
						<button type="button" onClick={signOut} className="text-white hover:underline">
							Sign out
						</button>
					</div>
				</div>
			</header>

			<div className="mx-auto max-w-[960px] px-6 py-12">
				<div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-4">
					<div className="min-w-0 max-w-2xl">
						<h1 className="text-3xl font-medium tracking-tight">Vault</h1>
						<p className="mt-2 text-neutral-400">
							The logins your agents sign in with. Trased types each password into its own site, so an agent uses a login without ever
							seeing it. You choose which agents get each one.
						</p>
					</div>
					{enabled && !adding && (
						<button
							type="button"
							onClick={openForm}
							className="h-10 shrink-0 rounded bg-white px-4 text-sm font-medium text-black hover:opacity-90"
						>
							Add a login
						</button>
					)}
				</div>

				{problem && (
					<p className="mt-8 rounded border border-red-900 bg-red-950/40 p-4 text-red-200" role="alert">
						{problem}
					</p>
				)}
				{!enabled && (
					<p className="mt-8 rounded border border-neutral-800 bg-neutral-950 p-4 text-sm text-neutral-300" role="status">
						The vault is being set up on this server. Write to{" "}
						<a href="mailto:founders@trased.dev" className="text-white underline underline-offset-2">
							founders@trased.dev
						</a>{" "}
						and we will switch it on.
					</p>
				)}

				{adding && (
					<form onSubmit={add} className="mt-8 rounded border border-neutral-700 p-4 sm:p-6" aria-label="Add a login">
						<h2 className="text-lg font-medium">Add a login</h2>
						{asked && (
							<p className="mt-1 text-sm text-neutral-400">
								{asked.agent ? (
									<>
										Your agent <span className="text-white">{asked.agent.name}</span> asked for a login for{" "}
									</>
								) : (
									<>An agent asked for a login for </>
								)}
								<span className="text-white">{asked.site}</span>.
							</p>
						)}
						<div className="mt-5 grid gap-4 sm:grid-cols-2">
							<label className="block text-[13px] text-neutral-300 sm:col-span-2">
								Site
								<input
									value={form.site}
									onChange={(e) => setForm({ ...form, site: e.target.value })}
									required
									autoFocus={!form.site}
									maxLength={300}
									placeholder="github.com"
									autoComplete="off"
									autoCapitalize="none"
									spellCheck={false}
									className={field}
								/>
							</label>
							<label className="block text-[13px] text-neutral-300">
								Username or email
								<input
									value={form.username}
									onChange={(e) => setForm({ ...form, username: e.target.value })}
									required
									autoFocus={!!form.site}
									maxLength={320}
									autoComplete="off"
									autoCapitalize="none"
									spellCheck={false}
									className={field}
								/>
							</label>
							<label className="block text-[13px] text-neutral-300">
								Password
								<input
									type="password"
									value={form.password}
									onChange={(e) => setForm({ ...form, password: e.target.value })}
									required
									maxLength={1024}
									autoComplete="new-password"
									className={field}
								/>
							</label>
							<fieldset className="sm:col-span-2">
								<legend className="text-[13px] text-neutral-300">Agents that can sign in with it</legend>
								{agents.length === 0 ? (
									<p className="mt-1.5 text-sm text-neutral-400">
										Each API key is an agent.{" "}
										<Link to="/dashboard" className="text-white underline underline-offset-2">
											Create a key
										</Link>{" "}
										and it shows up here to tick.
									</p>
								) : (
									<div className="mt-2 flex flex-wrap gap-2">
										{agents.map((a) => (
											<AgentTick
												key={a.id}
												agent={a}
												checked={form.agents.includes(a.id)}
												onChange={(on) =>
													setForm({ ...form, agents: on ? [...form.agents, a.id] : form.agents.filter((id) => id !== a.id) })
												}
											/>
										))}
									</div>
								)}
							</fieldset>
						</div>
						<div className="mt-6 flex flex-wrap items-center gap-3">
							<button
								type="submit"
								disabled={busy !== null}
								className="h-10 rounded bg-white px-4 text-sm font-medium text-black hover:opacity-90 disabled:opacity-60"
							>
								{busy === "add" ? "Saving…" : "Save login"}
							</button>
							<button
								type="button"
								onClick={closeForm}
								className="h-10 rounded bg-neutral-900 px-4 text-sm text-white hover:bg-neutral-800"
							>
								Cancel
							</button>
							{formProblem && (
								<span className="text-sm text-red-300" role="alert">
									{formProblem}
								</span>
							)}
						</div>
					</form>
				)}

				{saved && !adding && (
					<p className="mt-8 rounded border border-neutral-700 p-4 text-sm" role="status">
						Saved <span className="font-medium">{saved.username}</span> for <span className="font-medium">{saved.site}</span>.{" "}
						<span className="text-neutral-400">
							{saved.agents.length > 0
								? `${saved.agents.map((id) => nameOf(id) ?? "An agent").join(", ")} can sign in with it now by calling login on the site's sign-in page.`
								: "Tick an agent on it below when you want one to sign in with it."}
						</span>
					</p>
				)}

				<ul className="mt-8 grid gap-3" aria-label="Logins">
					{logins.length === 0 && !adding && (
						<li className="rounded border border-neutral-800 p-6 text-sm text-neutral-400">
							<div className="text-base text-white">Nothing in the vault yet</div>
							<p className="mt-1 max-w-xl">
								Add a login you already have, or let an agent make one: when it signs up for a site with{" "}
								<code className="font-mono text-[13px] text-neutral-200">login</code>, the new password lands here.
							</p>
						</li>
					)}
					{logins.map((l) => {
						const row = rowOf(l);
						const wanted = asked && !adding && asked.site === l.site;
						const asking = wanted && asked.agent && !l.access.includes(asked.agent.id) ? asked.agent : null;
						return (
							<li
								key={row}
								data-asked={wanted ? "" : undefined}
								className={`rounded border p-4 sm:p-5 ${wanted ? "border-neutral-500" : "border-neutral-800"}`}
							>
								<div className={`flex items-start justify-between gap-x-4 gap-y-3 ${confirming === row ? "flex-wrap" : ""}`}>
									<div className="min-w-0">
										<div className="flex flex-wrap items-baseline gap-x-2.5">
											<span className="text-base font-medium">{l.site}</span>
											<span className="text-neutral-400 [overflow-wrap:anywhere]">{l.username}</span>
										</div>
										<div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-neutral-500">
											<span className="text-sm leading-none tracking-[0.12em] text-neutral-300" aria-label="Password hidden">
												••••••••••••
											</span>
											<span>
												{l.source === "saved" ? "Added" : "Made by an agent"} {day(l.created_at)}
											</span>
											<span>
												{l.last_used_at
													? `Last used ${l.last_used_by ? `by ${l.last_used_by.name} ` : ""}${day(l.last_used_at)}`
													: "Not used yet"}
											</span>
										</div>
									</div>
									{confirming === row ? (
										<div className="flex shrink-0 gap-2">
											<button
												type="button"
												disabled={busy !== null}
												onClick={() => remove(l)}
												className="h-8 rounded bg-red-600 px-3 text-[13px] font-medium text-white hover:bg-red-500 disabled:opacity-60"
											>
												{busy === `delete:${row}` ? "Deleting…" : "Delete login"}
											</button>
											<button
												type="button"
												onClick={() => setConfirming(null)}
												className="h-8 rounded bg-neutral-900 px-3 text-[13px] text-white hover:bg-neutral-800"
											>
												Keep
											</button>
										</div>
									) : (
										<button
											type="button"
											onClick={() => setConfirming(row)}
											className="h-8 shrink-0 rounded bg-neutral-900 px-3 text-[13px] text-white hover:bg-neutral-800"
										>
											Delete
										</button>
									)}
								</div>
								{confirming === row && (
									<p className="mt-2 text-xs text-neutral-400">
										Your agents can no longer sign in with it. The account on {l.site} itself stays as it is.
									</p>
								)}

								{asking && (
									<div className="mt-4 flex flex-wrap items-center justify-between gap-3 rounded bg-neutral-900 p-3 text-sm" role="status">
										<span>
											<span className="font-medium">{asking.name}</span> asked to sign in with this login.
										</span>
										<button
											type="button"
											disabled={busy !== null}
											onClick={async () => {
												await setAccess(l, [...l.access, asking.id]);
												settle();
											}}
											className="h-8 rounded bg-white px-3 text-[13px] font-medium text-black hover:opacity-90 disabled:opacity-60"
										>
											Allow {asking.name}
										</button>
									</div>
								)}

								<fieldset className="mt-4 border-t border-neutral-900 pt-4">
									<legend className="sr-only">
										Agents that can sign in to {l.site} as {l.username}
									</legend>
									<div className="text-xs text-neutral-500" aria-hidden="true">
										{agents.length === 0
											? "Agents"
											: l.access.length === 0
												? "No agent can use it yet. Tick the ones that should."
												: "Agents that can use it"}
									</div>
									{agents.length === 0 ? (
										<p className="mt-1.5 text-sm text-neutral-400">
											Each API key is an agent.{" "}
											<Link to="/dashboard" className="text-white underline underline-offset-2">
												Create a key
											</Link>{" "}
											and it shows up here to tick.
										</p>
									) : (
										<div className="mt-2 flex flex-wrap gap-2">
											{agents.map((a) => (
												<AgentTick
													key={a.id}
													agent={a}
													checked={l.access.includes(a.id)}
													disabled={busy !== null}
													onChange={(on) => setAccess(l, on ? [...l.access, a.id] : l.access.filter((id) => id !== a.id))}
												/>
											))}
										</div>
									)}
								</fieldset>
							</li>
						);
					})}
				</ul>
			</div>
		</main>
	);
}
