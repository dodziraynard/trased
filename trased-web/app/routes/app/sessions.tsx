import type { MetaFunction } from "react-router";
import { Link } from "react-router";
import { BTN, DayBars, Empty, PageHeader, Panel, SectionTitle, SessionTable } from "~/components/app/ui";
import { call, type Activity } from "~/lib/api";
import { useLoad, Waiting } from "./shell";

export const meta: MetaFunction = () => [{ title: "Sessions: Trased" }, { name: "robots", content: "noindex" }];

export default function Sessions() {
	const { data, problem } = useLoad(() => call<Activity>("GET", "/api/activity"));
	return (
		<>
			<PageHeader title="Sessions" lead="Every browser your agents opened: where it started, which key opened it and how long it ran." />
			<div className="mt-8">
				{!data ? (
					<Waiting problem={problem} />
				) : data.total_sessions === 0 ? (
					<Empty
						title="No sessions yet"
						action={
							<Link to="/dashboard" className={BTN.primary}>
								See how to connect
							</Link>
						}
					>
						The first browser your agent opens shows up here within a second.
					</Empty>
				) : (
					<>
						<SectionTitle>Sessions a day, last 14 days</SectionTitle>
						<Panel className="mt-3 p-5">
							<DayBars days={data.days} of="sessions" unit="sessions" />
						</Panel>
						<div className="mt-10">
							<SectionTitle aside={<span className="text-[13px] text-neutral-500">{data.total_sessions} in all</span>}>Latest sessions</SectionTitle>
							<div className="mt-3">
								<SessionTable sessions={data.sessions} />
							</div>
						</div>
					</>
				)}
			</div>
		</>
	);
}
