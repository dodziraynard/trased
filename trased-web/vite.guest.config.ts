// Builds the page a guest hand-off link opens: one HTML document with its script and styles inside it.
// The API serves it, with a policy written for each link, so nothing is left outside the document.
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";
import { viteSingleFile } from "vite-plugin-singlefile";

export default defineConfig({
	root: "guest",
	plugins: [tailwindcss(), react(), viteSingleFile()],
	build: {
		target: "ES2022",
		outDir: "../build/guest",
		emptyOutDir: true
	}
});
