import { Empty, PageHeader, SessionTable } from "~/components/app/ui";
import { useAdmin } from "./admin";
import { Refresh } from "./admin-overview";

export default function AdminSessions() {
	const { data } = useAdmin();
	return (
		<>
			<PageHeader title="Sessions" lead="The latest 100 browser sessions across every account, newest first. Open one to see every step it took." action={<Refresh />} />
			<div className="mt-8">
				{data.sessions.length === 0 ? <Empty title="No sessions yet">The first browser anyone opens shows here.</Empty> : <SessionTable sessions={data.sessions} who href={(s) => `/admin/sessions/${s.id}`} />}
			</div>
		</>
	);
}
