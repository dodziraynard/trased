import { openapi } from "~/lib/openapi";

// Prerendered to /openapi.json, for API clients, code generators and AI assistants.
export function loader() {
	return Response.json(openapi);
}
