import { useEffect, useEffectEvent, useRef, useState } from "react";
import { Settings } from "lucide-react";
import { figurine } from "./Moves";
import { text } from "../../shared/i18n";
import { useStockfish } from "../../features/stockfish";
import {
  stockfish,
  type EngineResult,
  type MoveReport,
  type ReviewPass,
} from "../../shared/ipc";
import { Review } from "./Review";

const notices = {
  Selected: text.engineSelected,
  Cancelled: text.engineCancelled,
  Busy: text.engineBusy,
  Stale: text.engineStale,
  Reselect: text.engineSelectAgain,
  Terminal: text.engineTerminal,
  Failed: text.engineFailed,
};

type Run = Extract<EngineResult, { Complete: unknown }>["Complete"];
const lineCount = 5;

function scoreText(score: Run["lines"][number]["score"], white: boolean) {
  const sign = white ? 1 : -1;
  if ("Mate" in score) return `#${sign * score.Mate}`;
  const cp = sign * score.Cp;
  return `${cp > 0 ? "+" : ""}${(cp / 100).toFixed(2).replace(/0$/, "")}`;
}

function notation(san: string[], white: boolean, move: number) {
  return san.map((token, index) => {
    const ply = index + Number(!white);
    if (ply % 2 === 0) return `${move + ply / 2}. ${token}`;
    return index === 0 ? `${move}... ${token}` : token;
  });
}

type PlayLine = { disabled: boolean; play: (moves: string[]) => void };
function Lines({
  run,
  move,
  play,
  disabled,
}: { run: Run; move: number } & PlayLine) {
  return (
    <ol className="engine-lines" aria-label={text.engineLines}>
      {run.lines.slice(0, lineCount).map((line) => {
        const moves = notation(line.san, run.white, move);
        return (
          <li key={line.moves[0]}>
            <b>{scoreText(line.score, run.white)}</b>
            <span>
              {moves.map((token, index) => (
                <button
                  key={index}
                  type="button"
                  disabled={disabled}
                  aria-label={`${text.playThrough}: ${token}`}
                  onClick={() => play(line.moves.slice(0, index + 1))}
                >
                  {index > 0 && " "}
                  {figurine(token)}
                </button>
              ))}
            </span>
          </li>
        );
      })}
    </ol>
  );
}

function EngineStatus({
  run,
  computing,
}: {
  run: Run | null;
  computing?: boolean;
}) {
  const score = run?.lines[0]?.score;
  return (
    <>
      <output aria-label={text.evaluation} title={text.whiteScore}>
        {run && score ? scoreText(score, run.white) : "—"}
      </output>
      <div className="engine-info">
        <b>{run?.name || "Stockfish"}</b>
        {computing ? (
          <span role="status">{text.evaluating}</span>
        ) : (
          run && (
            <span>
              {text.depth} {run.depth}
            </span>
          )
        )}
      </div>
    </>
  );
}

export function Evaluation({
  disabled,
  play,
  result,
  computing,
  fen,
}: {
  result: EngineResult | null;
  computing?: boolean;
  fen: string;
} & PlayLine) {
  const engine = useStockfish();
  const { automatic, ready } = engine;
  const run =
    result && typeof result === "object" && "Complete" in result
      ? result.Complete
      : null;
  const message = typeof result === "string" ? notices[result] : null;
  return (
    <div className="evaluation" data-active={automatic}>
      <div className="engine-bar">
        <button
          type="button"
          role="switch"
          aria-label={text.autoEvaluation}
          title={text.autoEvaluation}
          aria-checked={automatic}
          onClick={() => {
            engine.setAutomatic(!automatic);
            if (!automatic && !ready) engine.openSettings();
          }}
        />
        <EngineStatus run={run} computing={computing} />
        <button
          type="button"
          onClick={engine.openSettings}
          aria-label={text.engineSettings}
          title={text.engineSettings}
        >
          <Settings aria-hidden />
        </button>
      </div>
      {automatic && !ready && (
        <button onClick={engine.openSettings}>{text.configureEngine}</button>
      )}
      {automatic && message && ready && <p role="status">{message}</p>}
      {run && (
        <Lines
          disabled={disabled}
          play={play}
          run={run}
          move={Number(fen.split(" ")[5])}
        />
      )}
    </div>
  );
}

function Evidence({ result }: { result: EngineResult }) {
  if (typeof result === "string")
    return (
      <p role={result === "Failed" ? "alert" : "status"}>{notices[result]}</p>
    );
  if (!("Complete" in result)) return null;
  const run = result.Complete;
  return (
    <div role="status">
      <p>
        {run.name} {run.id && `· #${run.id}`} {run.cached && text.cached}
      </p>
      <p>
        {text.nodes}: {run.nodes}
      </p>
    </div>
  );
}

function cancel(revision: string, target: string) {
  void stockfish(revision, crypto.randomUUID(), { Cancel: { target } }).catch(
    () => undefined,
  );
}

// A cancelled UCI job can still be draining when the next position arrives.
async function search(
  revision: string,
  request: string,
  action: Parameters<typeof stockfish>[2],
  retryBusy: () => boolean,
) {
  for (let attempt = 0; ; attempt++) {
    const reply = await stockfish(revision, request, action).catch(
      () => "Failed" as const,
    );
    if (reply !== "Busy" || attempt >= 4 || !retryBusy()) return reply;
    await new Promise((resolve) =>
      window.setTimeout(resolve, 100 * (attempt + 1)),
    );
    if (!retryBusy()) return "Cancelled" as const;
  }
}

interface Props {
  result: EngineResult | null;
  setResult: (result: EngineResult | null, computing?: boolean) => void;
  automaticAllowed: boolean;
  showControls: boolean;
  guide: (node: string, checkpoint: string) => void;
  jump: (node: string) => void;
  revision: string;
  disabled: boolean;
}
export function Analysis(props: Props) {
  return <Panel key={props.revision} {...props} />;
}

function useAutomatic(allowed: boolean, start: () => void, stop: () => void) {
  const engine = useStockfish();
  const automatic = engine.automatic && engine.ready && allowed;
  const startAuto = useEffectEvent(start);
  const stopAuto = useEffectEvent(stop);
  useEffect(() => {
    if (!automatic) return;
    const timer = window.setTimeout(startAuto, 160);
    return () => {
      window.clearTimeout(timer);
      stopAuto();
    };
  }, [automatic]);
}

function Panel({
  automaticAllowed,
  showControls,
  result,
  setResult,
  guide,
  jump,
  revision,
  disabled,
}: Props) {
  const engine = useStockfish();
  const { ready } = engine;
  const [pending, setPending] = useState<"search" | "other" | null>(null);
  const [report, setReport] = useState<MoveReport | null>(null);
  const [reviewing, setReviewing] = useState(false);
  const running = useRef("");
  const autoRequest = useRef("");
  const locked = disabled || pending !== null;
  useEffect(
    () => () => {
      if (running.current) cancel(revision, running.current);
      running.current = "";
    },
    [revision],
  );

  useAutomatic(
    automaticAllowed,
    () => {
      const completedAuto =
        autoRequest.current && result && typeof result === "object";
      if (!running.current && !completedAuto) run(null, true);
    },
    () => {
      if (!autoRequest.current || running.current !== autoRequest.current)
        return;
      cancel(revision, autoRequest.current);
      running.current = "";
      setPending(null);
      setResult(null);
    },
  );

  function run(pass: ReviewPass | null, auto = false) {
    if (ready)
      void submit(
        {
          Analyze: {
            pass,
            selection: engine.selection,
            ...engine.budget,
            multipv: auto ? lineCount : engine.budget.multipv,
          },
        },
        auto,
      );
  }

  async function submit(
    action: Extract<
      Parameters<typeof stockfish>[2],
      "Report" | { Analyze: unknown }
    >,
    auto = false,
  ) {
    if (pending || disabled) return;
    setPending(action === "Report" ? "other" : "search");
    setReviewing(action === "Report" || action.Analyze.pass !== null);
    setResult(null, auto);
    const request = crypto.randomUUID();
    running.current = request;
    autoRequest.current = auto ? request : "";
    const reply = await search(
      revision,
      request,
      action,
      () => auto && running.current === request,
    );
    if (running.current !== request) return;
    running.current = "";
    if (reply === "Reselect") engine.select("");
    if (typeof reply === "object" && "Report" in reply) setReport(reply.Report);
    else setResult(reply);
    setPending(null);
  }
  if (!showControls) return null;
  return (
    <section className="engine">
      <fieldset disabled={locked}>
        <legend>Stockfish</legend>
        {ready ? (
          <button type="button" onClick={() => run(null)}>
            {result === "Failed" && !reviewing ? text.again : text.analyze}
          </button>
        ) : (
          <button type="button" onClick={engine.openSettings}>
            {text.configureEngine}
          </button>
        )}
      </fieldset>
      {pending && <p role="status">{text.loading}</p>}
      {pending === "search" && (
        <button type="button" onClick={() => cancel(revision, running.current)}>
          {text.stopEngine}
        </button>
      )}
      {result && <Evidence result={result} />}
      <fieldset disabled={locked}>
        <legend>{text.review}</legend>
        <p>{text.reviewHelp}</p>
        <div className="formats">
          <button type="button" onClick={() => void submit("Report")}>
            {text.loadReview}
          </button>
          {ready && (
            <>
              <button type="button" onClick={() => run("Quick")}>
                {text.quick}
              </button>
              <button type="button" onClick={() => run("Deep")}>
                {text.deep}
              </button>
            </>
          )}
        </div>
        {report && (
          <Review
            guide={guide}
            revision={revision}
            locked={locked}
            report={report}
            jump={jump}
            refresh={ready ? (node) => run({ Refresh: { node } }) : null}
          />
        )}
      </fieldset>
    </section>
  );
}
