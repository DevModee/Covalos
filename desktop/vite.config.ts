import { defineConfig } from "vite";

export default defineConfig({
	base: "./",
	build: {
		target: "chrome120",
		assetsInlineLimit: 0,
		chunkSizeWarningLimit: 900,
	},
	worker: { format: "es" },
});
