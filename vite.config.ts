/// <reference types="vitest/config" />
import { resolve } from "node:path";
import { defineConfig } from "vite";

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  root: "ui",
  publicDir: "public",
  clearScreen: false,
  server: {
    port: 1421,
    strictPort: true,
    watch: { ignored: ["**/core/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "safari16",
    minify: !process.env.TAURI_ENV_DEBUG,
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
    rollupOptions: {
      // Two entry points: the main window and the menu bar popover (SPEC.md §7.3).
      input: {
        main: resolve(import.meta.dirname, "ui/index.html"),
        menubar: resolve(import.meta.dirname, "ui/menubar.html"),
      },
    },
  },
  test: {
    environment: "happy-dom",
  },
});
