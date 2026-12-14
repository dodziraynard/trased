import { Search } from "lucide-react";
import { useState } from "react";
import { PageHeader, Panel, Pill, TD, TH, shortDay, when } from "~/components/app/ui";
import { useAdmin } from "./admin";
import { Refresh } from "./admin-overview";

export default function AdminAccounts() {
	const { data } = useAdmin();
	const [find, setFind] = useState("");
	const plan = (id: string) => data.plans.find((p) => p.id === id);
	const needle = find.trim().toLowerCase();
	const users = needle ? data.users.filter((u) => u.email.toLowerCase().includes(needle) || u.name.toLowerCase().includes(needle)) : data.users;

	return (
		<>
			<PageHeader title="Accounts" lead={`${data.totals.users} in all, the most recently active first.`} action={<Refresh />} />
			<div className="relative mt-8 sm:max-w-xs">
				<Search size={15} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-neutral-500" aria-hidden="true" />
				<label className="sr-only" htmlFor="find">
					Find an account
				</label>
				<input
					id="find"
					value={find}
					onChange={(e) => setFind(e.target.value)}
					placeholder="Find by email or name"
					className="h-9 w-full rounded-md border border-neutral-800 bg-neutral-950 pl-9 pr-3 text-sm placeholder:text-neutral-600 focus:border-neutral-500 focus:outline-none"
				/>
			</div>
			<Panel className="mt-4 overflow-x-auto">
				<table className="w-full text-sm">
					<thead className="border-b border-neutral-800">
						<tr>
							<th className={TH}>Account</th>
							<th className={TH}>Plan</th>
							<th className={`${TH} text-right`}>Minutes this month</th>
							<th className={`${TH} text-right`}>Sessions</th>
							<th className={`${TH} text-right`}>Keys</th>
							<th className={TH}>Last session</th>
							<th className={TH}>Joined</th>
						</tr>
					</thead>
					<tbody className="divide-y divide-neutral-900">
						{users.map((u) => {
							const included = plan(u.plan)?.minutes ?? 0;
							const over = included > 0 && u.minutes_month >= included;
							return (
								<tr key={u.id}>
									<td className={TD}>
										<div>{u.email}</div>
										{u.name && <div className="text-[13px] text-neutral-500">{u.name}</div>}
									</td>
									<td className={TD}>{u.plan === "free" ? <span className="text-neutral-400">Free</span> : <Pill strong>{plan(u.plan)?.name ?? u.plan}</Pill>}</td>
									<td className={`${TD} text-right tabular-nums`}>
										{u.minutes_month} <span className="text-neutral-500">of {included}</span>
										{over && <span className="ml-2 text-xs text-red-300">at limit</span>}
									</td>
									<td className={`${TD} text-right tabular-nums`}>{u.sessions_month}</td>
									<td className={`${TD} text-right tabular-nums`}>{u.keys}</td>
									<td className={`${TD} text-neutral-400`}>{u.last_session ? when(u.last_session) : "Never"}</td>
									<td className={`${TD} text-neutral-400`}>{shortDay(u.created_at)}</td>
								</tr>
							);
						})}
						{!users.length && (
							<tr>
								<td className="px-4 py-8 text-center text-neutral-500" colSpan={7}>
									{needle ? "No account matches." : "The first account to sign up shows here."}
								</td>
							</tr>
						)}
					</tbody>
				</table>
			</Panel>
		</>
	);
}
