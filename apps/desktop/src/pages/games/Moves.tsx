import { useLayoutEffect, useRef } from "react";
import { text } from "../../shared/i18n";
import type { WorkspaceAction, WorkspaceView } from "../../shared/ipc";

type Step = WorkspaceView["path"][number];
type Children = Map<string, Step[]>;
type Branch = { moves: Step[]; depth: number; aside?: Step };

function continuations(view: WorkspaceView) {
  const children = new Map<string, Step[]>();
  if (view.variations) {
    for (const [parent, step] of view.variations) {
      if (!children.has(parent)) children.set(parent, []);
      children.get(parent)?.push(step);
    }
  } else {
    view.path
      .slice(1)
      .forEach((step, i) => children.set(view.path[i].node, [step]));
    children.set(view.node, view.children);
  }
  return children;
}

function branches(starts: Step[], children: Children) {
  const rows: Branch[] = [];
  const pending = starts.map((step) => ({ step, depth: 0 })).reverse();
  const seen = new Set<string>();
  while (pending.length) {
    const { step, depth } = pending.pop()!;
    const row: Branch = { moves: [], depth };
    let cursor = step;
    while (!seen.has(cursor.node)) {
      seen.add(cursor.node);
      row.moves.push(cursor);
      const next = children.get(cursor.node) ?? [];
      if (next.length === 1) {
        cursor = next[0];
        continue;
      }
      if (
        next.length === 2 &&
        next.every((child) => !children.has(child.node))
      ) {
        row.moves.push(next[0]);
        row.aside = next[1];
      } else {
        for (const child of [...next].reverse())
          pending.push({ step: child, depth: depth + 1 });
      }
      break;
    }
    if (row.moves.length) rows.push(row);
  }
  return rows;
}

function history(view: WorkspaceView) {
  const children = continuations(view);
  const entries: { step: Step; rows: Branch[] }[] = [];
  let cursor = view.path[0];
  const seen = new Set([cursor.node]);
  while (children.has(cursor.node)) {
    const [step, ...others] = children.get(cursor.node)!;
    if (!step || seen.has(step.node)) break;
    seen.add(step.node);
    entries.push({ step, rows: branches(others, children) });
    cursor = step;
  }
  return entries;
}

const symbols: Record<string, string> = {
  K: "♔",
  Q: "♕",
  R: "♖",
  B: "♗",
  N: "♘",
};

function Variations({
  rows,
  offset,
  move,
}: {
  rows: Branch[];
  offset: number;
  move: (step: Step) => React.ReactNode;
}) {
  function token(step: Step, first: boolean) {
    const ply = offset + step.ply;
    return (
      <span className="variation-token" key={step.node}>
        {(first || ply % 2 === 1) && (
          <span className="move-number">
            {Math.ceil(ply / 2)}
            {ply % 2 ? "." : "..."}
          </span>
        )}
        {move(step)}
      </span>
    );
  }
  return (
    <ol className="variation">
      {rows.map(({ moves, depth, aside }, index) => (
        <li
          key={moves[0].node}
          className={
            rows[index + 1]?.depth === depth ? "has-sibling" : undefined
          }
          style={{ marginInlineStart: `${Math.min(depth, 6) * 12}px` }}
        >
          {moves.map((step, i) => token(step, i === 0))}
          {aside && <span className="aside">({token(aside, true)})</span>}
        </li>
      ))}
    </ol>
  );
}

export function Moves({
  view,
  act,
}: {
  view: WorkspaceView;
  act: (action: WorkspaceAction) => void;
}) {
  const current = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const button = current.current;
    const rail = button?.closest(".rail-content");
    if (!rail || !button || !rail.scrollHeight) return;
    const { top, bottom } = rail.getBoundingClientRect();
    const target = button.getBoundingClientRect();
    if (target.bottom > bottom) rail.scrollTop += target.bottom - bottom;
    else if (target.top < top) rail.scrollTop += target.top - top;
  }, [view.node, view.record]);
  const entries = history(view);
  const offset =
    (Number(view.fen.split(" ")[5]) - 1) * 2 +
    Number(!view.white) -
    (view.path.length - 1);
  const hasTrials = view.variations
    ? view.variations.some(([, step]) => step.hypothesis)
    : [...view.path, ...view.children].some((step) => step.hypothesis);
  function move(step: Step) {
    const active = step.node === view.node;
    const origin = step.hypothesis ? text.hypothesis : text.importedLine;
    return (
      <button
        ref={active ? current : undefined}
        type="button"
        aria-current={active ? "step" : undefined}
        aria-label={
          step.san
            ? `${step.ply} · ${step.san} · ${origin}`
            : text.firstPosition
        }
        className={step.hypothesis ? "hypothesis-move" : undefined}
        onClick={() => act({ Select: { node: step.node } })}
      >
        {step.san?.replace(/[KQRBN]/g, (piece) => symbols[piece]) ??
          text.firstPosition}
      </button>
    );
  }
  return (
    <section aria-label={text.moveList} className="move-list">
      <ol className="notation-heading">
        <li>
          <h3>{text.moveList}</h3>
          {hasTrials && (
            <small className="hypothesis-move">{text.hypothesis}</small>
          )}
          {move(view.path[0])}
        </li>
      </ol>
      <ol className="notation" aria-label={text.branches}>
        {entries.map(({ step, rows }, i) => {
          const ply = offset + step.ply;
          const black = ply % 2 === 0;
          const paired = black && i > 0 && !entries[i - 1].rows.length;
          return (
            <li key={step.node}>
              {!paired && <span className="turn">{Math.ceil(ply / 2)}</span>}
              {black && !paired && <span className="opening gap-move">…</span>}
              <div className={black ? "reply" : "opening"}>{move(step)}</div>
              {!black && rows.length > 0 && (
                <span className="reply gap-move">…</span>
              )}
              {rows.length > 0 && (
                <Variations rows={rows} offset={offset} move={move} />
              )}
            </li>
          );
        })}
      </ol>
    </section>
  );
}
