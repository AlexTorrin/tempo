import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./apps/desktop/tests",
  testMatch: "**/*.spec.ts",
  use: { baseURL: "http://127.0.0.1:1421" },
  webServer: {
    command: "pnpm exec vite preview --host 127.0.0.1 --port 1421 --strictPort",
    url: "http://127.0.0.1:1421",
  },
});
