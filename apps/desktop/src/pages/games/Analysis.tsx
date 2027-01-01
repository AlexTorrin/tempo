import { useEffect, useEffectEvent, useRef, useState } from "react";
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

function scoreText(result: EngineResult | null) {
  const run =
    result && typeof result === "object" && "Complete" in result
      ? result.Complete
      : null;
  const score = run?.lines[0]?.score;
  if (!run || !score) return text.noEvaluation;
  const value =
    "Mate" in score ? `${text.mate} ${score.Mate}` : `${score.Cp} ${text.cp}`;
  return `${run.white ? text.whiteScore : text.blackScore} · ${value}${run.id ? ` · #${run.id}` : ""}`;
}

export function Evaluation({
  result,
  computing,
}: {
  result: EngineResult | null;
  computing?: boolean;
}) {
  const engine = useStockfish();
  const { automatic, ready } = engine;
  const message =
    automatic && typeof result === "string"
      ? notices[result]
      : scoreText(result);
  return (
    <div className="evaluation">
      {automatic && !ready ? (
        <button onClick={engine.openSettings}>{text.configureEngine}</button>
      ) : (
        <output aria-label={text.evaluation}>
          {computing ? text.evaluating : message}
        </output>
      )}
      <button
        type="button"
        role="switch"
        aria-checked={automatic}
        onClick={() => {
          engine.setAutomatic(!automatic);
          if (!automatic && !ready) engine.openSettings();
        }}
      >
        {text.autoEvaluation}
      </button>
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
        {run.white ? text.whiteScore : text.blackScore} · {text.depth}:{" "}
        {run.depth} · {text.nodes}: {run.nodes}
      </p>
      <ol>
        {run.lines.map(({ moves, score }) => (
          <li key={moves[0]}>
            <b>
              {"Mate" in score
                ? `${text.mate} ${score.Mate}`
                : `${score.Cp} ${text.cp}`}
            </b>{" "}
            · {moves.join(" ")}
          </li>
        ))}
      </ol>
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
      if (!running.current && (!result || typeof result === "string"))
        run(null, true);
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
          Analyze: { pass, selection: engine.selection, ...engine.budget },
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
