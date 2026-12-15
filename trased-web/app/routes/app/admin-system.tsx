import { ShieldCheck, TriangleAlert } from "lucide-react";
import { PageHeader, Panel, SectionTitle, Stat, StatGrid } from "~/components/app/ui";
import { useAdmin, type AdminData } from "./admin";
import { inUse, Refresh } from "./admin-overview";

type Check = { ok: boolean; title: string; detail: string };

function checks(data: AdminData): Check[] {
	const s = data.security;
	if (!s) return [];
	return [
		{
			ok: s.vault_key,
			title: "Encryption key",
			detail: s.vault_key ? "Set. Saved profiles and vault logins are encrypted before they are stored." : "Set TRASED_VAULT_KEY on trased-api to encrypt saved profiles and switch the vault on."
		},
		{
			ok: s.profiles_plain === 0,
			title: "Saved profiles",
			detail: `${s.profiles_sealed} encrypted, ${s.profiles_plain} unencrypted.`
		},
		{
			ok: s.browser_token,
			title: "Browser containers",
			detail: !s.browser_token
				? "Called without a token. Set TRASED_BROWSERD_TOKEN on trased-api and BROWSERD_TOKEN on each browser."
				: data.browsers.mode === "launcher"
					? "Each browser has a token of its own, from the launcher."
					: "Called with a token."
		}
	];
}

/** The security checks that are failing, as short sentences. */
export const securityIssues = (data: AdminData) =>
	checks(data)
		.filter((c) => !c.ok)
		.map((c) => `${c.title}: ${c.detail}`);

export default function AdminSystem() {
	const { data } = useAdmin();
	const { browsers, totals } = data;
	const list = checks(data);
	return (
		<>
			<PageHeader title="System" lead="The browser pool and the protections around what customers leave with us." action={<Refresh />} />
			<section aria-labelledby="pool" className="mt-8">
				<SectionTitle id="pool">Browser pool</SectionTitle>
				<div className="mt-3">
					{browsers.mode === "launcher" ? (
						<StatGrid>
							<Stat label="In use" value={inUse(browsers)} unit={browsers.total == null ? undefined : `of ${browsers.total}`} note={browsers.total == null ? "no maximum set" : "the launcher's maximum"} />
							<Stat label="Ready" value={browsers.idle ?? 0} note={`${browsers.starting ?? 0} starting`} />
							<Stat label="Sessions open" value={browsers.open_sessions} note={`${totals.sessions_today} opened today`} />
						</StatGrid>
					) : (
						<StatGrid>
							<Stat label="Browsers" value={browsers.total ?? 0} note="slots the API can lease" />
							<Stat label="In use" value={inUse(browsers)} unit={`of ${browsers.total ?? 0}`} note={`${browsers.free ?? 0} free`} />
							<Stat label="Sessions open" value={browsers.open_sessions} note={`${totals.sessions_today} opened today`} />
						</StatGrid>
					)}
				</div>
			</section>

			<section aria-labelledby="security" className="mt-10">
				<SectionTitle id="security">Security</SectionTitle>
				<Panel className="mt-3">
					<ul className="divide-y divide-neutral-900" aria-label="Security checks">
						{list.map((c) => (
							<li key={c.title} className="flex gap-3.5 px-4 py-3.5 sm:px-5" data-ok={c.ok}>
								{c.ok ? (
									<ShieldCheck size={18} className="mt-0.5 shrink-0 text-neutral-300" aria-hidden="true" />
								) : (
									<TriangleAlert size={18} className="mt-0.5 shrink-0 text-amber-300" aria-hidden="true" />
								)}
								<div className="min-w-0">
									<div className="text-sm font-medium">
										{c.title}
										<span className="sr-only">{c.ok ? " (in place)" : " (needs attention)"}</span>
									</div>
									<div className={`mt-0.5 text-sm ${c.ok ? "text-neutral-400" : "text-amber-200"}`}>{c.detail}</div>
								</div>
							</li>
						))}
						{list.length === 0 && <li className="px-5 py-4 text-sm text-neutral-500">This server does not report its security settings.</li>}
					</ul>
				</Panel>
			</section>

			<section aria-labelledby="plans" className="mt-10">
				<SectionTitle id="plans">Accounts by plan</SectionTitle>
				<div className="mt-3">
					<StatGrid>
						{data.plans.map((p) => (
							<Stat key={p.id} label={p.name} value={totals.plans[p.id] ?? 0} note={p.price ? `$${p.price * (totals.plans[p.id] ?? 0)} a month` : "free"} />
						))}
					</StatGrid>
				</div>
			</section>
		</>
	);
}
