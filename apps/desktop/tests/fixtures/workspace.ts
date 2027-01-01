import type { WorkspaceView } from "../../src/shared/ipc";

const rootFen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
export const rootView: WorkspaceView = {
  effects: null,
  temporary: false,
  revision: "1",
  game: "1",
  record: "1",
  label: "<script>source</script>",
  previous_source: null,
  next_source: null,
  node: "s:1",
  parent: null,
  black: false,
  fen: rootFen,
  white: true,
  legal: ["e2e4", "d2d4", "c2c4"],
  path: [{ node: "s:1", san: null, ply: 0, hypothesis: false }],
  variations: null,
  children: [
    { node: "s:2", san: "e4", ply: 1, hypothesis: false },
    { node: "s:3", san: "d4", ply: 1, hypothesis: false },
  ],
  comments: "<script>comment</script>",
};

// Browser-only transport double. No production code uses these positions.
export function installWorkspaceBridge() {
  const root = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
  const fen = {
    "s:1": root,
    "s:2": "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1",
    "s:3": "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq d3 0 1",
    "h:1": "rnbqkbnr/pppppppp/8/8/2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1",
    "s:100": "7k/4P3/8/8/8/8/8/7K w - - 0 1",
    "h:100": "4N2k/8/8/8/8/8/8/7K b - - 0 1",
  };
  type Key = keyof typeof fen;
  interface State {
    node: Key;
    revision: number;
    game: string;
    black: boolean;
    trial: boolean;
  }
  let state = JSON.parse(
    sessionStorage.getItem("test-workspace") ?? "null",
  ) as State | null;
  function view() {
    if (!state) return null;
    const node = state.node;
    const isRoot = node === "s:1" || node === "s:100";
    const initial = state.game === "2" ? "s:100" : "s:1";
    const san = {
      "s:1": "",
      "s:2": "e4",
      "s:3": "d4",
      "h:1": "c4",
      "s:100": "",
      "h:100": "e8=N",
    }[node];
    const step = (key: Key, san: string | null, ply: number) => ({
      node: key,
      san,
      ply,
      hypothesis: key.startsWith("h:"),
    });
    const children =
      !isRoot || state.game === "2"
        ? []
        : [
            step("s:2", "e4", 1),
            step("s:3", "d4", 1),
            ...(state.trial ? [step("h:1", "c4", 1)] : []),
          ];
    return {
      temporary: false,
      revision: String(state.revision),
      game: state.game,
      record: state.game,
      node,
      parent: isRoot ? null : initial,
      black: state.black,
      label: "Browser fixture",
      previous_source: null,
      next_source: null,
      fen: fen[node],
      white: isRoot,
      children,
      legal:
        node === "s:100"
          ? ["e7e8q", "e7e8r", "e7e8b", "e7e8n"]
          : isRoot
            ? ["e2e4", "d2d4", "c2c4"]
            : [],
      path: [step(initial, null, 0), ...(!isRoot ? [step(node, san, 1)] : [])],
      comments: "<script>untrusted comment</script>",
    };
  }
  type Action = import("../../src/shared/ipc").WorkspaceAction;
  function trial(current: State, uci: string) {
    const targets: Record<string, Key> = {
      "s:1/c2c4": "h:1",
      "s:1/e2e4": "s:2",
      "s:100/e7e8n": "h:100",
    };
    const target = targets[`${current.node}/${uci}`];
    if (!target) return "Illegal";
    current.node = target;
    if (target === "h:1") current.trial = true;
    return "Ready";
  }
  function trialLine(current: State, moves: string[]) {
    const next = { ...current };
    for (const move of moves)
      if (trial(next, move) !== "Ready") return "Illegal";
    Object.assign(current, next);
    return "Ready";
  }
  function apply(action: Action) {
    if (typeof action === "object" && "Open" in action) {
      const game = action.Open.game;
      state = {
        node: game === "2" ? "s:100" : "s:1",
        game,
        revision: state?.revision ?? 0,
        black: false,
        trial: state?.trial ?? false,
      };
      return "Ready";
    }
    if (!state) return "Missing";
    const current = state;
    const first = () => {
      current.node = current.game === "2" ? "s:100" : "s:1";
    };
    const actions = {
      Flip: () => {
        current.black = !current.black;
      },
      Default: first,
      Back: first,
      First: first,
      Forward: () => {
        current.node = "s:2";
      },
    };
    if (typeof action === "string") actions[action]();
    else if ("Select" in action) current.node = action.Select.node as Key;
    else if ("PlayLine" in action)
      return trialLine(current, action.PlayLine.moves);
    else return trial(current, action.Play.uci);
    return "Ready";
  }
  function update(change: { revision: string; action: Action }) {
    if (change.revision !== String(state?.revision ?? 0)) return "Conflict";
    const notice = apply(change.action);
    if (state && notice === "Ready") state.revision++;
    sessionStorage.setItem("test-workspace", JSON.stringify(state));
    return notice;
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
            action?: import("../../src/shared/ipc").CoachAction;
            board: {
              revision: string;
              action: import("../../src/shared/ipc").WorkspaceAction;
            } | null;
          };
        },
      ) {
        if (command === "coach")
          return Promise.resolve({
            ...input,
            events: [],
            result:
              typeof input.action === "object" && "Seek" in input.action
                ? "Restored"
                : {
                    Card: {
                      overlay: "1",
                      run: "18",
                      length: 2,
                      san: "e4",
                      uci: "e2e4",
                      compare: null,
                      predict: false,
                    },
                  },
          });
        if (command === "stockfish")
          return Promise.resolve({
            ...input,
            result: {
              Report: {
                classifier: "tempo-wdl-v1",
                white: [1, 1],
                black: [0, 0],
                plies: [
                  {
                    before: "s:1",
                    checkpoint: "1",
                    node: "s:2",
                    white: true,
                    uci: "e2e4",
                    decision: {
                      Verified: {
                        grade: "Mistake",
                        loss_bp: 1200,
                        best: "d2d4",
                        forced: false,
                        run: "18",
                        budget: "20000",
                        start: { score: { Cp: 20 }, expectation_bp: 5500 },
                        end: { score: { Cp: -42 }, expectation_bp: 4300 },
                      },
                    },
                  },
                ],
              } satisfies import("../../src/shared/ipc").MoveReport,
            },
          });
        if (command !== "local_library") throw new Error("Unexpected command");
        const notice = input.board ? update(input.board) : "Ready";
        return Promise.resolve({
          request: input.request,
          session: input.session,
          revision: "2",
          games: "1",
          studies: "1",
          notice: "Ready",
          rows: [],
          entries: [
            {
              id: "1",
              white: "Анна",
              black: "Bob",
              date: "",
              result: "*",
              study: false,
              ambiguous: false,
            },
            {
              id: "2",
              white: "",
              black: "",
              date: "",
              result: "*",
              study: true,
              ambiguous: false,
            },
          ],
          next: null,
          board: {
            revision: String(state?.revision ?? 0),
            notice,
            view: view(),
          },
        });
      },
    },
  });
}
