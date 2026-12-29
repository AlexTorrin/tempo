# Modular monolith
Use domain boundaries within a single desktop process. Isolate engine child processes. Each module exposes a small public facade. Domain code depends on values and ports. Adapters implement inward-facing ports. The desktop composition root wires implementations, routes typed IPC, owns shutdown and enforces capability policy.

## Allowed local dependency edges
Each row lists the maximum direct business dependencies. Use modules before separate crates where justified, enforce equivalent visibility. No wildcard domain edges.
| Owner | May import |
|---|---|
| chess-core, llm, scheduler | none |
| game-library, engine, chess-knowledge | chess-core |
| analysis | chess-core, engine, chess-knowledge |
| memory, repertoire | chess-core, game-library |
| statistics | game-library, analysis |
| training | chess-core, analysis, memory |
| coaching | analysis, game-library, training, memory, repertoire, statistics |
| plugins | chess-core |
| agent-runtime | llm, plugins |
| adapters | public ports of implemented modules |
| desktop | public facades, adapters |

Agent tools live in adapters and call use cases. Scheduler dispatches opaque job IDs to registered handlers. Analysis receives position snapshots, not repositories. Domain crates cannot import Tauri, sqlx, HTTP clients or adapters. For each new local package require a matrix entry. Check cargo metadata dependency edges in CI, including renamed deps. Reject cycles and unregistered crates. Test the checker with an illegal edge fixture.

## Frontend
apps/desktop/src/{app,pages,widgets,features,entities,shared} in descending import order. Sibling slices isolated. Cross-slice imports through index.ts only. shared/ui owns shadcn primitives. shared/ipc alone imports Tauri APIs and generated contracts. Configure dependency-cruiser for cycles and forbidden edges, eslint-plugin-boundaries for layers and public entries, ESLint restricted imports for IPC. Resolve aliases consistently. Include a negative fixture for alias bypass.
## Event delivery
Commands include request ID, session ID and expected revision. Server returns a new revision or a conflict with current state. Events carry a per-session sequence. Ignore duplicates, refetch on gaps, suppress obsolete responses. Game history, lesson cursor and preview are separate. A failed board update never rewrites the PGN.
