// Puts the built hand-off documents where the API can carry them, and says which source each was built from.
//
// The API's image is built without Node, so the built documents live in the repository at
// crates/trased-api/assets/handoff-view.html and handoff-guest.html and the API embeds them. After changing the view or the
// screen it shares with the site, run `pnpm run build:view` and commit the result.
// `pnpm run check:view` fails when a committed document is older than its source.
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const web = join(dirname(fileURLToPath(import.meta.url)), "..");
const assets = join(web, "..", "crates", "trased-api", "assets");
// Each document the API carries: where it is built, where it goes, and the source it is made from.
const documents = [
	{ name: "hand-off view", folder: "view", built: join("build", "view", "index.html"), asset: join(assets, "handoff-view.html") },
	{ name: "guest hand-off page", folder: "guest", built: join("build", "guest", "index.html"), asset: join(assets, "handoff-guest.html") }
];
const check = process.argv.includes("--check");
let stale = false;

for (const doc of documents) {
	const sources = [
		...readdirSync(join(web, doc.folder))
			.sort()
			.map((f) => join(doc.folder, f)),
		join("app", "components", "handoff-screen.tsx"),
		`vite.${doc.folder}.config.ts`
	];
	const hash = createHash("sha256");
	for (const file of sources) hash.update(file).update("\0").update(readFileSync(join(web, file))).update("\0");
	const stamp = `<!-- trased ${doc.name}, built from source ${hash.digest("hex").slice(0, 16)} -->`;

	if (check) {
		if (!readFileSync(doc.asset, "utf8").includes(stamp)) {
			console.error(`The ${doc.name} in crates/trased-api/assets is older than its source. Run \`pnpm run build:view\` and commit the result.`);
			stale = true;
		} else console.log(`The ${doc.name} is up to date.`);
	} else {
		const built = readFileSync(join(web, doc.built), "utf8");
		if (/<script[^>]+src=|<link[^>]+rel="stylesheet"/.test(built)) {
			console.error(`The built ${doc.name} still loads a file from outside itself.`);
			process.exit(1);
		}
		writeFileSync(doc.asset, `${built.trimEnd()}\n${stamp}\n`);
		console.log(`Wrote ${doc.asset} (${Math.round(built.length / 1024)} KB)`);
	}
}
if (stale) process.exit(1);
