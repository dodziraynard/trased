import { LogOut } from "lucide-react";
import type { MetaFunction } from "react-router";
import { useNavigate } from "react-router";
import { BTN, PageHeader, Panel, day } from "~/components/app/ui";
import { call, setSession } from "~/lib/api";
import { useApp } from "./shell";

export const meta: MetaFunction = () => [{ title: "Account: Trased" }, { name: "robots", content: "noindex" }];

function Row({ label, children }: { label: string; children: React.ReactNode }) {
	return (
		<div className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1 px-4 py-3.5 sm:px-5">
			<dt className="text-sm text-neutral-400">{label}</dt>
			<dd className="min-w-0 text-sm [overflow-wrap:anywhere]">{children}</dd>
		</div>
	);
}

export default function AccountPage() {
	const { account } = useApp();
	const navigate = useNavigate();
	const signOut = async () => {
		await call("POST", "/api/auth/logout").catch(() => {});
		setSession(null);
		navigate("/", { replace: true });
	};
	return (
		<>
			<PageHeader title="Account" lead="Who you are signed in as." />
			<Panel className="mt-8">
				<dl className="divide-y divide-neutral-900">
					<Row label="Email">{account.email}</Row>
					{account.name && <Row label="Name">{account.name}</Row>}
					{account.created_at && <Row label="Member since">{day(account.created_at)}</Row>}
					<Row label="Plan">{account.plan.name}</Row>
				</dl>
			</Panel>
			<div className="mt-6 flex flex-wrap items-center justify-between gap-4">
				<p className="text-sm text-neutral-400">
					To change your email or close your account, write to{" "}
					<a href="mailto:founders@trased.dev" className="text-white underline underline-offset-2">
						founders@trased.dev
					</a>
					.
				</p>
				<button type="button" onClick={signOut} className={BTN.plain}>
					<LogOut size={15} aria-hidden="true" />
					Sign out
				</button>
			</div>
		</>
	);
}
