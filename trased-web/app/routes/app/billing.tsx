import { useEffect, useState } from "react";
import type { MetaFunction } from "react-router";
import { BTN, Meter, PageHeader, Panel, Pill, Problem, Stat, StatGrid, hours } from "~/components/app/ui";
import { API, call, type Plan } from "~/lib/api";
import { CUSTOM, PLANS } from "~/lib/plans";
import { useApp } from "./shell";

export const meta: MetaFunction = () => [{ title: "Plan and billing: Trased" }, { name: "robots", content: "noindex" }];

export default function Billing() {
	const { account, fail, checkout, paying } = useApp();
	const [plans, setPlans] = useState<Plan[]>([]);
	const [opening, setOpening] = useState(false);
	const [problem, setProblem] = useState<string | null>(null);

	useEffect(() => {
		fetch(`${API}/api/plans`)
			.then((r) => r.json())
			.then((p) => setPlans(p.plans))
			.catch(() => {});
	}, []);

	const portal = async () => {
		setOpening(true);
		setProblem(null);
		try {
			const { url } = await call<{ url: string }>("POST", "/api/billing/create-portal-session");
			window.location.href = url;
		} catch (err) {
			setProblem(fail(err));
			setOpening(false);
		}
	};

	const { plan, usage, billing } = account;
	const manage = billing.subscribed ? (
		<button type="button" disabled={opening || paying !== null} onClick={portal} className={BTN.plain}>
			{opening ? "Opening…" : "Manage billing"}
		</button>
	) : undefined;

	return (
		<>
			<PageHeader title="Plan and billing" lead="What your plan includes, what you have used this month, and where to change it." action={manage} />
			{problem && (
				<div className="mt-6">
					<Problem>{problem}</Problem>
				</div>
			)}
			<div className="mt-8">
				<StatGrid>
					<Stat label="Plan" value={plan.name} note={plan.price ? `$${plan.price} a month` : "No card needed"} />
					<Stat label="Browser time this month" value={usage.minutes_used} unit={`of ${hours(usage.minutes_included)}`}>
						<Meter value={(usage.minutes_used / usage.minutes_included) * 100} label="Browser time used" />
					</Stat>
					<Stat label="Browsers at a time" value={plan.browsers} note={`${usage.browsers_open} open now`} />
				</StatGrid>
			</div>

			<h2 className="app-h mt-10 text-sm font-medium">Plans</h2>
			<div className="mt-3 grid gap-3 md:grid-cols-2 xl:grid-cols-4">
				{plans.map((p) => {
					const current = p.id === plan.id;
					const copy = PLANS.find((x) => x.id === p.id);
					return (
						<Panel key={p.id} className={`flex flex-col p-5 ${current ? "border-neutral-500" : ""}`}>
							<div className="flex items-center justify-between gap-2">
								<div className="text-base font-medium">{p.name}</div>
								{current && <Pill strong>Your plan</Pill>}
							</div>
							<div className="mt-3 text-[28px] font-medium leading-none tracking-tight">
								${p.price}
								<span className="ml-1.5 text-sm font-normal tracking-normal text-neutral-500">a month</span>
							</div>
							{copy && <p className="mt-3 text-sm text-neutral-400">{copy.lead}</p>}
							<ul className="mt-4 grid gap-1.5 text-sm text-neutral-200">
								<li>{hours(p.minutes)} of browser time a month</li>
								<li>
									{p.browsers} {p.browsers === 1 ? "browser" : "browsers"} at a time
								</li>
							</ul>
							<div className="mt-auto pt-5">
								{current ? (
									<span className="text-[13px] text-neutral-500">{billing.subscribed ? "Renews monthly" : "Active"}</span>
								) : p.price > plan.price ? (
									billing.available ? (
										<button type="button" disabled={paying !== null || opening} onClick={() => checkout(p.id)} className={`${BTN.primary} w-full`}>
											{paying === p.id ? "Opening checkout…" : `Upgrade to ${p.name}`}
										</button>
									) : (
										<span className="text-[13px] text-neutral-500">Opens shortly</span>
									)
								) : billing.subscribed ? (
									<button type="button" disabled={opening || paying !== null} onClick={portal} className={`${BTN.plain} w-full`}>
										Change in billing
									</button>
								) : null}
							</div>
						</Panel>
					);
				})}
				<Panel className="flex flex-col p-5">
					<div className="text-base font-medium">{CUSTOM.name}</div>
					<div className="mt-3 text-[22px] font-medium leading-7 tracking-tight">{CUSTOM.price}</div>
					<p className="mt-3 text-sm text-neutral-400">{CUSTOM.lead}</p>
					<ul className="mt-4 grid gap-1.5 text-sm text-neutral-200">
						{CUSTOM.lines.slice(0, 2).map((line) => (
							<li key={line}>{line}</li>
						))}
					</ul>
					<div className="mt-auto pt-5">
						<a href={CUSTOM.href} className={`${BTN.plain} w-full`}>
							{CUSTOM.cta}
						</a>
					</div>
				</Panel>
			</div>
			<p className="mt-6 text-sm text-neutral-400">
				Running more than this? Write to{" "}
				<a href="mailto:founders@trased.dev" className="text-white underline underline-offset-2">
					founders@trased.dev
				</a>{" "}
				and we will set it up.
			</p>
		</>
	);
}
