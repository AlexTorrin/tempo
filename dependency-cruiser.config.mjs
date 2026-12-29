const root = "^apps/desktop/src/";
const layers = ["app", "pages", "widgets", "features", "entities", "shared"];
export default {
  forbidden: [
    { name: "no-cycles", severity: "error", from: {}, to: { circular: true } },
    {
      name: "resolved",
      severity: "error",
      from: {},
      to: { couldNotResolve: true },
    },
    {
      name: "ipc-only",
      severity: "error",
      from: { pathNot: root + "shared/ipc/" },
      to: { path: "(@tauri-apps/|/ipc/generated\\.)" },
    },
    ...layers.slice(1).map((layer, i) => ({
      name: `${layer}-direction`,
      severity: "error",
      from: { path: root + layer + "/" },
      to: { path: root + "(" + layers.slice(0, i + 1).join("|") + ")/" },
    })),
  ],
  options: {
    tsConfig: { fileName: "tsconfig.json" },
    tsPreCompilationDeps: true,
    doNotFollow: { path: "node_modules" },
  },
};
