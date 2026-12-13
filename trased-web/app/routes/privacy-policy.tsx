import type { MetaFunction } from "react-router";
import { Mail, Section, Updated } from "~/components/legal";
import SitePage, { pageMeta } from "~/components/site-page";

export const meta: MetaFunction = () =>
	pageMeta(
		"/privacy-policy",
		"Privacy Policy | Trased",
		"What Trased collects, what it keeps from a browser session, and who it shares data with."
	);

export default function PrivacyPolicy() {
	return (
		<SitePage
			eyebrow="Legal"
			title="Privacy Policy"
			lead="What we collect when you use Trased, what we keep from a browser session, and who we share it with."
		>
			<Updated date="December 13, 2026" />

			<Section title="1. Information We Collect">
				<p>When you create an account or use Trased, we collect:</p>
				<ul>
					<li>Account information: your email address, and your name and Google account id if you sign in with Google.</li>
					<li>
						API keys and connections: we store a hash of each key and of each access token an MCP client is given, with its name and when it
						was created.
					</li>
					<li>
						A record of each browser session: the address it was opened on, when it started and ended, and why it ended. This is how we
						count your browser time.
					</li>
					<li>Payment information, handled by Stripe. We keep your Stripe customer and subscription ids, never your card details.</li>
					<li>Usage of this website, such as pages visited and errors, and server logs of API requests.</li>
				</ul>
			</Section>

			<Section title="2. What Happens in a Browser Session">
				<p>
					Each session runs in a new browser. The pages it loads, the cookies it is given, and everything typed into it exist only while the
					session is open. When the session closes, the browser is destroyed with all of it.
				</p>
				<p>
					What a session returns to you (page text, markdown, screenshots and snapshots) is sent to you and not stored by us. Text typed
					into password and one-time-code fields is removed from those results before they leave the browser.
				</p>
				<p>
					The websites a session visits receive what any browser sends them, including the IP address of our servers, and apply their own
					privacy policies.
				</p>
			</Section>

			<Section title="3. How We Use Your Information">
				<p>We use the information we collect to:</p>
				<ul>
					<li>Provide and maintain Trased, and apply your plan's limits.</li>
					<li>Process payments and manage your account.</li>
					<li>Send you sign-in links and service messages.</li>
					<li>Find and fix faults, prevent abuse, and improve the product.</li>
					<li>Comply with legal obligations.</li>
				</ul>
			</Section>

			<Section title="4. Data Sharing">
				<p>We do not sell your personal information. We share data with:</p>
				<ul>
					<li>Stripe, to take payments.</li>
					<li>Google, when you choose to sign in with Google.</li>
					<li>Resend, to deliver sign-in and service emails.</li>
					<li>PostHog, hosted in the EU, for website analytics and error reports.</li>
					<li>Law enforcement, when the law requires it.</li>
				</ul>
			</Section>

			<Section title="5. Data Storage and Security">
				<p>
					Your data is encrypted in transit. API keys and access tokens are stored only as hashes, so a key is shown once when you create
					it. Each browser runs isolated from the others. No method of transmission or storage is completely secure, and we cannot guarantee
					absolute security.
				</p>
			</Section>

			<Section title="6. Cookies">
				<p>
					This website sets no advertising cookies. Signing in keeps a session token in your browser's local storage, and our analytics
					keeps nothing on your device between visits.
				</p>
				<p>
					Inside a browser session, Trased accepts cookie banners on the pages it opens so that your agent can read them. Those cookies
					belong to the session's browser and are destroyed with it.
				</p>
			</Section>

			<Section title="7. Your Rights">
				<p>You have the right to:</p>
				<ul>
					<li>Access, correct or delete your personal data.</li>
					<li>Revoke any API key in your dashboard, which also ends every connection made with it.</li>
					<li>Delete your account, which erases your keys, session records and personal data.</li>
				</ul>
				<p>
					To exercise any of these rights, write to <Mail />.
				</p>
			</Section>

			<Section title="8. Changes to This Policy">
				<p>We may update this policy. We will post the new version on this page with a revised date.</p>
			</Section>

			<Section title="9. Contact">
				<p>
					Questions about this policy? Write to <Mail />.
				</p>
			</Section>
		</SitePage>
	);
}
