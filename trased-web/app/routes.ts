import { type RouteConfig, route } from "@react-router/dev/routes";

export default [
	route("/", "routes/home.tsx"),
	route("/pricing", "routes/pricing.tsx"),
	route("/docs", "routes/docs.tsx"),
	route("/browser-mcp", "routes/browser-mcp.tsx"),
	route("/login", "routes/login.tsx"),
	route("/auth/done", "routes/auth-done.tsx"),
	route("/dashboard", "routes/dashboard.tsx"),
	route("*", "routes/not-found.tsx")
] satisfies RouteConfig;
