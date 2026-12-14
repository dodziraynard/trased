import { defineConfig } from "vite";
export default defineConfig({ build: { target: "ES2022", outDir: "dist", emptyOutDir: true, rollupOptions: { input: ["index.html", "sandbox.html"] } } });
