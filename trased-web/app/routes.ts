import { type RouteConfig, layout, route } from "@react-router/dev/routes";
import { landingPages } from "./lib/landing-pages";

export default [
	route("/", "routes/home.tsx"),
	route("/pricing", "routes/pricing.tsx"),
	route("/browser-mcp", "routes/browser-mcp.tsx"),
	// The docs are whole pages of their own (routes/docs-page.ts); a link inside the app reloads onto them.
	route("/docs", "routes/docs-reload.tsx", { id: "reload/docs" }),
	...["/docs/api", "/docs/mcp"].flatMap((path) => [
		route(path, "routes/docs-reload.tsx", { id: `reload${path}` }),
		route(`${path}/index.html`, "routes/docs-page.ts", { id: `docs-page${path}` })
	]),
	route("/docs/api/scalar.js", "routes/docs-page.ts", { id: "docs-script" }),
	route("/openapi.json", "routes/openapi-json.ts"),
	route("/changelog", "routes/changelog.tsx"),
	route("/changelog.xml", "routes/changelog-xml.ts"),
	...landingPages.map((p) => route(p.path, "routes/landing.tsx", { id: `landing${p.path}` })),
	route("/privacy-policy", "routes/privacy-policy.tsx"),
	route("/terms", "routes/terms.tsx"),
	route("/login", "routes/login.tsx"),
	route("/auth/done", "routes/auth-done.tsx"),
	// The signed-in app: one shell with the navigation, and a page for each section inside it.
	layout("routes/app/shell.tsx", [
		route("/dashboard", "routes/app/overview.tsx"),
		route("/dashboard/keys", "routes/app/keys.tsx"),
		route("/dashboard/sessions", "routes/app/sessions.tsx"),
		route("/dashboard/profiles", "routes/app/profiles.tsx"),
		route("/dashboard/billing", "routes/app/billing.tsx"),
		route("/dashboard/account", "routes/app/account.tsx"),
		// The API hands out links to /vault, so it keeps its address.
		route("/vault", "routes/app/vault.tsx"),
		layout("routes/app/admin.tsx", [
			route("/admin", "routes/app/admin-overview.tsx"),
			route("/admin/accounts", "routes/app/admin-accounts.tsx"),
			route("/admin/sessions", "routes/app/admin-sessions.tsx"),
			route("/admin/sessions/:id", "routes/app/admin-session.tsx"),
			route("/admin/system", "routes/app/admin-system.tsx")
		])
	]),
	route("/handoff/:token", "routes/handoff.tsx"),
	route("*", "routes/not-found.tsx")
] satisfies RouteConfig;
