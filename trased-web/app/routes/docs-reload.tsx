import { useEffect } from "react";

// The docs are pages of their own (routes/docs-page.ts), served for /docs/api and /docs/mcp
// on a full load. A link followed inside the app lands here instead, so load the page in full.
// /docs itself is the API reference.
export default function DocsReload() {
	useEffect(() => {
		const path = window.location.pathname.replace(/\/$/, "");
		const page = path === "/docs" ? "/docs/api" : path;
		window.location.replace(import.meta.env.DEV ? `${page}/index.html` : page);
	}, []);
	return null;
}
