import { useEffect, useRef } from "react";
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

export function Chessboard({
  view,
  disabled,
  onMove,
  arrow,
}: {
  view: WorkspaceView;
  disabled: boolean;
  onMove: (move: string) => void;
  arrow?: string;
}) {
  const element = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!element.current) return;
    const api = Chessground(element.current, {
      fen: view.fen,
      orientation: view.black ? "black" : "white",
      turnColor: view.white ? "white" : "black",
      animation: { enabled: false },
      viewOnly: disabled,
      movable: {
        free: false,
        color: view.white ? "white" : "black",
        dests: destinations(view.legal),
        rookCastle: false,
        events: {
          after: (from, to) => {
            // Never display an unacknowledged board, even on transport failure.
            api.set({ fen: view.fen });
            onMove(from + to);
          },
        },
      },
      premovable: { enabled: false },
      predroppable: { enabled: false },
      drawable: {
        enabled: false,
        visible: !!arrow,
        autoShapes: arrow
          ? [
              {
                orig: arrow.slice(0, 2) as Key,
                dest: arrow.slice(2, 4) as Key,
                brush: "green",
              },
            ]
          : [],
      },
      disableContextMenu: true,
    });
    return () => api.destroy();
  }, [view, disabled, onMove, arrow]);
  return (
    <div role="img" aria-label={text.chessboard} className="board-surface">
      <div ref={element} className="cg-wrap" aria-hidden="true" />
    </div>
  );
}
