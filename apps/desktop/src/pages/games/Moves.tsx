import { text } from "../../shared/i18n";
import type { WorkspaceAction, WorkspaceView } from "../../shared/ipc";

export function Moves({
  view,
  act,
}: {
  view: WorkspaceView;
  act: (action: WorkspaceAction) => void;
}) {
  function move(step: WorkspaceView["path"][number]) {
    return (
      <button
        type="button"
        aria-current={step.node === view.node ? "step" : undefined}
        className={step.hypothesis ? "hypothesis-move" : undefined}
        onClick={() => act({ Select: { node: step.node } })}
      >
        {step.san
          ? `${step.ply} · ${step.san} · ${step.hypothesis ? text.hypothesis : text.importedLine}`
          : text.firstPosition}
      </button>
    );
  }
  return (
    <section aria-label={text.moveList} className="move-list">
      <h3>{text.moveList}</h3>
      <ol>
        {view.path.map((step) => (
          <li key={step.node}>
            {move(step)}
            {step.node === view.node && view.children.length > 0 && (
              <ol aria-label={text.branches}>
                {view.children.map((child) => (
                  <li key={child.node}>{move(child)}</li>
                ))}
              </ol>
            )}
          </li>
        ))}
      </ol>
    </section>
  );
}
