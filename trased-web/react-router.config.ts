import type { Config } from "@react-router/dev/config";
import { landingPages } from "./app/lib/landing-pages";

export default {
  ssr: false,
  // Public pages ship as real HTML files so crawlers and link previews get
  // content instead of an empty SPA shell (see nginx/default.conf).
  async prerender() {
    return [
      "/", "/pricing", "/browser-mcp", "/changelog", "/changelog.xml", "/privacy-policy", "/terms", "/login", "/auth/done", "/dashboard", "/vault", "/admin",
      // Every page of the signed-in app, so a link straight to one answers 200.
      "/dashboard/keys", "/dashboard/sessions", "/dashboard/profiles", "/dashboard/billing", "/dashboard/account",
      "/admin/accounts", "/admin/sessions", "/admin/system",
      // The docs are pages rendered whole by their own route: nginx serves each one's index.html.
      ...landingPages.map((p) => p.path),
      "/docs/api/index.html", "/docs/mcp/index.html", "/docs/api/scalar.js", "/openapi.json",
    ];
  },
} satisfies Config;
