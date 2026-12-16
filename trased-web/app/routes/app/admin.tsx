import { useEffect, useState } from "react";
import type { MetaFunction } from "react-router";
import { Outlet, useNavigate, useOutletContext } from "react-router";
import { Loading, Problem } from "~/components/app/ui";
import { ApiError, call, type ActivityDay, type SessionRow } from "~/lib/api";
import { useApp, type App } from "./shell";

export const meta: MetaFunction = () => [{ title: "Admin: Trased" }, { name: "robots", content: "noindex" }];

export type AdminUser = {
	id: string;
	email: string;
	name: string;
	plan: string;
	subscribed: boolean;
	created_at: string;
	keys: number;
	sessions_month: number;
	minutes_month: number;
	last_session: string | null;
};
export type AdminData = {
	totals: {
		users: number;
		users_7d: number;
		plans: Record<string, number>;
		active_users_7d: number;
		sessions_today: number;
		sessions_7d: number;
		sessions_month: number;
		minutes_today: number;
		minutes_month: number;
		waitlist: number;
		demo_today?: number;
		demo_7d?: number;
		waitlist_entries?: { email: string; source: string | null; created_at: string }[];
	};
	monthly_revenue: number;
	/** `total` and `free` are null in launcher mode with no maximum. */
	browsers: { mode?: "fixed" | "launcher"; total: number | null; free: number | null; busy?: number; idle?: number; starting?: number; open_sessions: number };
	security?: { vault_key: boolean; profiles_sealed: number; profiles_plain: number; browser_token: boolean };
	plans: { id: string; name: string; price: number; minutes: number }[];
	days: (ActivityDay & { signups: number })[];
	users: AdminUser[];
	sessions: (SessionRow & { email: string | null })[];
	/** Today's sessions by outcome, and the sites that blocked agents most in the last 7 days. */
	outcomes?: { today: Record<string, number>; blocking_hosts: { host: string; sessions: number; times: number; latest: string | null }[] };
};
export type Admin = App & { data: AdminData; refresh: () => Promise<void>; refreshing: boolean };
export const useAdmin = () => useOutletContext<Admin>();

/** The admin area: one read of the whole picture, shared by its pages. To anyone else it does not exist. */
export default function AdminArea() {
	const app = useApp();
	const navigate = useNavigate();
	const [data, setData] = useState<AdminData | null>(null);
	const [problem, setProblem] = useState<string | null>(null);
	const [refreshing, setRefreshing] = useState(false);

	const refresh = async () => {
		setRefreshing(true);
		try {
			setData(await call<AdminData>("GET", "/api/admin/overview"));
			setProblem(null);
		} catch (err) {
			if (err instanceof ApiError && err.status === 404) navigate("/dashboard", { replace: true });
			else setProblem(app.fail(err));
		} finally {
			setRefreshing(false);
		}
	};

	useEffect(() => {
		refresh();
	}, []);

	if (!data) return problem ? <Problem>{problem}</Problem> : <Loading />;
	return (
		<>
			{problem && (
				<div className="mb-6">
					<Problem>{problem}</Problem>
				</div>
			)}
			<Outlet context={{ ...app, data, refresh, refreshing } satisfies Admin} />
		</>
	);
}
