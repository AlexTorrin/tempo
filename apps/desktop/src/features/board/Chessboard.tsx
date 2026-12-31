import { useEffect, useLayoutEffect, useRef } from "react";
import { Chessground } from "@lichess-org/chessground";
import type { WorkspaceView } from "../../shared/ipc";
import { text } from "../../shared/i18n";
import "@lichess-org/chessground/assets/chessground.base.css";
import "./board.css";

type Config = NonNullable<Parameters<typeof Chessground>[1]>;
type Dests = NonNullable<NonNullable<Config["movable"]>["dests"]>;
type Key = Parameters<Dests["get"]>[0];

export function EvidenceBoard({
  fen,
  squares,
  black,
  label,
}: {
  fen: string;
  squares: string[];
  black: boolean;
  label: string;
}) {
  const element = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!element.current) return;
    const api = Chessground(element.current, {
      fen,
      orientation: black ? "black" : "white",
      viewOnly: true,
      animation: { enabled: false },
      drawable: {
        enabled: false,
        visible: true,
        autoShapes: squares.map((orig) => ({
          orig: orig as Key,
          brush: "blue",
        })),
      },
    });
    return () => api.destroy();
  }, [fen, squares, black]);
  return (
    <div role="img" aria-label={label} className="board-surface">
      <div ref={element} className="cg-wrap" aria-hidden="true" />
    </div>
  );
}

function destinations(legal: string[]): Dests {
  const dests: Dests = new Map();
  for (const move of legal) {
    const from = move.slice(0, 2) as Key;
    const to = move.slice(2, 4) as Key;
    const existing = dests.get(from) ?? [];
    if (!existing.includes(to)) existing.push(to);
    dests.set(from, existing);
  }
  return dests;
}

type Ground = ReturnType<typeof Chessground>;

function userMarks(api: Ground, changed: boolean, disabled: boolean) {
  const { drawable } = api.state;
  if (changed || disabled) drawable.current = undefined;
  // Chessground clears drawings on every FEN update, even for the same position.
  return { enabled: !disabled, shapes: changed ? [] : drawable.shapes };
}

function drawingEvents(api: Ground) {
  const { drawable } = api.state;
  function finish(event: MouseEvent) {
    const drawing = drawable.current;
    if (!drawing) return;
    // Chessground samples the pointer on animation frames. A quick click
    // can finish before the first frame; use the actual release square.
    const square = api.getKeyAtDomPos([event.clientX, event.clientY]);
    drawing.mouseSq = square;
    drawing.dest = square === drawing.orig ? undefined : square;
  }
  function cancel() {
    if (!drawable.current) return;
    drawable.current = undefined;
    api.state.dom.redraw();
  }
  document.addEventListener("mouseup", finish, true);
  window.addEventListener("blur", cancel);
  return () => {
    document.removeEventListener("mouseup", finish, true);
    window.removeEventListener("blur", cancel);
    cancel();
  };
}

export function Chessboard({
  view,
  disabled,
  onMove,
  arrows,
  last,
}: {
  view: WorkspaceView;
  disabled: boolean;
  onMove: (move: string) => void;
  arrows: string[];
  last?: string;
}) {
  const element = useRef<HTMLDivElement>(null);
  const ground = useRef<Ground | null>(null);
  const drawingPosition = useRef("");
  useLayoutEffect(() => {
    if (!element.current) return;
    const api = Chessground(element.current, {
      animation: { enabled: false },
      premovable: { enabled: false },
      predroppable: { enabled: false },
      drawable: {
        enabled: true,
        visible: true,
        defaultSnapToValidMove: false,
        eraseOnMovablePieceClick: true,
      },
      disableContextMenu: true,
    });
    api.set({
      drawable: {
        brushes: {
          ...api.state.drawable.brushes,
          primary: {
            key: "main",
            color: "#294477",
            opacity: 0.65,
            lineWidth: 15,
          },
          secondary: {
            key: "alt",
            color: "#484032",
            opacity: 0.38,
            lineWidth: 13,
          },
        },
      },
    });
    const disposeDrawing = drawingEvents(api);
    ground.current = api;
    return () => {
      disposeDrawing();
      ground.current = null;
      api.destroy();
    };
  }, []);
  useLayoutEffect(() => {
    const api = ground.current;
    if (!api) return;
    const identity = `${view.record}:${view.node}:${view.fen}`;
    const changed = drawingPosition.current !== identity;
    drawingPosition.current = identity;
    const color = view.white ? "white" : "black";
    const position: Config = {
      fen: view.fen,
      turnColor: color,
      lastMove: last
        ? [last.slice(0, 2) as Key, last.slice(2, 4) as Key]
        : undefined,
    };
    if (disabled || api.getFen() !== view.fen.split(" ")[0]) api.cancelMove();
    if ((api.state.orientation === "black") !== view.black)
      api.setAutoShapes([]);
    api.set({
      ...position,
      orientation: view.black ? "black" : "white",
      movable: {
        free: false,
        color: disabled ? undefined : color,
        dests: disabled ? new Map() : destinations(view.legal),
        rookCastle: false,
        events: {
          after: function after(from, to) {
            // Never display an unacknowledged board, even on transport failure.
            if (
              api !== ground.current ||
              api.state.movable.events.after !== after
            )
              return;
            api.set(position);
            onMove(from + to);
          },
        },
      },
      drawable: {
        ...userMarks(api, changed, disabled),
        autoShapes: arrows.map((arrow, index) => ({
          orig: arrow.slice(0, 2) as Key,
          dest: arrow.slice(2, 4) as Key,
          brush: index ? "secondary" : "primary",
        })),
      },
    });
    api.state.dom.redrawNow();
  }, [view, disabled, onMove, arrows, last]);
  return (
    <div role="img" aria-label={text.chessboard} className="board-surface">
      <div ref={element} className="cg-wrap" aria-hidden="true" />
    </div>
  );
}
