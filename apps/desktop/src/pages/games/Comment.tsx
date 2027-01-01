import { text } from "../../shared/i18n";
import type { WorkspaceView } from "../../shared/ipc";

type Effects = NonNullable<WorkspaceView["effects"]>;

function describe(label: string, values: string[]) {
  return values.length ? `${label}: ${values.join(", ")}.` : "";
}

export function explanation({
  targets,
  gained,
  defended,
  lost,
  replies,
  cover_lost,
}: Effects) {
  const center = targets.filter(
    (square) =>
      ["d4", "d5", "e4", "e5"].includes(square) && gained.includes(square),
  );
  const idea =
    describe(text.centerIdea, center) ||
    describe(text.defended, defended) ||
    describe(text.targets, targets);
  const pros =
    describe(text.gained, gained) || describe(text.defended, defended);
  const cons = [
    describe(text.replies, replies),
    describe(text.coverLost, cover_lost),
    describe(text.lost, lost),
  ]
    .filter(Boolean)
    .join(" ");
  return {
    idea: idea || text.noChange,
    pros: pros || text.noChange,
    cons: cons || text.noChange,
  };
}

export function Comment({
  view,
  suggestion,
}: {
  view: WorkspaceView;
  suggestion?: string;
}) {
  const move = view.path.at(-1);
  const info = view.effects ? explanation(view.effects) : null;
  return (
    <section
      aria-label={text.moveComment}
      className="move-comment"
      aria-live="polite"
    >
      <h3>
        {move?.san ?? text.moveComment}
        {move?.hypothesis && ` · ${text.hypothesis}`}
      </h3>
      {view.comments && <p className="source-comments">{view.comments}</p>}
      {info ? (
        <>
          <p>
            <b>{text.idea}.</b> {info.idea}
          </p>
          <p>
            <b>{text.pros}.</b> {info.pros}
          </p>
          <p>
            <b>{text.cons}.</b> {info.cons}
          </p>
        </>
      ) : (
        !view.comments && (
          <p>{move?.san ? text.Unavailable : text.chooseMove}</p>
        )
      )}
      {suggestion && (
        <p>
          <b>{text.suggestion}:</b> {suggestion}
        </p>
      )}
    </section>
  );
}
