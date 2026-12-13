import type { MetaFunction } from "react-router";
import { Link } from "react-router";
import { Mail, Section, Updated } from "~/components/legal";
import SitePage, { pageMeta } from "~/components/site-page";

export const meta: MetaFunction = () =>
	pageMeta("/terms", "Terms of Service | Trased", "The terms for using Trased's cloud browsers, API and MCP server.");

export default function Terms() {
	return (
		<SitePage eyebrow="Legal" title="Terms of Service" lead="The terms for using Trased's cloud browsers, API and MCP server.">
			<Updated date="December 13, 2026" />

			<Section title="1. Agreement">
				<p>
					By creating an account or using Trased, you agree to these terms and to our <Link to="/privacy-policy">Privacy Policy</Link>. If
					you use Trased on behalf of a company, you agree to them on its behalf.
				</p>
			</Section>

			<Section title="2. Your Account and Keys">
				<ul>
					<li>You must give accurate information and keep your sign-in and your API keys secure.</li>
					<li>You are responsible for everything done through your account, your keys, and any agent or client you connect with them.</li>
					<li>You must be at least 16 years old to use Trased.</li>
				</ul>
			</Section>

			<Section title="3. Plans and Payment">
				<ul>
					<li>Paid plans are billed monthly in advance through Stripe and renew until you cancel.</li>
					<li>
						Each plan includes the browser time and the number of browsers at once listed on the <Link to="/pricing">pricing page</Link> at
						the time you buy. Browser time is counted for as long as a session is open, and unused time does not carry over.
					</li>
					<li>When a plan's limit is reached, new sessions are refused until the next month starts or you upgrade.</li>
					<li>You can cancel at any time from your dashboard. Your plan stays active until the end of the period you paid for.</li>
					<li>We may change prices with notice. Changes apply from your next billing period.</li>
				</ul>
			</Section>

			<Section title="4. What Your Sessions Do">
				<p>
					A session acts on the web on your behalf. You are responsible for the pages it opens, what it does there, and any credentials you
					or your agent enter. Make sure you have the right to access each site and account you use Trased with, and follow that site's
					terms.
				</p>
				<p>
					Trased accepts cookie banners on the pages a session opens and accepts alert and confirm boxes, so that your agent can continue.
					By using Trased you ask us to do this for you.
				</p>
			</Section>

			<Section title="5. Acceptable Use">
				<p>You may not use Trased to:</p>
				<ul>
					<li>Break the law, or access a system, account or data you are not authorised to access.</li>
					<li>Get around access controls, CAPTCHAs or other measures a site uses to keep automated visitors out.</li>
					<li>Send spam, commit fraud, create accounts in bulk, or impersonate a person or organisation.</li>
					<li>Attack, overload or probe any site or network, including ours.</li>
					<li>Collect personal data in ways that break privacy law.</li>
					<li>Resell access to Trased without our written permission.</li>
				</ul>
			</Section>

			<Section title="6. Your Content">
				<p>
					What a session returns to you is yours to use, subject to the rights of the sites it came from. We do not store page contents
					after a session closes, and we do not use them to train AI models.
				</p>
			</Section>

			<Section title="7. Suspension and Termination">
				<p>
					You can close your account at any time. We may suspend or close accounts that break these terms or put the service, other
					customers or other websites at risk. We will tell you why unless the law prevents us.
				</p>
			</Section>

			<Section title="8. Disclaimers">
				<p>
					Trased is provided "as is". We work to keep it reliable, but we do not promise it will be uninterrupted or error-free, or that
					every website will load or behave the same way in a session as it does for you.
				</p>
			</Section>

			<Section title="9. Limitation of Liability">
				<p>
					To the extent the law allows, Trased is not liable for indirect or consequential losses, such as lost profits or data. Our total
					liability for any claim is limited to the amount you paid us in the 12 months before it arose.
				</p>
			</Section>

			<Section title="10. Changes to These Terms">
				<p>
					We may update these terms. We will post the new version on this page with a revised date and tell you by email about material
					changes. Continuing to use Trased after that means you accept them.
				</p>
			</Section>

			<Section title="11. Contact">
				<p>
					Questions about these terms? Write to <Mail />.
				</p>
			</Section>
		</SitePage>
	);
}
