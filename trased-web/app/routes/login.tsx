import { useEffect, useState, type FormEvent } from "react";
import type { MetaFunction } from "react-router";
import { Link, useNavigate, useSearchParams } from "react-router";
import { API, ApiError, sendSignInLink, session, setPendingPlan, takeReturn } from "~/lib/api";
import { capture } from "~/lib/posthog.client";

export const meta: MetaFunction = () => [{ title: "Sign in: Trased" }, { name: "robots", content: "noindex" }];

const PROBLEMS: Record<string, string> = {
	link: "That sign-in link has been used or has expired. Ask for a new one.",
	google: "Google sign-in didn't finish. Try again.",
	unverified: "Verify your email address with Google, then try again.",
	disposable: "Use a permanent email address. Temporary mailboxes can't be used to sign in."
};

export default function Login() {
	const [params] = useSearchParams();
	const navigate = useNavigate();
	const [email, setEmail] = useState("");
	const [sent, setSent] = useState(false);
	const [busy, setBusy] = useState(false);
	const [google, setGoogle] = useState(false);
	const [problem, setProblem] = useState<string | null>(PROBLEMS[params.get("error") ?? ""] ?? null);

	useEffect(() => {
		setPendingPlan(params.get("plan"));
		if (session()) {
			navigate(takeReturn(), { replace: true });
			return;
		}
		fetch(`${API}/api/auth/providers`)
			.then((r) => r.json())
			.then((p) => setGoogle(Boolean(p.google)))
			.catch(() => {});
	}, []);

	const submit = async (e: FormEvent) => {
		e.preventDefault();
		if (busy) return;
		setBusy(true);
		setProblem(null);
		try {
			await sendSignInLink(email.trim());
			setSent(true);
			capture("signup_started", { via: "email", from: "login" });
		} catch (err) {
			setProblem(err instanceof ApiError ? err.message : "That did not go through. Try again in a moment.");
		} finally {
			setBusy(false);
		}
	};

	return (
		<main className="flex min-h-screen items-center justify-center bg-black px-6 py-16 font-sans text-white">
			<div className="w-full max-w-[400px]">
				<a href="/" aria-label="Trased home" className="text-xl font-semibold tracking-tight">
					trased
				</a>
				<h1 className="mt-10 text-[28px] font-medium leading-tight tracking-tight">Sign in or create your account</h1>
				<p className="mt-3 text-neutral-400">100 browser minutes free every month. No card needed.</p>

				{sent ? (
					<p className="mt-8 rounded border border-neutral-800 bg-neutral-950 p-4" role="status">
						Check your inbox. We sent a sign-in link to <span className="font-medium">{email.trim()}</span>. It works once and for 15
						minutes.
					</p>
				) : (
					<>
						{google && (
							<>
								<a
									href={`${API}/api/auth/google`}
									onClick={() => capture("signup_started", { via: "google", from: "login" })}
									className="mt-8 flex h-12 items-center justify-center gap-3 rounded bg-white text-[15px] font-medium text-black hover:opacity-90"
								>
									<svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
										<path
											fill="#4285F4"
											d="M17.64 9.2c0-.64-.06-1.25-.16-1.84H9v3.48h4.84a4.14 4.14 0 0 1-1.8 2.72v2.26h2.92c1.7-1.57 2.68-3.88 2.68-6.62z"
										/>
										<path
											fill="#34A853"
											d="M9 18c2.43 0 4.47-.8 5.96-2.18l-2.92-2.26c-.8.54-1.84.86-3.04.86-2.34 0-4.32-1.58-5.03-3.7H.96v2.33A9 9 0 0 0 9 18z"
										/>
										<path fill="#FBBC05" d="M3.97 10.72a5.4 5.4 0 0 1 0-3.44V4.95H.96a9 9 0 0 0 0 8.1l3.01-2.33z" />
										<path
											fill="#EA4335"
											d="M9 3.58c1.32 0 2.5.45 3.44 1.35l2.58-2.59A9 9 0 0 0 .96 4.95l3.01 2.33C4.68 5.16 6.66 3.58 9 3.58z"
										/>
									</svg>
									Continue with Google
								</a>
								<div className="my-6 flex items-center gap-4 text-xs uppercase tracking-widest text-neutral-600">
									<span className="h-px flex-1 bg-neutral-800" />
									or
									<span className="h-px flex-1 bg-neutral-800" />
								</div>
							</>
						)}
						<form onSubmit={submit} className={google ? "" : "mt-8"} noValidate>
							<label htmlFor="email" className="mb-2 block text-[13px] text-neutral-400">
								Work email
							</label>
							<input
								id="email"
								type="email"
								required
								autoComplete="email"
								autoFocus
								value={email}
								onChange={(e) => setEmail(e.target.value)}
								placeholder="you@company.com"
								className="h-12 w-full rounded border border-neutral-700 bg-neutral-950 px-3.5 text-[15px] text-white placeholder:text-neutral-600 focus:border-white focus:outline-none"
							/>
							<button
								type="submit"
								disabled={busy}
								className={`mt-3 h-12 w-full rounded text-[15px] font-medium hover:opacity-90 disabled:opacity-60 ${google ? "bg-neutral-900 text-white" : "bg-white text-black"}`}
							>
								{busy ? "Sending…" : "Email me a sign-in link"}
							</button>
						</form>
					</>
				)}
				<p className="mt-6 text-[13px] leading-relaxed text-neutral-500">
					By continuing you agree to the{" "}
					<a href="/terms" className="text-neutral-300 underline">
						Terms
					</a>{" "}
					and{" "}
					<a href="/privacy-policy" className="text-neutral-300 underline">
						Privacy Policy
					</a>
					.
				</p>
				{problem && (
					<p className="mt-4 text-sm text-red-300" role="alert">
						{problem}
					</p>
				)}
			</div>
		</main>
	);
}
