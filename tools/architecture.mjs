import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";

const domain = {
  "chess-core": [],
  llm: [],
  scheduler: [],
  "game-library": ["chess-core"],
  engine: ["chess-core"],
  "chess-knowledge": ["chess-core"],
  analysis: ["chess-core", "engine", "chess-knowledge"],
  memory: ["chess-core", "game-library"],
  repertoire: ["chess-core", "game-library"],
  statistics: ["game-library", "analysis"],
  training: ["chess-core", "analysis", "memory"],
  coaching: [
    "analysis",
    "game-library",
    "training",
    "memory",
    "repertoire",
    "statistics",
  ],
  plugins: ["chess-core"],
  "agent-runtime": ["llm", "plugins"],
};
const matrix = {
  ...domain,
  adapters: Object.keys(domain),
  desktop: [...Object.keys(domain), "adapters"],
};

export function checkGraph({ packages, resolve }) {
  const local = packages.filter((p) => p.source === null);
  const names = new Map(local.map((pkg) => [pkg.id, pkg.name]));
  const resolved = new Map(
    resolve?.nodes.map((node) => [node.id, node.dependencies]),
  );
  const edges = new Map();
  for (const pkg of local) {
    if (!Object.hasOwn(matrix, pkg.name) || edges.has(pkg.name))
      throw Error(`Unregistered or duplicate: ${pkg.name}`);
    // Include local registry patches as well as declared optional path dependencies.
    const targets = new Set(
      (resolved.get(pkg.id) ?? [])
        .filter((id) => names.has(id))
        .map((id) => names.get(id)),
    );
    for (const dep of pkg.dependencies) {
      // Cargo retains the original package name alongside a rename.
      if (dep.path) targets.add(dep.name);
      else if (
        Object.hasOwn(domain, pkg.name) &&
        /^(tauri|sqlx|reqwest|hyper|ureq|isahc|surf|awc|attohttpc|curl)(-|$)/.test(
          dep.name,
        )
      ) {
        throw Error(`Infrastructure: ${pkg.name} -> ${dep.name}`);
      }
    }
    edges.set(pkg.name, targets);
  }
  const visiting = new Set(),
    done = new Set();
  function visit(name) {
    if (visiting.has(name)) throw Error(`Cycle: ${name}`);
    if (done.has(name)) return;
    if (!edges.has(name)) throw Error(`Missing local package: ${name}`);
    visiting.add(name);
    for (const target of edges.get(name)) {
      visit(target);
      if (!matrix[name].includes(target))
        throw Error(`Forbidden: ${name} -> ${target}`);
    }
    visiting.delete(name);
    done.add(name);
  }
  for (const name of edges.keys()) visit(name);
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  checkGraph(
    JSON.parse(
      execFileSync(
        "cargo",
        ["metadata", "--format-version", "1", "--locked", "--offline"],
        { maxBuffer: 64 * 1024 * 1024 },
      ),
    ),
  );
}
