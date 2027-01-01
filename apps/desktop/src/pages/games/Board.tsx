import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Chessboard } from "../../features/board";
import { ChevronDown, ChevronRight } from "lucide-react";
import { Comment } from "./Comment";
import { Group, Panel, Separator } from "react-resizable-panels";
import { Analysis, Evaluation } from "./Analysis";
import { Moves } from "./Moves";
import { Replay } from "./Replay";
import { Playback, type useCoach } from "./Coach";
import type {
  WorkspaceAction,
  WorkspaceReply,
  WorkspaceView,
  EngineResult,
} from "../../shared/ipc";
import { coach as t, text } from "../../shared/i18n";

interface Model {
  active?: boolean;
  coachPanel?: React.ReactNode;
  secondaryActions?: React.ReactNode;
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

function Rail({
  evaluation,
  suggestion,
  children,
  view,
  guided,
  disabled,
  act,
}: {
  evaluation: React.ReactNode;
  suggestion?: string;
  children: React.ReactNode;
  view: WorkspaceView;
  guided: boolean;
  disabled: boolean;
  act: Model["act"];
}) {
  const [size] = useState(() => {
    const saved = Number(localStorage.getItem("movesHeightPercent"));
    return saved >= 25 && saved <= 75 ? saved : 50;
  });
  const comment = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (comment.current) comment.current.scrollTop = 0;
  }, [view.revision]);
  return (
    <div className="rail">
      {evaluation}
      <Group
        orientation="vertical"
        onLayoutChanged={({ moves }) => {
          if (moves >= 25 && moves <= 75)
            localStorage.setItem("movesHeightPercent", String(moves));
        }}
      >
        <Panel id="moves" defaultSize={`${size}%`} minSize="25%">
          <div className="rail-content">
            {!guided && (
              <fieldset disabled={disabled}>
                <Moves view={view} act={act} />
              </fieldset>
            )}
          </div>
        </Panel>
        <Separator aria-label={text.splitRail} />
        <Panel id="comment" defaultSize={`${100 - size}%`} minSize="25%">
          <div className="rail-content" ref={comment}>
            {!guided && <Comment view={view} suggestion={suggestion} />}
            {children}
          </div>
        </Panel>
      </Group>
    </div>
  );
}

function EngineDetails({ children }: { children: React.ReactNode }) {
  const [expanded, setExpanded] = useState(false);
  return (
    <div id="mode-analysis">
      <button aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
        {expanded ? <ChevronDown aria-hidden /> : <ChevronRight aria-hidden />}
        {text.engineDetails}
      </button>
      <div hidden={!expanded}>{children}</div>
    </div>
  );
}

function Source({ view, act }: { view: WorkspaceView; act: Model["act"] }) {
  if (!view.previous_source && !view.next_source) return null;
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

function markings(
  view: WorkspaceView,
  lesson: boolean,
  result: EngineResult | null,
  arrow?: string,
) {
  const lines =
    result && typeof result === "object" && "Complete" in result
      ? result.Complete.lines
          .slice(0, 5)
          .flatMap(({ moves }) => moves.slice(0, 1))
      : [];
  return {
    arrows: arrow ? [arrow] : lines,
    last: lesson
      ? undefined
      : view.variations?.find(([, step]) => step.node === view.node)?.[2],
  };
}

function Position({
  view,
  disabled,
  act,
  lesson = false,
  result = null,
  arrow,
  overlay,
  chat,
}: {
  arrow?: string;
  overlay?: React.ReactNode;
  chat?: React.ReactNode;
  result?: EngineResult | null;
  view: WorkspaceView;
  disabled: boolean;
  act: Model["act"];
  lesson?: boolean;
}) {
  const [uci, setUci] = useState("");
  const [promotion, setPromotion] = useState<string[]>([]);
  useLayoutEffect(() => {
    setUci("");
    setPromotion([]);
  }, [view.revision]);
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
        {...markings(view, lesson, result, arrow)}
      />
      {overlay}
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
      {chat}
      <p className="sr-only">
        {view.white ? text.whiteToMove : text.blackToMove} ·{" "}
        {view.black ? text.blackOrientation : text.whiteOrientation}
      </p>
      <form
        className="move-entry"
        onSubmit={(event) => {
          event.preventDefault();
          if (!disabled) act({ Play: { uci } });
        }}
      >
        <label className="sr-only" htmlFor="board-uci">
          {text.moveUci}
        </label>
        <input
          id="board-uci"
          placeholder="UCI · e2e4"
          value={uci}
          maxLength={5}
          autoComplete="off"
          spellCheck={false}
          onChange={(event) => setUci(event.target.value)}
        />
        <button type="submit" disabled={disabled || !uci}>
          {lesson ? t.attempt : text.playHypothesis}
        </button>
      </form>
      <p
        className={lesson ? "position-fen" : "sr-only"}
        aria-label={text.positionFen}
      >
        {view.fen}
      </p>
      <details className="position-details">
        <summary>{text.legalMoves}</summary>
        <p>{text.boardInstructions}</p>
        <p>{view.legal.join(" ") || text.noLegalMoves}</p>
      </details>
    </>
  );
}

function Guided({
  view,
  coach,
  question,
}: Pick<Model, "coach"> & {
  view: WorkspaceView;
  question: NonNullable<Model["coach"]["lesson"]>;
}) {
  const [black, flip] = useState(view.black);
  const [takeaway, setTakeaway] = useState("");
  const heading = useRef<HTMLHeadingElement>(null);
  useLayoutEffect(() => {
    heading.current?.focus();
    heading.current?.scrollIntoView?.({ block: "start" });
  }, []);
  const { wait, stage, hint, feedback } = question;
  function update(step: "Hint" | "Exit" | { Try: string } | { Save: string }) {
    void coach.guide({ Update: { wait, stage, step } });
  }
  useEffect(() => {
    function dismiss(event: KeyboardEvent) {
      if (event.key === "Escape" && !coach.reading) update("Exit");
    }
    document.addEventListener("keydown", dismiss);
    return () => document.removeEventListener("keydown", dismiss);
  });
  return (
    <>
      <h3 ref={heading} tabIndex={-1}>
        {t.title} · {t.why}
      </h3>
      <div className="formats">
        <button onClick={() => flip(!black)}>{text.flipBoard}</button>
        <button disabled={coach.reading} onClick={() => update("Exit")}>
          {t.exit}
        </button>
        {coach.reading && <button onClick={coach.cancel}>{t.cancel}</button>}
      </div>
      {coach.warning && <p role="alert">{coach.warning}</p>}
      {coach.reading && <p role="status">{t.Progress}</p>}
      {feedback ? (
        <>
          <Replay feedback={feedback} black={black} root={question.fen} />
          <form
            onSubmit={(event) => {
              event.preventDefault();
              update({ Save: takeaway });
            }}
          >
            <label>
              {t.takeaway}
              <textarea
                value={takeaway}
                maxLength={4096}
                onChange={(e) => setTakeaway(e.target.value)}
              />
            </label>
            <p>{t.playerNote}</p>
            <button disabled={coach.reading || !takeaway.trim()}>
              {t.saveTakeaway}
            </button>
          </form>
        </>
      ) : (
        <>
          <p>{t.question}</p>
          {stage < 2 && (
            <button disabled={coach.reading} onClick={() => update("Hint")}>
              {t.reveal}
            </button>
          )}
          {hint && (
            <p role="status">
              {stage === 1 ? t.origin : text.engineChoice}: {hint}
            </p>
          )}
          <Position
            lesson
            view={{ ...view, ...question, black }}
            disabled={coach.reading}
            act={(action) => {
              if (typeof action === "object" && "Play" in action)
                update({ Try: action.Play.uci });
            }}
          />
        </>
      )}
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
      event.target.closest(
        'input,textarea,select,[role="separator"],#mode-coach,#mode-analysis',
      ))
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
  coachPanel,
  result,
  coach,
  view,
  disabled,
  act,
}: Pick<Model, "coach" | "act" | "coachPanel"> & {
  view: WorkspaceView;
  disabled: boolean;
  result: EngineResult | null;
}) {
  const preview = coach.active;
  return (
    <>
      <Position
        chat={coachPanel}
        result={preview ? null : result}
        view={view}
        disabled={disabled}
        act={act}
        arrow={preview && (preview.frame ?? preview.card).uci}
        overlay={<Playback model={coach} />}
      />
    </>
  );
}

function useEvidence(view: WorkspaceView | null) {
  const [evidence, setEvidence] = useState<{
    revision: string;
    result: EngineResult | null;
    computing: boolean;
  }>();
  const result =
    evidence && evidence.revision === view?.revision ? evidence.result : null;
  return {
    result,
    computing:
      !!evidence && evidence.revision === view?.revision && evidence.computing,
    setResult: (result: EngineResult | null, computing = false) => {
      if (view) setEvidence({ revision: view.revision, result, computing });
    },
  };
}

function EmptyBoard({
  state,
  pending,
  unavailable,
  refresh,
}: Pick<Model, "state" | "pending" | "unavailable" | "refresh">) {
  if (pending) return <p role="status">{text.loading}</p>;
  if (unavailable)
    return (
      <div>
        <p role="alert">{text.boardLoadFailed}</p>
        <button type="button" onClick={refresh}>
          {text.retryBoard}
        </button>
      </div>
    );
  return state.notice === "Ready" ? null : (
    <p role="alert">{notices[state.notice]}</p>
  );
}

function canEvaluate(
  coach: Model["coach"],
  active: boolean,
  unavailable: boolean,
) {
  return (
    active && !unavailable && !coach.active && !coach.reading && !coach.lesson
  );
}

export function Board({
  active = true,
  coachPanel,
  secondaryActions,
  state,
  pending,
  unavailable,
  act,
  refresh,
  coach,
}: Model) {
  const view = state.view;
  const evidence = useEvidence(view);
  const workspace = useSourceScroll(view);
  const wasGuided = useRef(false);
  useLayoutEffect(() => {
    if (wasGuided.current && !coach.lesson) workspace.current?.focus();
    wasGuided.current = !!coach.lesson;
  }, [coach.lesson, workspace]);
  if (!view)
    return <EmptyBoard {...{ state, pending, unavailable, refresh }} />;
  const disabled = pending || unavailable;
  return (
    <section
      ref={workspace}
      className={coach.lesson ? "workspace" : "workspace opened"}
      aria-label={text.boardWorkspace}
      tabIndex={0}
      aria-busy={pending}
      onKeyDown={(event) => {
        if (!coach.lesson) boardKeys(event, disabled, act);
      }}
    >
      <div className="board-column">
        {coach.lesson ? (
          <Guided view={view} coach={coach} question={coach.lesson} />
        ) : (
          <>
            {state.notice !== "Ready" && (
              <p role="alert">{notices[state.notice]}</p>
            )}
            {pending && (
              <p className="sr-only" role="status">
                {text.loading}
              </p>
            )}
            {unavailable && (
              <div>
                <p role="alert">{text.boardUnavailable}</p>
                <button type="button" disabled={pending} onClick={refresh}>
                  {text.retryBoard}
                </button>
              </div>
            )}
            <CurrentPosition
              coachPanel={coachPanel}
              result={evidence.result}
              coach={coach}
              view={view}
              disabled={disabled}
              act={act}
            />
            {secondaryActions}
            <fieldset disabled={disabled}>
              <Source view={view} act={act} />
            </fieldset>
          </>
        )}
      </div>
      <div hidden={!!coach.lesson}>
        <Rail
          evaluation={
            <Evaluation
              disabled={disabled}
              play={(moves) => act({ PlayLine: { moves } })}
              fen={view.fen}
              result={coach.active ? null : evidence.result}
              computing={evidence.computing}
            />
          }
          view={view}
          guided={!!coach.lesson}
          disabled={disabled}
          act={act}
          suggestion={coach.active?.card.san}
        >
          <div hidden={view.temporary}>
            <EngineDetails>
              <Analysis
                {...evidence}
                showControls={!view.temporary && !coach.lesson}
                automaticAllowed={canEvaluate(coach, active, unavailable)}
                guide={(node, checkpoint) =>
                  void coach.guide({
                    Start: { node, checkpoint, record: view.record },
                  })
                }
                revision={view.revision}
                disabled={coach.reading}
                jump={(node) => {
                  act({ Select: { node } });
                  workspace.current?.focus();
                }}
              />
            </EngineDetails>
          </div>
        </Rail>
      </div>
    </section>
  );
}
