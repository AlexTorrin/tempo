// Browser-only transport double. Real legality and persistence are covered in
// Rust and tools/smoke.py; these few positions exercise input and lifecycle UI.
export function installDefaultBridge() {
  const root = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
  const e4 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1";
  const c4 = "rnbqkbnr/pppppppp/8/8/2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1";
  type Step = {
    node: string;
    ply: number;
    san: string | null;
    hypothesis: boolean;
  };
  const source = () => sessionStorage.getItem("test-default-mode") === "source";
  let revision = Number(sessionStorage.getItem("test-default-revision") ?? 0);
  let black = sessionStorage.getItem("test-default-black") === "true";
  let node = source()
    ? (sessionStorage.getItem("test-default-node") ?? "s:0")
    : "t:0";
  let children: Step[] = [];
  function saved(): Step[] {
    return JSON.parse(
      sessionStorage.getItem("test-default-saved") ?? "[]",
    ) as Step[];
  }
  function step(id: string, san: string | null): Step {
    return { node: id, ply: san ? 1 : 0, san, hypothesis: !source() && !!san };
  }
  function view() {
    const first = source() ? "s:0" : "t:0";
    const tree = source() ? saved() : children;
    const current = tree.find((s) => s.node === node);
    const fen: Record<string, string> = { e4, c4 };
    return {
      temporary: !source(),
      revision: String(revision),
      game: source() ? "1" : "",
      record: source() ? "1" : "",
      label: "",
      previous_source: null,
      next_source: null,
      node,
      parent: current ? first : null,
      black,
      fen: fen[current?.san ?? ""] ?? root,
      white: !current,
      legal: current ? [] : ["e2e4", "c2c4"],
      path: [step(first, null), ...(current ? [current] : [])],
      children: current ? [] : tree,
      variations: tree.map((child) => [
        first,
        child,
        child.san === "e4" ? "e2e4" : "c2c4",
      ]),
      comments: "",
    };
  }
  type Action = import("../../src/shared/ipc").WorkspaceAction;
  function mode(value: "source" | "default") {
    sessionStorage.setItem("test-default-mode", value);
    children = [];
    node = value === "source" ? "s:0" : "t:0";
  }
  function play(uci: string) {
    if (!view().legal.includes(uci)) return "Illegal";
    const san = uci === "e2e4" ? "e4" : "c4";
    const child =
      children.find((s) => s.san === san) ??
      step(`t:${children.length + 1}`, san);
    if (!children.includes(child)) children.push(child);
    node = child.node;
    return "Ready";
  }
  function updateObject(action: Exclude<Action, string>) {
    if ("Open" in action) mode("source");
    else if ("Select" in action) node = action.Select.node;
    else if ("PlayLine" in action)
      return action.PlayLine.moves.length === 1
        ? play(action.PlayLine.moves[0])
        : "Illegal";
    else return play(action.Play.uci);
    return "Ready";
  }
  function update(action: Action) {
    const first = () => {
      node = source() ? "s:0" : "t:0";
    };
    const actions = {
      Default: () => mode("default"),
      Flip: () => {
        black = !black;
      },
      First: first,
      Back: first,
      Forward: () => {
        node = view().children[0]?.node ?? node;
      },
    };
    if (typeof action === "string") actions[action]();
    else {
      const notice = updateObject(action);
      if (notice !== "Ready") return notice;
    }
    revision++;
    sessionStorage.setItem("test-default-revision", String(revision));
    sessionStorage.setItem("test-default-black", String(black));
    sessionStorage.setItem("test-default-node", node);
    return "Ready";
  }
  Object.defineProperty(window, "__TAURI_INTERNALS__", {
    value: {
      invoke(
        command: string,
        {
          input,
        }: {
          input: {
            request: string;
            session: string;
            board: { revision: string; action: Action } | null;
            action: import("../../src/shared/ipc").LibraryAction | null;
          };
        },
      ) {
        if (command !== "local_library")
          throw new Error("Unexpected default-board command");
        let boardNotice = "Ready";
        if (input.board)
          boardNotice =
            input.board.revision === String(revision)
              ? update(input.board.action)
              : "Conflict";
        let notice = "Ready";
        if (
          typeof input.action === "object" &&
          input.action &&
          "SaveTemporary" in input.action
        ) {
          sessionStorage.setItem(
            "test-default-saved",
            JSON.stringify(
              children.map((s, i) => ({
                ...s,
                node: `s:${i + 1}`,
                hypothesis: false,
              })),
            ),
          );
          notice = "TemporarySaved";
        }
        const hasSaved = saved().length > 0;
        return Promise.resolve({
          request: input.request,
          session: input.session,
          revision: hasSaved ? "1" : "0",
          games: hasSaved ? "1" : "0",
          studies: "0",
          notice,
          rows: [],
          collections: [],
          next: null,
          entries: hasSaved
            ? [
                {
                  id: "1",
                  white: "",
                  black: "",
                  date: "",
                  result: "*",
                  study: false,
                  ambiguous: false,
                  collections: [],
                },
              ]
            : [],
          board: {
            revision: String(revision),
            notice: boardNotice,
            view: view(),
          },
        });
      },
    },
  });
}
