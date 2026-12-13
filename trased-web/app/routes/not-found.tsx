import type { MetaFunction } from "react-router";
import { Link } from "react-router";

export const meta: MetaFunction = () => [{ title: "Page not found: Trased" }, { name: "robots", content: "noindex" }];

export default function NotFound() {
	return (
		<main className="min-h-screen flex flex-col items-center justify-center bg-black px-6 text-center font-sans text-neutral-100">
			<p className="font-mono text-[11px] uppercase tracking-[0.2em] text-neutral-500">404</p>
			<h1 className="mt-3 text-3xl font-medium tracking-tight">Page not found</h1>
			<Link to="/" className="mt-8 rounded bg-white px-4 py-2 text-sm font-medium text-black hover:opacity-90">
				Back to trased.dev
			</Link>
		</main>
	);
}
