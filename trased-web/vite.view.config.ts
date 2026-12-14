// Builds the in-chat hand-off view: one HTML document with its script and styles inside it.
// A chat app loads it in a sandboxed frame that may fetch nothing, so nothing is left outside.
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";
import { viteSingleFile } from "vite-plugin-singlefile";

export default defineConfig({
	root: "view",
	plugins: [tailwindcss(), react(), viteSingleFile()],
	build: {
		target: "ES2022",
		outDir: "../build/view",
		emptyOutDir: true
	}
});
