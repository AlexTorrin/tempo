import { useLayoutEffect, useRef, useState } from "react";
import { Chessboard } from "../../features/board";
import { Analysis } from "./Analysis";
import { Playback, type useCoach } from "./Coach";
import type {
  WorkspaceAction,
  WorkspaceReply,
  WorkspaceView,
} from "../../shared/ipc";
import { text } from "../../shared/i18n";

interface Model {
  coach: ReturnType<typeof useCoach>;
  state: WorkspaceReply;
  pending: boolean;
  unavailable: boolean;
  act: (action: WorkspaceAction) => void;
  refresh: () => void;
}
const notices = {
  Ready: "",
  Conflict: text.boardConflict,
  Illegal: text.illegalBoardMove,
  Missing: text.boardMissing,
  Limit: text.boardLimit,
};

function Navigation({ view, act }: { view: WorkspaceView; act: Model["act"] }) {
  return (
    <>
      <div className="formats">
        <button
          type="button"
          disabled={!view.parent}
          onClick={() => act("First")}
        >
          {text.firstPosition}
        </button>
        <button
          type="button"
          disabled={!view.parent}
          onClick={() => act("Back")}
        >
          {text.undoMove}
        </button>
        <button
          type="button"
          disabled={!view.children.length}
          onClick={() => act("Forward")}
        >
          {text.forwardMove}
        </button>
        <button type="button" onClick={() => act("Flip")}>
          {text.flipBoard}
        </button>
      </div>
      <label htmlFor="path-node">{text.movePath}</label>
      <select
        id="path-node"
        value={view.node}
        onChange={(event) => act({ Select: { node: event.target.value } })}
      >
        {view.path.map((step) => (
          <option key={step.node} value={step.node}>
            {step.ply} · {step.san ?? text.firstPosition}{" "}
            {step.hypothesis ? text.hypothesis : ""}
          </option>
        ))}
      </select>
      <ul className="branch-list" aria-label={text.branches}>
        {view.children.map((step) => (
          <li key={step.node}>
            <button
              type="button"
              onClick={() => act({ Select: { node: step.node } })}
            >
              {step.ply} · {step.san} ·{" "}
              {step.hypothesis ? text.hypothesis : text.importedLine}
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}

function Source({ view, act }: { view: WorkspaceView; act: Model["act"] }) {
  return (
    <div className="formats">
      <p>
        {text.sourceRecord} #{view.record} · {view.label}
      </p>
      <button
        type="button"
        disabled={!view.previous_source}
        onClick={() =>
          act({ Open: { game: view.game, record: view.previous_source } })
        }
      >
        {text.previousSource}
      </button>
      <button
        type="button"
        disabled={!view.next_source}
        onClick={() =>
          act({ Open: { game: view.game, record: view.next_source } })
        }
      >
        {text.nextSource}
      </button>
    </div>
  );
}

function Position({
  view,
  disabled,
  act,
}: {
  view: WorkspaceView;
  disabled: boolean;
  act: Model["act"];
}) {
  const [uci, setUci] = useState("");
  const [promotion, setPromotion] = useState<string[]>([]);
  function move(pair: string) {
    const choices = view.legal.filter((uci) => uci.startsWith(pair));
    if (choices.length > 1) setPromotion(choices);
    else act({ Play: { uci: choices[0] ?? pair } });
  }
  return (
    <>
      <Chessboard
        view={view}
        disabled={disabled || promotion.length > 0}
        onMove={move}
      />
      {promotion.length > 0 && (
        <div role="group" aria-label={text.promotion}>
          <p>{text.promotion}</p>
          {promotion.map((uci) => (
            <button
              key={uci}
              disabled={disabled}
              onClick={() => {
                setPromotion([]);
                act({ Play: { uci } });
              }}
            >
              {uci}
            </button>
          ))}
          <button onClick={() => setPromotion([])}>{text.cancelMove}</button>
        </div>
      )}
      <p>
        {view.white ? text.whiteToMove : text.blackToMove} ·{" "}
        {view.black ? text.blackOrientation : text.whiteOrientation}
      </p>
      <p className="position-fen" aria-label={text.positionFen}>
        {view.fen}
      </p>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (!disabled) act({ Play: { uci } });
        }}
      >
        <label htmlFor="board-uci">{text.moveUci}</label>
        <input
          id="board-uci"
          value={uci}
          maxLength={5}
          autoComplete="off"
          spellCheck={false}
          onChange={(event) => setUci(event.target.value)}
        />
        <button type="submit" disabled={disabled || !uci}>
          {text.playHypothesis}
        </button>
      </form>
      <details>
        <summary>{text.legalMoves}</summary>
        <p>{view.legal.join(" ") || text.noLegalMoves}</p>
      </details>
    </>
  );
}

function useSourceScroll(view: WorkspaceView | null) {
  const workspace = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    // Opening a source inserts the board above the library's scroll anchor.
    workspace.current?.scrollIntoView?.({ block: "start" });
  }, [view?.record]);
  return workspace;
}

function boardKeys(
  event: React.KeyboardEvent,
  disabled: boolean,
  act: Model["act"],
) {
  if (
    disabled ||
    (event.target instanceof HTMLElement &&
      event.target.closest("input,textarea,select"))
  )
    return;
  const action = { ArrowLeft: "Back", ArrowRight: "Forward", Home: "First" }[
    event.key
  ];
  if (action === "Back" || action === "Forward" || action === "First") {
    event.preventDefault();
    act(action);
  }
}

function CurrentPosition({
  coach,
  view,
  disabled,
  act,
}: Pick<Model, "coach" | "act"> & { view: WorkspaceView; disabled: boolean }) {
  const preview = coach.active;
  if (!preview)
    return (
      <>
        <p role="status">
          {view.path.at(-1)?.san ?? text.firstPosition} ·{" "}
          {view.path.at(-1)?.hypothesis ? text.hypothesis : text.importedLine}
        </p>
        <Position
          key={view.revision}
          view={view}
          disabled={disabled}
          act={act}
        />
      </>
    );
  const fen = preview.frame?.fen ?? view.fen;
  return (
    <>
      <Chessboard
        view={{ ...view, fen, legal: [] }}
        disabled
        onMove={() => undefined}
        arrow={preview.frame ? undefined : preview.card.uci}
      />
      <Playback model={coach} />
      <p className="position-fen" aria-label={text.positionFen}>
        {fen}
      </p>
    </>
  );
}

export function Board({
  state,
  pending,
  unavailable,
  act,
  refresh,
  coach,
}: Model) {
  const view = state.view;
  const workspace = useSourceScroll(view);
  if (!view)
    return state.notice === "Ready" ? null : (
      <p role="alert">{notices[state.notice]}</p>
    );
  const disabled = pending || unavailable || !!coach.active;
  return (
    <section
      ref={workspace}
      className="workspace"
      aria-label={text.boardWorkspace}
      tabIndex={0}
      aria-busy={pending}
      onKeyDown={(event) => boardKeys(event, disabled, act)}
    >
      <h2>
        {text.boardWorkspace} · #{view.game}
      </h2>
      <p>{text.boardInstructions}</p>
      {state.notice !== "Ready" && <p role="alert">{notices[state.notice]}</p>}
      {pending && <p role="status">{text.loading}</p>}
      {unavailable && (
        <div>
          <p role="status">{text.boardUnavailable}</p>
          <button type="button" disabled={pending} onClick={refresh}>
            {text.retryBoard}
          </button>
        </div>
      )}
      <CurrentPosition
        coach={coach}
        view={view}
        disabled={disabled}
        act={act}
      />
      <fieldset disabled={disabled}>
        <Navigation view={view} act={act} />
        <Source view={view} act={act} />
      </fieldset>
      {view.comments && <p className="source-comments">{view.comments}</p>}
      <Analysis
        revision={view.revision}
        disabled={disabled}
        jump={(node) => {
          act({ Select: { node } });
          workspace.current?.focus();
        }}
      />
    </section>
  );
}
