import { Heading, WRAP } from "./ui";

export const FAQ = [
	[
		"Does the model ever see my password?",
		"No. Trased types the login from your vault into the page, then keeps it out of everything the session returns: page text, markdown, addresses and screenshots. A login is typed only on the site it was saved for."
	],
	[
		"What happens when a site asks for a code or an approval?",
		"Your agent hands the browser to a person and waits. You open it inside the chat or from a link, on your phone or your desktop, do the step and press Done. In your own product, your customer opens a guest link with no account to create."
	],
	[
		"Does my agent have to sign in again on every run?",
		"Name a profile and the sign-in is saved when the session closes. The next session with that profile starts signed in."
	],
	[
		"What will it cost me?",
		"Your plan is your bill. You pay for the minutes a browser is open, up to your plan's monthly total. When you reach it, new sessions wait for the next month or an upgrade, and sessions already open carry on."
	],
	[
		"What do I need to install?",
		"Nothing. Trased is one address. Add it to your agent, sign in with Google or an email link, and the browser tools appear."
	],
	[
		"Does it work with Claude on the web, on my phone and in cloud coding sessions?",
		"Yes. Trased connects as a remote MCP server, so it is there wherever your agent runs."
	],
	[
		"Can I keep my Playwright, Puppeteer or Stagehand code?",
		"Yes. Start a session and connect your code to its address with your API key. Your scripts drive the Trased browser."
	],
	[
		"I am building a product. Can my customers take over the browser?",
		"Yes. Ask for a guest link when you start a hand-off. Your customer opens the live browser with no Trased account, inside your app if you choose, and your agent carries on when they press Done."
	]
] as const;

export default function Faq() {
	return (
		<section id="faq" className={WRAP}>
			<Heading eyebrow="Questions" title="What people ask before they start." />
			<div className="border-t border-neutral-800">
				{FAQ.map(([q, a], i) => (
					<details key={q} open={i === 0} className="group border-b border-neutral-800">
						<summary className="flex cursor-pointer list-none items-center justify-between gap-6 py-5 text-[19px] font-medium tracking-[-0.2px] [&::-webkit-details-marker]:hidden">
							{q}
							<span aria-hidden="true" className="mono shrink-0 text-[15px] text-neutral-500 group-open:hidden">
								+
							</span>
							<span aria-hidden="true" className="mono hidden shrink-0 text-[15px] text-neutral-500 group-open:inline">
								-
							</span>
						</summary>
						<p className="m-0 max-w-[760px] pb-6 text-[15.5px] leading-[1.65] text-neutral-400">{a}</p>
					</details>
				))}
			</div>
		</section>
	);
}
