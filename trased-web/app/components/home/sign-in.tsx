import type { ReactNode } from "react";
import { B, Heading, Panel, WRAP } from "./ui";

/**
 * One sign-in, start to finish, as the agent lives it. Each panel is text in the
 * shape the product returns it: the page with numbered controls, and the tools' own replies.
 */
const STEPS: { tool: string; title: string; body: ReactNode; panel: ReactNode }[] = [
	{
		tool: "open",
		title: "Your agent reaches a login page.",
		body: "The page arrives as short text. Every control the agent can use has a number in front of it.",
		panel: (
			<>
				<B>open</B>
				{"  https://app.acme.com/login   profile: acme\n\n"}
				{"session_id: nATu3YMEee8hEV4y\nurl: https://app.acme.com/login\ntitle: Sign in to Acme\n\n"}
				{'    heading "Sign in"\n'}
				<B>[3]</B>
				{' textbox "Email"\n'}
				<B>[4]</B>
				{' textbox "Password"\n'}
				<B>[5]</B>
				{' button "Sign in"'}
			</>
		)
	},
	{
		tool: "login",
		title: "It signs in with a password it never reads.",
		body: "Your vault holds the login. Trased types it into the page and keeps it out of everything the agent reads afterwards: page text, markdown and screenshots. You choose which agents may use each login.",
		panel: (
			<>
				<B>login</B>
				{"  fill\n\n"}
				{"Filled the username and password for ops@yourco.com on app.acme.com. "}
				<B>The password is in the vault and was not shown.</B>
				{" Now click the form's own button."}
			</>
		)
	},
	{
		tool: "handoff",
		title: "A person takes over for the code.",
		body: (
			<>
				The site asks for a code from a phone. The agent hands the browser over and waits. You get the live browser inside the chat or by link, on any device.
				In your product, your customer opens the link with no account to create. What the person types stays between them and the site.
			</>
		),
		panel: (
			<>
				<B>click</B>
				{"  [5]\n\n"}
				{'    heading "Enter the code we sent to your phone"\n'}
				<B>[12]</B>
				{' textbox "6-digit code"\n\n'}
				<B>handoff</B>
				{'  reason: "Enter the sign-in code for Acme"\n\n'}
				{"handoff_id: hf_8Qk2\nlink: https://trased.dev/handoff/..."}
			</>
		)
	},
	{
		tool: "handoff_wait",
		title: "The agent carries on from the same page.",
		body: "The moment the person presses Done, the browser goes back to the agent, on the page they left it on.",
		panel: (
			<>
				<B>handoff_wait</B>
				{"\n\n"}
				<B>done: the person has finished.</B>
				{" The browser is yours again; look at the page to see where it is.\n\n"}
				<B>look</B>
				{'\n\n    heading "Reports"\n'}
				<B>[24]</B>
				{' button "Export CSV"\n'}
				<B>[25]</B>
				{' button "New report"'}
			</>
		)
	},
	{
		tool: "open",
		title: "Next time, it starts signed in.",
		body: "The profile keeps the sign-in when the session closes. The next session with the same profile name opens straight on the app.",
		panel: (
			<>
				<B>open</B>
				{"  https://app.acme.com/reports   profile: acme\n\n"}
				{"title: Reports · Acme\n\n"}
				{'    heading "Reports"\n'}
				<B>[24]</B>
				{' button "Export CSV"'}
			</>
		)
	}
];

export default function SignIn() {
	return (
		<section id="signin" className={WRAP}>
			<Heading
				eyebrow="How sign-in works"
				title="What happens when your agent meets a login."
				lead="One sign-in, from the login page to the next run. Each panel is what the agent receives."
			/>
			<ol className="m-0 list-none border-t border-neutral-800 p-0">
				{STEPS.map((s, i) => (
					<li key={s.title} className="grid gap-x-16 gap-y-5 border-b border-neutral-800 py-9 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
						<div className="flex min-w-0 gap-5">
							<div aria-hidden="true" className="flex w-2 shrink-0 flex-col items-center pt-[9px]">
								<span className={`h-2 w-2 ${i === 0 || i === STEPS.length - 1 ? "bg-white" : "border border-white"}`} />
								<span className="mt-2 w-px flex-1 bg-neutral-800" />
							</div>
							<div className="max-w-[440px]">
								<div className="mono mb-2.5 text-[11.5px] tracking-[0.06em] text-neutral-500">{s.tool}</div>
								<h3 className="m-0 text-[22px] leading-[1.25] font-medium tracking-[-0.4px]">{s.title}</h3>
								<p className="mt-3 mb-0 text-[15px] leading-[1.6] text-neutral-400">{s.body}</p>
							</div>
						</div>
						<div className="min-w-0">
							<Panel>{s.panel}</Panel>
						</div>
					</li>
				))}
			</ol>
		</section>
	);
}
