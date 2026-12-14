// Puts the built view where the API can carry it, and says which source it was built from.
//
// The API's image is built without Node, so the built document lives in the repository at
// crates/trased-api/assets/handoff-view.html and the API embeds it. After changing the view or the
// screen it shares with the site, run `pnpm run build:view` and commit the result.
// `pnpm run check:view` fails when the committed document is older than its source.
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const web = join(dirname(fileURLToPath(import.meta.url)), "..");
const asset = join(web, "..", "crates", "trased-api", "assets", "handoff-view.html");
const sources = [
	...readdirSync(join(web, "view"))
		.sort()
		.map((f) => join("view", f)),
	join("app", "components", "handoff-screen.tsx"),
	"vite.view.config.ts"
];
const hash = createHash("sha256");
for (const file of sources) hash.update(file).update("\0").update(readFileSync(join(web, file))).update("\0");
const stamp = `<!-- trased hand-off view, built from source ${hash.digest("hex").slice(0, 16)} -->`;

if (process.argv.includes("--check")) {
	const have = readFileSync(asset, "utf8");
	if (!have.includes(stamp)) {
		console.error("The hand-off view in crates/trased-api/assets is older than its source. Run `pnpm run build:view` and commit the result.");
		process.exit(1);
	}
	console.log("The hand-off view is up to date.");
} else {
	const built = readFileSync(join(web, "build", "view", "index.html"), "utf8");
	if (/<script[^>]+src=|<link[^>]+rel="stylesheet"/.test(built)) {
		console.error("The built view still loads a file from outside itself.");
		process.exit(1);
	}
	writeFileSync(asset, `${built.trimEnd()}\n${stamp}\n`);
	console.log(`Wrote ${asset} (${Math.round(built.length / 1024)} KB)`);
}
