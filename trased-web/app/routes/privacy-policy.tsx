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
			<Updated date="December 14, 2026" />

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
					<li>
						Saved profiles and saved logins, when you choose to use them. Section 2 says what each holds and how to delete it.
					</li>
					<li>
						A record of each use of a saved login and of each hand-off: which key asked, for which site, when, and how it ended.
					</li>
					<li>Payment information, handled by Stripe. We keep your Stripe customer and subscription ids, never your card details.</li>
					<li>Usage of this website, such as pages visited and errors, and server logs of API requests.</li>
				</ul>
			</Section>

			<Section title="2. What Happens in a Browser Session">
				<p>
					Each session runs in a new browser. The pages it loads and everything typed into it exist only while the session is open. When
					the session closes, the browser is destroyed.
				</p>
				<p>
					If you open a session with a profile name, we keep that browser's cookies and site storage when it closes, so that your next
					session with the same name starts signed in. A session opened without a profile name keeps nothing.
				</p>
				<p>
					Your vault holds the logins you save or that your agent creates with the <code>login</code> tool: the site, the username and the
					password. A saved password is typed into the site it was saved for and is hidden from everything your agent reads. You choose
					which API keys may use each login.
				</p>
				<p>
					Saved profiles and saved logins are encrypted before they are stored, with a key that is separate for each account. We use them
					only to run your own sessions. You can delete any profile or login in your dashboard at any time, which removes it for good.
				</p>
				<p>
					In a hand-off, your agent's browser is shown to you so that you can do a step yourself. The picture is sent to your device while
					the hand-off is open and is not stored. What you type goes to the page and is never shown to your agent. If the session uses a
					profile, the sign-in you complete is saved with that profile.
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
					it. Saved profiles and saved logins are encrypted at rest. Each browser runs isolated from the others. No method of transmission or storage is completely secure, and we cannot guarantee
					absolute security.
				</p>
			</Section>

			<Section title="6. Cookies">
				<p>
					This website sets no advertising cookies. Signing in keeps a session token in your browser's local storage. Once you accept the
					cookie notice, our analytics keeps a visitor id in a cookie and in local storage so that one visit counts as one. Until then it
					keeps nothing on your device. You can see the notice again from "Cookie settings" at the foot of any page.
				</p>
				<p>
					Inside a browser session, Trased accepts cookie banners on the pages it opens so that your agent can read them. Those cookies
					belong to the session's browser. They are destroyed with it unless the session was opened with a profile name, in which case
					they are saved with that profile.
				</p>
			</Section>

			<Section title="7. Your Rights">
				<p>You have the right to:</p>
				<ul>
					<li>Access, correct or delete your personal data.</li>
					<li>Revoke any API key in your dashboard, which also ends every connection made with it.</li>
					<li>Delete any saved profile or saved login in your dashboard.</li>
					<li>Delete your account, which erases your keys, saved profiles, saved logins, session records and personal data.</li>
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
