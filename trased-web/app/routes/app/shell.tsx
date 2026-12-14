import * as Dialog from "@radix-ui/react-dialog";
import {
	Activity,
	AppWindow,
	ArrowUpRight,
	BookOpen,
	ChartNoAxesColumn,
	CircleUser,
	CreditCard,
	Gauge,
	KeyRound,
	LogOut,
	Menu,
	Server,
	LockKeyhole,
	Users,
	X,
	type LucideIcon
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { MetaFunction } from "react-router";
import { NavLink, Outlet, useLocation, useNavigate, useOutletContext } from "react-router";
import { Loading, Meter, Problem, hours } from "~/components/app/ui";
import { ApiError, call, pendingPlan, session, setReturn, setSession, type Account } from "~/lib/api";
import { capture } from "~/lib/posthog.client";

export const meta: MetaFunction = () => [{ title: "Trased" }, { name: "robots", content: "noindex" }];

/** What every page of the app gets from the shell around it. */
export type App = {
	account: Account;
	/** Reads the account again, after something that changes the plan or the usage. */
	reload: () => Promise<Account>;
	/** Says what went wrong. A signed-out answer sends the visitor to sign in and back. */
	fail: (err: unknown) => string | null;
	checkout: (plan: string) => Promise<void>;
	/** The plan whose checkout is opening, if one is. */
	paying: string | null;
};
export const useApp = () => useOutletContext<App>();

type Item = { to: string; label: string; icon: LucideIcon; end?: boolean };
const WORK: Item[] = [
	{ to: "/dashboard", label: "Overview", icon: Gauge, end: true },
	{ to: "/dashboard/keys", label: "API keys", icon: KeyRound },
	{ to: "/dashboard/sessions", label: "Sessions", icon: Activity },
	{ to: "/vault", label: "Vault", icon: LockKeyhole },
	{ to: "/dashboard/profiles", label: "Profiles", icon: AppWindow }
];
const ACCOUNT: Item[] = [
	{ to: "/dashboard/billing", label: "Plan and billing", icon: CreditCard },
	{ to: "/dashboard/account", label: "Account", icon: CircleUser }
];
const ADMIN: Item[] = [
	{ to: "/admin", label: "Overview", icon: ChartNoAxesColumn, end: true },
	{ to: "/admin/accounts", label: "Accounts", icon: Users },
	{ to: "/admin/sessions", label: "Sessions", icon: Activity },
	{ to: "/admin/system", label: "System", icon: Server }
];

function Group({ label, items, onGo }: { label?: string; items: Item[]; onGo?: () => void }) {
	return (
		<div>
			{label && <div className="px-3 pb-1.5 text-xs font-medium text-neutral-500">{label}</div>}
			<ul className="grid gap-0.5">
				{items.map(({ to, label, icon: Icon, end }) => (
					<li key={to}>
						<NavLink
							to={to}
							end={end}
							onClick={onGo}
							className={({ isActive }) =>
								`flex h-9 items-center gap-2.5 rounded-md px-3 text-sm ${
									isActive ? "bg-neutral-900 font-medium text-white" : "text-neutral-400 hover:bg-neutral-950 hover:text-white"
								}`
							}
						>
							<Icon size={16} strokeWidth={1.75} aria-hidden="true" />
							{label}
						</NavLink>
					</li>
				))}
			</ul>
		</div>
	);
}

function Nav({ account, onGo, signOut }: { account: Account; onGo?: () => void; signOut: () => void }) {
	const { usage } = account;
	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<nav aria-label="App" className="grid flex-1 content-start gap-6 overflow-y-auto px-3 py-4">
				<Group items={WORK} onGo={onGo} />
				<Group label="Account" items={ACCOUNT} onGo={onGo} />
				{account.is_admin && <Group label="Admin" items={ADMIN} onGo={onGo} />}
			</nav>
			<div className="border-t border-neutral-900 p-3">
				<NavLink to="/dashboard/billing" onClick={onGo} className="block rounded-md px-3 py-2.5 hover:bg-neutral-950" aria-label="Browser time this month">
					<div className="flex items-baseline justify-between text-xs">
						<span className="text-neutral-400">{account.plan.name} plan</span>
						<span className="tabular-nums text-neutral-500">
							{usage.minutes_used} of {hours(usage.minutes_included)}
						</span>
					</div>
					<div className="mt-2">
						<Meter value={(usage.minutes_used / usage.minutes_included) * 100} label="Browser time used this month" />
					</div>
				</NavLink>
				<a href="/docs" className="mt-1 flex h-9 items-center gap-2.5 rounded-md px-3 text-sm text-neutral-400 hover:bg-neutral-950 hover:text-white">
					<BookOpen size={16} strokeWidth={1.75} aria-hidden="true" />
					Docs
					<ArrowUpRight size={14} className="ml-auto text-neutral-600" aria-hidden="true" />
				</a>
				<div className="mt-1 flex items-center gap-2 pl-3">
					<span className="min-w-0 flex-1 truncate text-[13px] text-neutral-400" title={account.email}>
						{account.email}
					</span>
					<button
						type="button"
						onClick={signOut}
						className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-md px-2.5 text-[13px] text-neutral-300 hover:bg-neutral-950 hover:text-white"
					>
						<LogOut size={14} aria-hidden="true" />
						Sign out
					</button>
				</div>
			</div>
		</div>
	);
}

const Logo = () => (
	<a href="/" aria-label="Trased home" className="text-lg font-semibold tracking-tight text-white">
		trased
	</a>
);

export default function Shell() {
	const navigate = useNavigate();
	const location = useLocation();
	const [account, setAccount] = useState<Account | null>(null);
	const [problem, setProblem] = useState<string | null>(null);
	const [menu, setMenu] = useState(false);
	const [paying, setPaying] = useState<string | null>(null);

	const toSignIn = useCallback(() => {
		setSession(null);
		setReturn(window.location.pathname + window.location.search);
		navigate("/login", { replace: true });
	}, [navigate]);

	const fail = useCallback(
		(err: unknown) => {
			if (err instanceof ApiError && err.status === 401) {
				toSignIn();
				return null;
			}
			return err instanceof ApiError ? err.message : "That did not go through. Try again in a moment.";
		},
		[toSignIn]
	);

	const reload = useCallback(async () => {
		const a = await call<Account>("GET", "/api/auth/me");
		setAccount(a);
		return a;
	}, []);

	const checkout = useCallback(
		async (plan: string) => {
			setPaying(plan);
			setProblem(null);
			try {
				capture("checkout_started", { plan });
				const { url } = await call<{ url: string }>("POST", "/api/billing/create-checkout-session", { plan });
				window.location.href = url;
			} catch (err) {
				setProblem(fail(err));
				setPaying(null);
			}
		},
		[fail]
	);

	useEffect(() => {
		if (!session()) {
			toSignIn();
			return;
		}
		reload()
			.then((a) => {
				// Someone who chose a paid plan on the pricing table goes straight to paying for it.
				const wanted = pendingPlan(true);
				if (wanted && a.billing.available && a.plan.id === "free") checkout(wanted);
			})
			.catch((err) => setProblem(fail(err)));
	}, []);

	const signOut = async () => {
		await call("POST", "/api/auth/logout").catch(() => {});
		setSession(null);
		navigate("/", { replace: true });
	};

	if (!account) {
		return (
			<main className="flex min-h-screen items-center justify-center bg-black px-6 font-sans text-neutral-400" role="status">
				{problem ?? "Loading…"}
			</main>
		);
	}

	const here = [...WORK, ...ACCOUNT].find((i) => (i.end ? location.pathname === i.to : location.pathname.startsWith(i.to)));
	const title = location.pathname.startsWith("/admin") ? "Admin" : (here?.label ?? "Trased");

	return (
		<div className="min-h-screen bg-black font-sans text-white">
			{/* Wide screens: the navigation stays beside the page. */}
			<aside className="fixed inset-y-0 left-0 z-20 hidden w-60 flex-col border-r border-neutral-900 bg-black lg:flex">
				<div className="flex h-14 shrink-0 items-center border-b border-neutral-900 px-6">
					<Logo />
				</div>
				<Nav account={account} signOut={signOut} />
			</aside>

			{/* Phones: a bar with the page's name, and the same navigation behind a button. */}
			<header className="sticky top-0 z-20 flex h-14 items-center justify-between border-b border-neutral-900 bg-black/90 px-4 backdrop-blur lg:hidden">
				<span className="flex items-center gap-3">
					<Logo />
					<span className="text-sm text-neutral-500">{title}</span>
				</span>
				<Dialog.Root open={menu} onOpenChange={setMenu}>
					<Dialog.Trigger className="-mr-1.5 inline-flex h-10 items-center gap-2 rounded-md px-2.5 text-sm text-white hover:bg-neutral-900" aria-label="Open the menu">
						<Menu size={18} aria-hidden="true" />
						Menu
					</Dialog.Trigger>
					<Dialog.Portal>
						<Dialog.Overlay className="fixed inset-0 z-40 bg-black/70 lg:hidden" />
						<Dialog.Content
							aria-describedby={undefined}
							className="fixed inset-y-0 right-0 z-50 flex w-[min(20rem,88vw)] flex-col border-l border-neutral-800 bg-black font-sans text-white focus:outline-none lg:hidden"
						>
							<div className="flex h-14 shrink-0 items-center justify-between border-b border-neutral-900 pl-6 pr-3">
								<Dialog.Title className="app-h text-sm font-medium">Menu</Dialog.Title>
								<Dialog.Close className="rounded-md p-2 text-neutral-400 hover:bg-neutral-900 hover:text-white" aria-label="Close the menu">
									<X size={18} aria-hidden="true" />
								</Dialog.Close>
							</div>
							<Nav account={account} signOut={signOut} onGo={() => setMenu(false)} />
						</Dialog.Content>
					</Dialog.Portal>
				</Dialog.Root>
			</header>

			<main className="lg:pl-60">
				<div className="mx-auto max-w-[1080px] px-4 py-8 sm:px-8 sm:py-10">
					{problem && (
						<div className="mb-6">
							<Problem>{problem}</Problem>
						</div>
					)}
					<Outlet context={{ account, reload, fail, checkout, paying } satisfies App} />
				</div>
			</main>
		</div>
	);
}

/** A page's own data: read when the page opens, and again on `reload`. */
export function useLoad<T>(read: () => Promise<T>) {
	const { fail } = useApp();
	const [data, setData] = useState<T | null>(null);
	const [problem, setProblem] = useState<string | null>(null);
	const reload = useCallback(async () => {
		try {
			const d = await read();
			setData(d);
			setProblem(null);
			return d;
		} catch (err) {
			setProblem(fail(err));
			return null;
		}
	}, []);
	useEffect(() => {
		reload();
	}, []);
	return { data, setData, problem, setProblem, reload };
}

export function Waiting({ problem }: { problem: string | null }) {
	return problem ? <Problem>{problem}</Problem> : <Loading />;
}
