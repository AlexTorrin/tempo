import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import tailwind from "@tailwindcss/vite";
import { readFileSync } from "node:fs";
import type { Plugin } from "vite";

function chessgroundNotices(): Plugin {
  const root = new URL("./node_modules/chessground/", import.meta.url);
  const manifest = JSON.parse(
    readFileSync(new URL("package.json", root), "utf8"),
  ) as {
    version: string;
    license: string;
  };
  if (manifest.version !== "9.2.1" || manifest.license !== "GPL-3.0-or-later")
    throw new Error(
      "Chessground requires a new owner license review (ADR 0009).",
    );
  return {
    name: "chessground-notices",
    generateBundle() {
      this.emitFile({
        type: "asset",
        fileName: "third-party/chessground-LICENSE.txt",
        source: readFileSync(new URL("LICENSE", root), "utf8"),
      });
      this.emitFile({
        type: "asset",
        fileName: "third-party/chessground-NOTICE.txt",
        source:
          "Chessground 9.2.1\nThibault Duplessis and contributors\nhttps://github.com/lichess-org/chessground\nGPL-3.0-or-later. See chessground-LICENSE.txt.\nCombined-work corresponding source must be provided on compatible terms before release.\n",
      });
    },
  };
}

export default defineConfig({
  root: "apps/desktop",
  resolve: { tsconfigPaths: true },
  plugins: [react(), tailwind(), chessgroundNotices()],
  server: { host: "127.0.0.1", port: 1420, strictPort: true },
  test: {
    environment: "jsdom",
    include: ["tests/**/*.test.tsx", "tests/**/*.test.ts"],
  },
});
