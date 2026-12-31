import { useLayoutEffect, useRef } from "react";
import { text } from "../../shared/i18n";
import type { WorkspaceAction, WorkspaceView } from "../../shared/ipc";

type Step = WorkspaceView["path"][number];
type Entry = { step: Step; depth: number; alternatives: Step[] };

function history(view: WorkspaceView) {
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
  const entries: Entry[] = [];
  const pending: Entry[] = [];
  const seen = new Set<string>();
  function schedule(parent: string, depth: number) {
    const [step, ...alternatives] = children.get(parent) ?? [];
    if (step) pending.push({ step, depth, alternatives });
  }
  schedule(view.path[0].node, 0);
  // Show siblings immediately after the move they replace, before resuming the line.
  while (pending.length) {
    const entry = pending.pop()!;
    if (seen.has(entry.step.node)) continue;
    seen.add(entry.step.node);
    entries.push(entry);
    schedule(entry.step.node, entry.depth);
    for (const step of entry.alternatives.reverse())
      pending.push({ step, depth: entry.depth + 1, alternatives: [] });
  }
  return entries;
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
        {step.san ?? text.firstPosition}
        {step.hypothesis && <small>{origin}</small>}
      </button>
    );
  }
  return (
    <section aria-label={text.moveList} className="move-list">
      <h3>{text.moveList}</h3>
      <ol>
        <li>{move(view.path[0])}</li>
      </ol>
      <ol className="notation" aria-label={text.branches}>
        {entries.map(({ step, depth }, i) => {
          const ply = offset + step.ply;
          const black = ply % 2 === 0;
          const paired =
            black &&
            entries[i - 1]?.depth === depth &&
            entries[i - 1].step.ply === step.ply - 1;
          return (
            <li
              key={step.node}
              className={depth ? "variation" : undefined}
              style={{ marginInlineStart: `${Math.min(depth, 4) * 10}px` }}
            >
              {!paired && (
                <span className="turn">
                  {Math.ceil(ply / 2)}
                  {black ? "…" : "."}
                </span>
              )}
              <div className={black ? "reply" : "opening"}>{move(step)}</div>
            </li>
          );
        })}
      </ol>
    </section>
  );
}
