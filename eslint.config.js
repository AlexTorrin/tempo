import tseslint from "typescript-eslint";
import boundaries from "eslint-plugin-boundaries";
const layers = ["app", "pages", "widgets", "features", "entities", "shared"];

export default [
  ...tseslint.configs.recommendedTypeChecked,
  {
    files: ["**/*.{ts,tsx}"],
    languageOptions: { parserOptions: { projectService: true } },
    linterOptions: { noInlineConfig: true },
    rules: {
      complexity: ["error", 12],
      "@typescript-eslint/ban-ts-comment": [
        "error",
        { "ts-expect-error": true },
      ],
    },
  },
  {
    files: ["apps/desktop/src/**/*.{ts,tsx}"],
    plugins: { boundaries },
    settings: {
      "import/resolver": { typescript: { project: "tsconfig.json" } },
      "boundaries/elements": layers.map((type) => ({
        type,
        pattern: `apps/desktop/src/${type}${type === "app" ? "" : "/*"}`,
      })),
    },
    rules: {
      "boundaries/no-unknown-files": "error",
      "boundaries/no-unknown-dependencies": "error",
      "boundaries/dependencies": [
        "error",
        {
          default: "disallow",
          policies: layers.slice(0, -1).map((type, i) => ({
            from: { element: { type } },
            allow: {
              to: {
                element: {
                  types: layers.slice(i + 1),
                  internalPath: "index.ts",
                },
              },
            },
          })),
        },
      ],
    },
  },
  {
    files: ["apps/desktop/src/**/*.{ts,tsx}"],
    ignores: ["apps/desktop/src/shared/ipc/**"],
    rules: {
      "no-restricted-imports": [
        "error",
        { patterns: ["@tauri-apps/*", "**/ipc/generated*"] },
      ],
    },
  },
];
