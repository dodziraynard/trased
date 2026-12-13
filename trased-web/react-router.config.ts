import type { Config } from "@react-router/dev/config";

export default {
  ssr: false,
  // Public pages ship as real HTML files so crawlers and link previews get
  // content instead of an empty SPA shell (see nginx/default.conf).
  async prerender() {
    return [
      "/", "/pricing", "/browser-mcp", "/privacy-policy", "/terms", "/login", "/auth/done", "/dashboard", "/admin",
      // The docs are pages rendered whole by their own route: nginx serves each one's index.html.
      "/docs/api/index.html", "/docs/mcp/index.html", "/docs/api/scalar.js", "/openapi.json",
    ];
  },
} satisfies Config;
