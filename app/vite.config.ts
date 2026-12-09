import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { resolve } from "node:path";

// Three small entry points: main window, quick switcher, restore prompt.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    rollupOptions: {
      input: {
        main: resolve(import.meta.dirname, "index.html"),
        switcher: resolve(import.meta.dirname, "switcher.html"),
        restore: resolve(import.meta.dirname, "restore.html"),
      },
    },
  },
});
