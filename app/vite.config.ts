import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Tauri serves the built files; in development it loads this dev server.
export default defineConfig({
  plugins: [svelte()],
  // builds "Sono Offline" instead (src/lib/standalone.ts)
  define: { __SONO_OFFLINE__: JSON.stringify(process.env.TAURI_SONO_OFFLINE === "1") },
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  build: { target: ["es2021", "chrome100", "safari15"], outDir: "dist", emptyOutDir: true },
  test: { environment: "node", include: ["src/**/*.test.ts"] },
});
