import { useEffect, useState, type FormEvent } from "react";
import type { MetaFunction } from "react-router";
import { Link, useNavigate, useSearchParams } from "react-router";
import { API, ApiError, call, pendingPlan, session, setSession, type Account, type Key, type Plan, type SavedProfile } from "~/lib/api";
import { capture } from "~/lib/posthog.client";

export const meta: MetaFunction = () => [{ title: "Dashboard: Trased" }, { name: "robots", content: "noindex" }];

const hours = (minutes: number) => (minutes >= 600 ? `${Math.round(minutes / 60)} hours` : `${minutes} minutes`);

function Copy({ text, label = "Copy" }: { text: string; label?: string }) {
	const [done, setDone] = useState(false);
	return (
		<button
			type="button"
			onClick={async () => {
				await navigator.clipboard.writeText(text);
				setDone(true);
				setTimeout(() => setDone(false), 1500);
			}}
			className="h-8 shrink-0 rounded bg-neutral-800 px-3 text-[13px] hover:bg-neutral-700"
		>
			{done ? "Copied" : label}
		</button>
	);
}

/** The choice in the profile menu that asks for a new name. No profile can be called this. */
const NEW_PROFILE = "+ new";

export default function Dashboard() {
	const navigate = useNavigate();
	const [params] = useSearchParams();
	const [account, setAccount] = useState<Account | null>(null);
	const [plans, setPlans] = useState<Plan[]>([]);
	const [keys, setKeys] = useState<Key[]>([]);
	const [profiles, setProfiles] = useState<SavedProfile[]>([]);
	// A login the owner already has, typed in for their agent to sign in with.
	const [login, setLogin] = useState({ profile: "", site: "", username: "", password: "" });
	const [savedLogin, setSavedLogin] = useState<{ profile: string; site: string; username: string } | null>(null);
	// The add-a-login form stays out of the way until it is asked for.
	const [adding, setAdding] = useState(false);
	const [newProfile, setNewProfile] = useState(false);
	const [loginProblem, setLoginProblem] = useState<string | null>(null);
	const [name, setName] = useState("");
	const [fresh, setFresh] = useState<{ name: string; key: string } | null>(null);
	const [problem, setProblem] = useState<string | null>(null);
	const [busy, setBusy] = useState<string | null>(null);
	// The key whose Revoke was pressed and is waiting for a second, deliberate press.
	const [confirming, setConfirming] = useState<string | null>(null);

	// Every login in one list, whichever profile holds it.
	const logins = profiles
		.flatMap((p) => p.credentials.map((c) => ({ profile: p.name, c })))
		.sort((a, b) => a.c.site.localeCompare(b.c.site));

	const fail = (err: unknown) => {
		if (err instanceof ApiError && err.status === 401) {
			setSession(null);
			navigate("/login", { replace: true });
			return;
		}
		setProblem(err instanceof ApiError ? err.message : "That did not go through. Try again in a moment.");
	};

	const load = async () => {
		const [a, k, p] = await Promise.all([
			call<Account>("GET", "/api/auth/me"),
			call<{ keys: Key[] }>("GET", "/api/keys"),
			call<{ profiles: SavedProfile[] }>("GET", "/api/profiles")
		]);
		setAccount(a);
		setKeys(k.keys);
		setProfiles(p.profiles);
		return a;
	};

	const checkout = async (plan: string) => {
		setBusy(plan);
		setProblem(null);
		try {
			capture("checkout_started", { plan });
			const { url } = await call<{ url: string }>("POST", "/api/billing/create-checkout-session", { plan });
			window.location.href = url;
		} catch (err) {
			fail(err);
			setBusy(null);
		}
	};

	useEffect(() => {
		if (!session()) {
			navigate("/login", { replace: true });
			return;
		}
		fetch(`${API}/api/plans`)
			.then((r) => r.json())
			.then((p) => setPlans(p.plans))
			.catch(() => {});
		load()
			.then((a) => {
				// Someone who chose a paid plan on the pricing table goes straight to paying for it.
				const wanted = pendingPlan(true);
				if (wanted && a.billing.available && a.plan.id === "free") checkout(wanted);
			})
			.catch(fail);
	}, []);

	const createKey = async (e: FormEvent) => {
		e.preventDefault();
		setBusy("key");
		setProblem(null);
		try {
			const made = await call<{ name: string; key: string }>("POST", "/api/keys", { name });
			setFresh(made);
			setName("");
			capture("api_key_created");
			await load();
		} catch (err) {
			fail(err);
		} finally {
			setBusy(null);
		}
	};

	const openLoginForm = () => {
		setLogin({ profile: profiles[0]?.name ?? "", site: "", username: "", password: "" });
		setNewProfile(false);
		setLoginProblem(null);
		setSavedLogin(null);
		setAdding(true);
	};

	const closeLoginForm = () => {
		// Nothing typed is kept once the form is put away.
		setLogin({ profile: "", site: "", username: "", password: "" });
		setLoginProblem(null);
		setAdding(false);
	};

	const addLogin = async (e: FormEvent) => {
		e.preventDefault();
		setBusy("login");
		setLoginProblem(null);
		try {
			const made = await call<{ profile: string; site: string; username: string }>(
				"POST",
				`/api/profiles/${encodeURIComponent(login.profile.trim())}/credentials`,
				{ site: login.site, username: login.username, password: login.password }
			);
			closeLoginForm();
			setSavedLogin(made);
			await load();
		} catch (err) {
			// Said beside the form: the page's own notice is at the top, out of sight from here.
			if (err instanceof ApiError && err.status !== 401) setLoginProblem(err.message);
			else fail(err);
		} finally {
			setBusy(null);
		}
	};

	// `what` names the row for the busy and confirming states: "profile:<name>" or "login:<name>:<site>:<username>".
	const remove = async (what: string, path: string) => {
		setBusy(what);
		try {
			await call("DELETE", path);
			setConfirming(null);
			await load();
		} catch (err) {
			fail(err);
		} finally {
			setBusy(null);
		}
	};

	const revoke = async (key: Key) => {
		setBusy(key.id);
		try {
			await call("DELETE", `/api/keys/${key.id}`);
			if (fresh?.name === key.name) setFresh(null);
			setConfirming(null);
			await load();
		} catch (err) {
			fail(err);
		} finally {
			setBusy(null);
		}
	};

	const portal = async () => {
		setBusy("portal");
		try {
			const { url } = await call<{ url: string }>("POST", "/api/billing/create-portal-session");
			window.location.href = url;
		} catch (err) {
			fail(err);
			setBusy(null);
		}
	};

	const signOut = async () => {
		await call("POST", "/api/auth/logout").catch(() => {});
		setSession(null);
		navigate("/", { replace: true });
	};

	if (!account) {
		return (
			<main className="flex min-h-screen items-center justify-center bg-black font-sans text-neutral-400" role="status">
				{problem ?? "Loading…"}
			</main>
		);
	}

	const { plan, usage, billing } = account;
	const used = Math.min(100, (usage.minutes_used / usage.minutes_included) * 100);
	const upgrades = plans.filter((p) => p.price > plan.price);
	const sample = fresh?.key ?? "YOUR_API_KEY";
	const curl = `curl -X POST ${API}/v1/capture \\\n  -H "Authorization: Bearer ${sample}" \\\n  -H "Content-Type: application/json" \\\n  -d '{"url": "https://example.com", "markdown": true}'`;
	const mcp = `claude mcp add --transport http trased ${API}/mcp`;

	return (
		<main className="min-h-screen bg-black font-sans text-white">
			<header className="border-b border-neutral-900">
				<div className="mx-auto flex h-14 max-w-[960px] items-center justify-between px-6">
					<a href="/" aria-label="Trased home" className="text-lg font-semibold tracking-tight">
						trased
					</a>
					<div className="flex items-center gap-4 text-sm text-neutral-400">
						<span className="hidden sm:inline">{account.email}</span>
						{account.is_admin && (
							<a href="/admin" className="text-white hover:underline">
								Admin
							</a>
						)}
						<button type="button" onClick={signOut} className="text-white hover:underline">
							Sign out
						</button>
					</div>
				</div>
			</header>

			<div className="mx-auto max-w-[960px] px-6 py-12">
				{params.get("upgraded") && (
					<p className="mb-8 rounded border border-neutral-800 bg-neutral-950 p-4" role="status">
						Thanks, payment received. Your new plan shows here within a few seconds; reload if it still says {plan.name}.
					</p>
				)}
				{problem && (
					<p className="mb-8 rounded border border-red-900 bg-red-950/40 p-4 text-red-200" role="alert">
						{problem}
					</p>
				)}

				<section aria-labelledby="plan">
					<h1 id="plan" className="font-mono text-xs uppercase tracking-widest text-neutral-500">
						Plan and usage
					</h1>
					<div className="mt-4 grid gap-px overflow-hidden rounded border border-neutral-800 bg-neutral-800 sm:grid-cols-3">
						<div className="bg-black p-6">
							<div className="text-sm text-neutral-400">Plan</div>
							<div className="mt-2 text-3xl font-medium tracking-tight">{plan.name}</div>
							<div className="mt-1 text-sm text-neutral-400">{plan.price ? `$${plan.price} a month` : "No card needed"}</div>
						</div>
						<div className="bg-black p-6">
							<div className="text-sm text-neutral-400">Browser time this month</div>
							<div className="mt-2 text-3xl font-medium tracking-tight">
								{usage.minutes_used} <span className="text-base font-normal text-neutral-400">of {hours(usage.minutes_included)}</span>
							</div>
							<div
								className="mt-3 h-1.5 overflow-hidden rounded bg-neutral-800"
								role="progressbar"
								aria-valuenow={Math.round(used)}
								aria-valuemin={0}
								aria-valuemax={100}
								aria-label="Browser time used"
							>
								<div className="h-full bg-white" style={{ width: `${used}%` }} />
							</div>
						</div>
						<div className="bg-black p-6">
							<div className="text-sm text-neutral-400">Browsers open now</div>
							<div className="mt-2 text-3xl font-medium tracking-tight">
								{usage.browsers_open} <span className="text-base font-normal text-neutral-400">of {plan.browsers}</span>
							</div>
						</div>
					</div>
					<div className="mt-4 flex flex-wrap items-center gap-3">
						{billing.available &&
							upgrades.map((p) => (
								<button
									key={p.id}
									type="button"
									disabled={busy !== null}
									onClick={() => checkout(p.id)}
									className="rounded bg-white px-4 py-2.5 text-left text-black hover:opacity-90 disabled:opacity-60"
								>
									<span className="block text-sm font-medium">
										{busy === p.id ? "Opening checkout…" : `Upgrade to ${p.name} · $${p.price} a month`}
									</span>
									<span className="block text-xs text-neutral-600">
										{hours(p.minutes)} a month, {p.browsers} browsers at a time
									</span>
								</button>
							))}
						{billing.subscribed && (
							<button
								type="button"
								disabled={busy !== null}
								onClick={portal}
								className="h-10 rounded bg-neutral-900 px-4 text-sm hover:bg-neutral-800 disabled:opacity-60"
							>
								{busy === "portal" ? "Opening…" : "Manage billing"}
							</button>
						)}
						{!billing.available && upgrades.length > 0 && <span className="text-sm text-neutral-500">Paid plans open shortly.</span>}
					</div>
				</section>

				<section aria-labelledby="keys" className="mt-14">
					<h2 id="keys" className="font-mono text-xs uppercase tracking-widest text-neutral-500">
						API keys
					</h2>
					{fresh && (
						<div className="mt-4 rounded border border-white p-4" role="status">
							<div className="text-sm">
								Your key <span className="font-medium">{fresh.name}</span>. Copy it now: it isn't shown again.
							</div>
							<div className="mt-3 flex items-center gap-3">
								<code className="min-w-0 flex-1 overflow-x-auto whitespace-nowrap rounded bg-neutral-950 px-3 py-2 font-mono text-[13px]">
									{fresh.key}
								</code>
								<Copy text={fresh.key} />
							</div>
						</div>
					)}
					<ul className="mt-4 divide-y divide-neutral-900 rounded border border-neutral-800">
						{keys.length === 0 && <li className="p-4 text-sm text-neutral-500">No keys yet. Create one to make your first call.</li>}
						{keys.map((k) => (
							<li key={k.id} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-3 p-4">
								<div className="min-w-0">
									<div className="truncate">{k.name}</div>
									<div className="text-xs text-neutral-500">
										{confirming === k.id
											? "Anything using this key stops working straight away."
											: `Created ${new Date(k.created_at).toLocaleDateString()}`}
									</div>
								</div>
								{confirming === k.id ? (
									<div className="flex shrink-0 gap-2">
										<button
											type="button"
											disabled={busy !== null}
											onClick={() => revoke(k)}
											className="h-8 rounded bg-red-600 px-3 text-[13px] font-medium text-white hover:bg-red-500 disabled:opacity-60"
										>
											{busy === k.id ? "Revoking…" : "Revoke key"}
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
										onClick={() => setConfirming(k.id)}
										className="h-8 shrink-0 rounded bg-neutral-900 px-3 text-[13px] text-white hover:bg-neutral-800"
									>
										Revoke
									</button>
								)}
							</li>
						))}
					</ul>
					<form onSubmit={createKey} className="mt-4 flex flex-wrap gap-3">
						<label htmlFor="key-name" className="sr-only">
							Key name
						</label>
						<input
							id="key-name"
							value={name}
							onChange={(e) => setName(e.target.value)}
							maxLength={60}
							placeholder="What is it for? e.g. production"
							className="h-10 min-w-0 flex-1 basis-60 rounded border border-neutral-700 bg-neutral-950 px-3 text-sm placeholder:text-neutral-600 focus:border-white focus:outline-none"
						/>
						<button
							type="submit"
							disabled={busy !== null}
							className="h-10 rounded bg-white px-4 text-sm font-medium text-black hover:opacity-90 disabled:opacity-60"
						>
							{busy === "key" ? "Creating…" : "Create key"}
						</button>
					</form>
				</section>

				<section aria-labelledby="start" className="mt-14">
					<h2 id="start" className="font-mono text-xs uppercase tracking-widest text-neutral-500">
						Make your first call
					</h2>
					<div className="mt-4 grid gap-4">
						<div className="rounded border border-neutral-800">
							<div className="flex items-center justify-between border-b border-neutral-900 px-4 py-2 text-sm text-neutral-400">
								Read any page as markdown
								<Copy text={curl} />
							</div>
							<pre className="overflow-x-auto p-4 font-mono text-[13px] leading-relaxed">{curl}</pre>
						</div>
						<div className="rounded border border-neutral-800">
							<div className="flex items-center justify-between border-b border-neutral-900 px-4 py-2 text-sm text-neutral-400">
								Give Claude Code a browser
								<Copy text={mcp} />
							</div>
							<pre className="overflow-x-auto p-4 font-mono text-[13px] leading-relaxed">{mcp}</pre>
							<p className="border-t border-neutral-900 px-4 py-3 text-sm text-neutral-400">
								Claude opens a Trased page where you paste a key once. The same address works in Cursor and any MCP client.
							</p>
						</div>
					</div>
				</section>

				<section aria-labelledby="logins" className="mt-14">
					<div className="flex items-center justify-between gap-4">
						<h2 id="logins" className="font-mono text-xs uppercase tracking-widest text-neutral-500">
							Saved logins
						</h2>
						{!adding && (
							<button
								type="button"
								onClick={openLoginForm}
								className="h-8 shrink-0 rounded bg-white px-3 text-[13px] font-medium text-black hover:opacity-90"
							>
								Add a login
							</button>
						)}
					</div>
					<p className="mt-3 max-w-2xl text-sm text-neutral-400">
						Sites your agent can sign in to. Trased types the password into the site, so your agent never sees it, and it can't be read back
						here either.
					</p>

					{adding && (
						<form onSubmit={addLogin} className="mt-4 rounded border border-neutral-700 p-4 sm:p-5" aria-label="Add a login">
							<div className="grid gap-4 sm:grid-cols-2">
								<label className="block text-[13px] text-neutral-300 sm:col-span-2">
									Site
									<input
										value={login.site}
										onChange={(e) => setLogin({ ...login, site: e.target.value })}
										required
										autoFocus
										maxLength={300}
										placeholder="github.com"
										autoComplete="off"
										autoCapitalize="none"
										spellCheck={false}
										className="mt-1.5 h-10 w-full rounded border border-neutral-700 bg-neutral-950 px-3 text-sm text-white placeholder:text-neutral-600 focus:border-white focus:outline-none"
									/>
								</label>
								<label className="block text-[13px] text-neutral-300">
									Username or email
									<input
										value={login.username}
										onChange={(e) => setLogin({ ...login, username: e.target.value })}
										required
										maxLength={320}
										autoComplete="off"
										autoCapitalize="none"
										spellCheck={false}
										className="mt-1.5 h-10 w-full rounded border border-neutral-700 bg-neutral-950 px-3 text-sm text-white placeholder:text-neutral-600 focus:border-white focus:outline-none"
									/>
								</label>
								<label className="block text-[13px] text-neutral-300">
									Password
									<input
										type="password"
										value={login.password}
										onChange={(e) => setLogin({ ...login, password: e.target.value })}
										required
										maxLength={1024}
										autoComplete="new-password"
										className="mt-1.5 h-10 w-full rounded border border-neutral-700 bg-neutral-950 px-3 text-sm text-white placeholder:text-neutral-600 focus:border-white focus:outline-none"
									/>
								</label>
								<div className="sm:col-span-2">
									<label htmlFor="login-profile" className="block text-[13px] text-neutral-300">
										Profile
									</label>
									<div className="mt-1.5 flex flex-wrap gap-3">
										{profiles.length > 0 && (
											<select
												id="login-profile"
												value={newProfile ? NEW_PROFILE : login.profile}
												onChange={(e) => {
													const picked = e.target.value;
													setNewProfile(picked === NEW_PROFILE);
													setLogin({ ...login, profile: picked === NEW_PROFILE ? "" : picked });
												}}
												className="h-10 min-w-40 rounded border border-neutral-700 bg-neutral-950 px-3 text-sm text-white focus:border-white focus:outline-none"
											>
												{profiles.map((p) => (
													<option key={p.name} value={p.name}>
														{p.name}
													</option>
												))}
												<option value={NEW_PROFILE}>New profile…</option>
											</select>
										)}
										{(newProfile || profiles.length === 0) && (
											<input
												id={profiles.length === 0 ? "login-profile" : undefined}
												aria-label="New profile name"
												value={login.profile}
												onChange={(e) => setLogin({ ...login, profile: e.target.value })}
												required
												maxLength={64}
												pattern="[A-Za-z0-9_\-]{1,64}"
												title="Letters, digits, dashes and underscores"
												placeholder="work"
												autoComplete="off"
												autoCapitalize="none"
												spellCheck={false}
												className="h-10 min-w-0 flex-1 basis-40 rounded border border-neutral-700 bg-neutral-950 px-3 font-mono text-[13px] text-white placeholder:text-neutral-600 focus:border-white focus:outline-none sm:max-w-60"
											/>
										)}
									</div>
									<p className="mt-1.5 text-xs text-neutral-500">
										A profile is one signed-in browser. Your agent names it when it opens a session, and gets the logins saved in it.
									</p>
								</div>
							</div>
							<div className="mt-5 flex flex-wrap items-center gap-3">
								<button
									type="submit"
									disabled={busy !== null}
									className="h-10 rounded bg-white px-4 text-sm font-medium text-black hover:opacity-90 disabled:opacity-60"
								>
									{busy === "login" ? "Saving…" : "Save login"}
								</button>
								<button
									type="button"
									onClick={closeLoginForm}
									className="h-10 rounded bg-neutral-900 px-4 text-sm text-white hover:bg-neutral-800"
								>
									Cancel
								</button>
								{loginProblem && (
									<span className="text-sm text-red-300" role="alert">
										{loginProblem}
									</span>
								)}
							</div>
						</form>
					)}

					{savedLogin && !adding && (
						<div className="mt-4 rounded border border-neutral-700 p-4 text-sm" role="status">
							<div>
								Saved <span className="font-medium">{savedLogin.username}</span> for <span className="font-medium">{savedLogin.site}</span>.
							</div>
							<div className="mt-1 text-neutral-400">
								To use it, your agent opens a session with the profile{" "}
								<code className="font-mono text-[13px] text-neutral-200">{savedLogin.profile}</code>, goes to the sign-in page and calls{" "}
								<code className="font-mono text-[13px] text-neutral-200">login</code>.
							</div>
						</div>
					)}

					<ul className="mt-4 divide-y divide-neutral-900 rounded border border-neutral-800">
						{logins.length === 0 && (
							<li className="p-4 text-sm text-neutral-500">
								No logins yet. Add one you already have, or let your agent create one when it signs up for a site.
							</li>
						)}
						{logins.map(({ profile, c }) => {
							const row = `login:${profile}:${c.site}:${c.username}`;
							return (
								<li key={row} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-3 p-4">
									<div className="min-w-0">
										<div className="flex flex-wrap items-baseline gap-x-2">
											<span className="font-medium">{c.site}</span>
											<span className="break-all text-neutral-400">{c.username}</span>
										</div>
										<div className="mt-0.5 text-xs text-neutral-500">
											{confirming === row ? (
												"Your agent can no longer sign in with it. The account on the site is not touched."
											) : (
												<>
													Profile <span className="font-mono text-neutral-400">{profile}</span> ·{" "}
													{c.last_used_at
														? `last used ${new Date(c.last_used_at).toLocaleDateString()}`
														: c.source === "saved"
															? "added by you, not used yet"
															: "made by Trased, not used yet"}
												</>
											)}
										</div>
									</div>
									{confirming === row ? (
										<div className="flex shrink-0 gap-2">
											<button
												type="button"
												disabled={busy !== null}
												onClick={() =>
													remove(
														row,
														`/api/profiles/${encodeURIComponent(profile)}/credentials?site=${encodeURIComponent(c.site)}&username=${encodeURIComponent(c.username)}`
													)
												}
												className="h-8 rounded bg-red-600 px-3 text-[13px] font-medium text-white hover:bg-red-500 disabled:opacity-60"
											>
												{busy === row ? "Deleting…" : "Delete login"}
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
								</li>
							);
						})}
					</ul>

					{profiles.length > 0 && (
						<>
							<h3 className="mt-8 text-sm font-medium">Profiles</h3>
							<p className="mt-1 max-w-2xl text-sm text-neutral-400">
								Each keeps one browser signed in between sessions. Deleting one signs it out everywhere and removes its logins.
							</p>
							<ul className="mt-3 divide-y divide-neutral-900 rounded border border-neutral-800">
								{profiles.map((p) => {
									const row = `profile:${p.name}`;
									return (
										<li key={p.name} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-3 p-4">
											<div className="min-w-0">
												<div className="truncate font-mono text-[13px]">{p.name}</div>
												<div className="mt-0.5 text-xs text-neutral-500">
													{confirming === row
														? "Its sign-ins and saved logins are erased. The accounts on the sites themselves are not touched."
														: `${p.credentials.length} ${p.credentials.length === 1 ? "login" : "logins"} · ${p.cookies} ${p.cookies === 1 ? "cookie" : "cookies"} · last used ${new Date(p.updated_at).toLocaleDateString()}`}
												</div>
											</div>
											{confirming === row ? (
												<div className="flex shrink-0 gap-2">
													<button
														type="button"
														disabled={busy !== null}
														onClick={() => remove(row, `/api/profiles/${encodeURIComponent(p.name)}`)}
														className="h-8 rounded bg-red-600 px-3 text-[13px] font-medium text-white hover:bg-red-500 disabled:opacity-60"
													>
														{busy === row ? "Deleting…" : "Delete profile"}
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
										</li>
									);
								})}
							</ul>
						</>
					)}
				</section>
			</div>
		</main>
	);
}
