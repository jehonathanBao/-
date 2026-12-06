import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";
import { fileURLToPath } from "node:url";

export default defineConfig({
  cacheDir: "node_modules/.vitest",
  plugins: [react()],
  test: {
    alias: {
      "@luxalgo/vela/workspace": fileURLToPath(new URL("./vela-chart/vendor/vela-0.8.4/src/workspace/index.ts", import.meta.url)),
      "@luxalgo/vela-pinets": fileURLToPath(new URL("./src/tests/fixtures/velaPineUnavailable.js", import.meta.url)),
    },
    environment: "jsdom",
    setupFiles: ["src/tests/networkBoundarySetup.js"],
    maxWorkers: 2,
  },
});
