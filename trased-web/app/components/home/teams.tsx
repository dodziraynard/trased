import { useState, type ReactNode } from "react";
import { CUSTOM } from "~/lib/plans";
import { B, CopyButton, Heading, Panel, Tabs, WRAP } from "./ui";

const API = "https://api.trased.dev";

const GUEST = `curl -X POST ${API}/v1/sessions/$SESSION/handoff \\
  -H "Authorization: Bearer $TRASED_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{
    "for": "guest",
    "reason": "Sign in to your supplier portal",
    "embed_origins": ["https://app.yourco.com"]
  }'`;

const CODE = {
	Playwright: `import { chromium } from "playwright";

const headers = { Authorization: \`Bearer \${process.env.TRASED_KEY}\` };

// 1. Start a session. The profile keeps this customer signed in.
const session = await fetch("${API}/v1/sessions", {
  method: "POST",
  headers: { ...headers, "Content-Type": "application/json" },
  body: JSON.stringify({ url: "https://app.acme.com", profile: "customer-42" })
}).then((r) => r.json());

// 2. Connect the code you already have.
const browser = await chromium.connectOverCDP(session.cdp_url, { headers });
const page = browser.contexts()[0].pages()[0];

await page.getByRole("button", { name: "Export CSV" }).click();`,
	Puppeteer: `import puppeteer from "puppeteer-core";

const headers = { Authorization: \`Bearer \${process.env.TRASED_KEY}\` };

// 1. Start a session. The profile keeps this customer signed in.
const session = await fetch("${API}/v1/sessions", {
  method: "POST",
  headers: { ...headers, "Content-Type": "application/json" },
  body: JSON.stringify({ url: "https://app.acme.com", profile: "customer-42" })
}).then((r) => r.json());

// 2. Connect the code you already have.
const browser = await puppeteer.connect({ browserWSEndpoint: session.cdp_url, headers });
const [page] = await browser.pages();

await page.click("button#export");`,
	Python: `import os, requests
from playwright.sync_api import sync_playwright

headers = {"Authorization": f"Bearer {os.environ['TRASED_KEY']}"}

# 1. Start a session. The profile keeps this customer signed in.
session = requests.post(
    "${API}/v1/sessions",
    headers=headers,
    json={"url": "https://app.acme.com", "profile": "customer-42"},
).json()

# 2. Connect the code you already have.
with sync_playwright() as p:
    browser = p.chromium.connect_over_cdp(session["cdp_url"], headers=headers)
    page = browser.contexts[0].pages[0]
    page.get_by_role("button", name="Export CSV").click()`
} as const;
type Lang = keyof typeof CODE;

function Points({ items }: { items: ReactNode[] }) {
	return (
		<ul className="mt-6 mb-0 grid list-none gap-3 p-0 text-[15px] leading-[1.5] text-neutral-300">
			{items.map((it, i) => (
				<li key={i} className="flex gap-3">
					<span aria-hidden="true" className="mt-[9px] h-px w-3 shrink-0 bg-neutral-500" />
					<span>{it}</span>
				</li>
			))}
		</ul>
	);
}

const FACTS = [
	["REST API", "Open a session, read the page, act on it, close it. One call reads any page as markdown or a screenshot."],
	["A profile per customer", "Name a profile for each customer. Their sign-ins stay theirs, run after run."],
	["Vault access per key", "Give each agent its own key and choose which saved logins it may use."],
	["Sessions keep their page", "An open session keeps its page, its cookies and what was typed through Trased's updates."]
] as const;

export default function Teams() {
	const [lang, setLang] = useState<Lang>("Playwright");
	return (
		<section id="teams" className={WRAP}>
			<Heading
				eyebrow="For product teams"
				title="Building a product? Put a browser behind it."
				lead="Your users' agents need to sign in to sites that have no API. Trased gives your product the browser, the sign-in step for your customer, and a home for the code you already run."
			/>

			<div className="grid gap-x-16 gap-y-8 border-t border-neutral-800 py-12 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
				<div className="max-w-[460px]">
					<div className="mono mb-2.5 text-[11.5px] tracking-[0.06em] text-neutral-500">Guest hand-off</div>
					<h3 className="m-0 text-[28px] leading-[1.18] font-medium tracking-[-0.6px]">Your customer signs in, inside your app.</h3>
					<p className="mt-4 mb-0 text-[15px] leading-[1.6] text-neutral-400">
						When a site asks for a password, a code or an approval, ask Trased for a guest link. Your customer opens the agent's live browser, does the step, and
						presses Done. Your agent carries on from the same page.
					</p>
					<Points
						items={[
							"Your customer opens it on a phone or a desktop, with no Trased account.",
							"Show it inside your own app, on the sites you name when you create the link.",
							"Your page is told when the link is opened and when the step is done.",
							"What your customer types goes to the site. Your agent never reads it.",
							"The link belongs to the first browser that opens it. It waits 15 minutes to be opened, and ends on Done."
						]}
					/>
				</div>
				<div className="min-w-0">
					<Panel label="Ask for a guest link" right={<CopyButton text={GUEST} />} code>
						<span className="text-neutral-200">{GUEST}</span>
					</Panel>
					<div className="mt-3">
						<Panel label="What comes back">
							{"{ "}
							<B>"url"</B>
							{': "https://api.trased.dev/handoff/g/…", '}
							<B>"status"</B>
							{': "waiting" }'}
						</Panel>
					</div>
					<p className="mt-3 mb-0 text-[14px] leading-[1.55] text-neutral-400">
						Send the link to your customer or show it in your app. The status turns to done the moment they finish.
					</p>
				</div>
			</div>

			<div className="grid gap-x-16 gap-y-8 border-t border-neutral-800 py-12 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
				<div className="max-w-[460px]">
					<div className="mono mb-2.5 text-[11.5px] tracking-[0.06em] text-neutral-500">Direct connection</div>
					<h3 className="m-0 text-[28px] leading-[1.18] font-medium tracking-[-0.6px]">Bring the code you already have.</h3>
					<p className="mt-4 mb-0 text-[15px] leading-[1.6] text-neutral-400">
						Start a session, then connect Playwright, Puppeteer or Stagehand to its address with your API key. The scripts you run today drive a Trased browser.
					</p>
					<Points
						items={[
							"Profiles, plans and metering work the same as on every session.",
							"Your own code signs in on these sessions, and the profile keeps the sign-in.",
							"After a Trased update, reconnect to the same address and continue on the same page."
						]}
					/>
				</div>
				<div className="min-w-0">
					<Tabs label="Library" options={Object.keys(CODE) as Lang[]} value={lang} onChange={setLang} />
					<div className="mt-3">
						<Panel label={lang === "Python" ? "Playwright for Python" : lang} right={<CopyButton text={CODE[lang]} />} code>
							<span className="text-neutral-200">{CODE[lang]}</span>
						</Panel>
					</div>
				</div>
			</div>

			<dl className="m-0 grid gap-px border border-neutral-800 bg-neutral-800 sm:grid-cols-2 xl:grid-cols-4">
				{FACTS.map(([title, body]) => (
					<div key={title} className="bg-black p-6">
						<dt className="text-[17px] font-medium">{title}</dt>
						<dd className="m-0 mt-2 text-[14.5px] leading-[1.55] text-neutral-400">{body}</dd>
					</div>
				))}
			</dl>

			<div className="mt-8 flex flex-wrap items-center gap-x-6 gap-y-3">
				<a href={CUSTOM.href} className="inline-flex h-11 items-center rounded bg-white px-4 text-sm font-medium text-black hover:opacity-90">
					Talk to us
				</a>
				<a href="/docs/api" className="py-1.5 text-[15px] underline underline-offset-4">
					Read the API docs
				</a>
				<span className="text-[14px] text-neutral-500">Custom plans size the browsers and hours to your product.</span>
			</div>
		</section>
	);
}
