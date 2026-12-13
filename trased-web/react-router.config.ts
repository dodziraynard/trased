import type { Config } from "@react-router/dev/config";

export default {
  ssr: false,
  // Public pages ship as real HTML files so crawlers and link previews get
  // content instead of an empty SPA shell (see nginx/default.conf).
  async prerender() {
    return ["/", "/pricing", "/docs", "/browser-mcp", "/login", "/auth/done", "/dashboard"];
  },
} satisfies Config;
