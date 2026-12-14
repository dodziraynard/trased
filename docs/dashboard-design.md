# The signed-in app

How the dashboard, the vault and the admin pages are laid out, and why.
Written 14 December 2026. Branch `dashboard`; awaiting approval of the look before it merges.

## What other products do

- **Vercel** moved its horizontal tabs into a sidebar in February 2026, ordered by the most
  common workflows, with a separate treatment for phones.
  https://vercel.com/changelog/dashboard-navigation-redesign-rollout
- **RevenueCat** made the same move for the same reason: as sections were added, a top bar
  felt scattered, and a vertical menu leaves more room on small screens.
  https://www.revenuecat.com/blog/company/dashboard-navigation-redesign
- **Browserless**, the closest product to Trased, splits its account dashboard into a home
  summary, active browsers, usage against the plan's allowance, API keys, and billing.
  https://docs.browserless.io/overview/dashboard
- **Browserbase** opens on an overview that leads with how to get started.
  https://www.browserbase.com/changelog/new-overview-page
- **Dock** gives the vault and per-agent access a place of their own beside agents and
  approvals. https://trydock.ai/product

The shared pattern: a persistent sidebar with one page per section, an overview that shows
use against the plan and turns into onboarding for a new account, lists with empty states
that say what to do next, and creation behind a button in a small window.

## Structure

One shell (`app/routes/app/shell.tsx`) holds the navigation and reads the account once.
Each section is a route inside it, so moving between them never reloads the page.

| Section | Address | What it holds |
| --- | --- | --- |
| Overview | `/dashboard` | Browser time against the plan, browsers open, the plan. A new account sees three steps to a first session; an account in use sees minutes a day and its latest sessions. |
| API keys | `/dashboard/keys` | Keys with when each was made and last opened a browser. Create in a window; the key is shown once. Revoke takes two presses. |
| Sessions | `/dashboard/sessions` | Sessions a day for 14 days and the latest 100: where, which key, how long, how it ended. |
| Vault | `/vault` | Logins and which agents may use each. Keeps its address because the API hands out links to it. |
| Profiles | `/dashboard/profiles` | Browsers that stay signed in. Delete takes two presses. |
| Plan and billing | `/dashboard/billing` | The plan, this month's use, the three plans, checkout and the billing portal. |
| Account | `/dashboard/account` | Email, member since, sign out. |
| Admin | `/admin`, `/admin/accounts`, `/admin/sessions`, `/admin/system` | Shown only to admins: totals and latest sign-ups, every account with search, the latest sessions across accounts, the browser pool and the security checks. |

On screens under 1024 px the sidebar becomes a bar with the page's name and a Menu button
that opens the same navigation. Windows open from the bottom edge on phones.

A signed-out visitor who opens any of these addresses signs in and lands back on it. Only
addresses under `/dashboard`, `/vault` and `/admin` are remembered; a waiting hand-off link
still comes first.

## API changes

- `GET /api/activity` (new): the account's session count, 14 days of sessions and minutes,
  and its latest 100 sessions with the key that opened each.
- `GET /api/keys`: each key gains `last_used_at`.
- `GET /api/auth/me`: gains `created_at`.

The admin pages read the existing `GET /api/admin/overview` unchanged.

## Libraries added

- `@radix-ui/react-dialog`: the phone menu and the create-key window (focus trap, Escape,
  screen-reader labelling).
- `lucide-react`: icons.

## Not built

- Changing an email address or closing an account from the Account page; it points to
  founders@trased.dev.
- Paging past the latest 100 sessions.
- A per-account page in the admin area.
