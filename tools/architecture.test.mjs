import { test } from "node:test";
import assert from "node:assert/strict";
import { ESLint } from "eslint";
import { checkGraph } from "./architecture.mjs";

const pkg = (name, ...deps) => ({
  name,
  source: null,
  dependencies: deps.map((name) => ({
    name,
    path: `/${name}`,
    rename: "alias",
  })),
});
test("Cargo resolves renamed edges against the matrix", () => {
  assert.throws(
    () =>
      checkGraph({
        packages: [pkg("chess-knowledge", "engine"), pkg("engine")],
      }),
    /Forbidden: chess-knowledge -> engine/,
  );
  checkGraph({ packages: [pkg("engine", "chess-core"), pkg("chess-core")] });
  assert.throws(
    () =>
      checkGraph({ packages: [pkg("chess-core", "engine"), pkg("engine")] }),
    /Forbidden: chess-core -> engine/,
  );
  assert.throws(
    () =>
      checkGraph({
        packages: [pkg("engine", "chess-core"), pkg("chess-core", "engine")],
      }),
    /Cycle/,
  );
  assert.throws(
    () => checkGraph({ packages: [pkg("surprise")] }),
    /Unregistered/,
  );
  assert.throws(
    () =>
      checkGraph({
        packages: [
          {
            ...pkg("engine"),
            dependencies: [{ name: "sqlx", rename: "data" }],
          },
        ],
      }),
    /Infrastructure/,
  );
});

test("an alias cannot bypass a public entry or reverse a layer", async () => {
  const lint = new ESLint();
  for (const [file, target] of [
    ["app/App.tsx", "shared/ipc/generated"],
    ["shared/ipc/index.ts", "pages/settings"],
    ["shared/ipc/index.ts", "shared/i18n"],
  ]) {
    const [result] = await lint.lintText(`import "@/${target}";`, {
      filePath: `apps/desktop/src/${file}`,
    });
    assert.ok(
      result.messages.some((m) => m.ruleId === "boundaries/dependencies"),
      JSON.stringify(result.messages),
    );
  }
  const [valid] = await lint.lintText('import "@/shared/ipc";', {
    filePath: "apps/desktop/src/app/App.tsx",
  });
  assert.deepEqual(valid.messages, []);
});
