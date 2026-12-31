import { useEffect, useRef, useState } from "react";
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

export function Evaluation({ result }: { result: EngineResult | null }) {
  const run =
    result && typeof result === "object" && "Complete" in result
      ? result.Complete
      : null;
  const score = run?.lines[0]?.score;
  return (
    <output className="evaluation" aria-label={text.evaluation}>
      {run && score
        ? `${run.white ? text.whiteScore : text.blackScore} · ${"Mate" in score ? `${text.mate} ${score.Mate}` : `${score.Cp} ${text.cp}`} · #${run.id}`
        : text.noEvaluation}
    </output>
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
        {run.name} · #{run.id} {run.cached && text.cached}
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

interface Props {
  result: EngineResult | null;
  setResult: (result: EngineResult | null) => void;
  guide: (node: string, checkpoint: string) => void;
  guided: boolean;
  jump: (node: string) => void;
  revision: string;
  disabled: boolean;
}
export function Analysis(props: Props) {
  return <Panel key={props.revision} {...props} />;
}

function Panel({
  result,
  setResult,
  guide,
  guided,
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
  const locked = disabled || pending !== null;
  useEffect(
    () => () => {
      if (running.current) cancel(revision, running.current);
      running.current = "";
    },
    [revision],
  );

  function run(pass: ReviewPass | null) {
    if (ready)
      void submit({
        Analyze: { pass, selection: engine.selection, ...engine.budget },
      });
  }

  async function submit(
    action: Extract<
      Parameters<typeof stockfish>[2],
      "Report" | { Analyze: unknown }
    >,
  ) {
    if (pending || disabled) return;
    setPending(action === "Report" ? "other" : "search");
    setReviewing(action === "Report" || action.Analyze.pass !== null);
    setResult(null);
    const request = crypto.randomUUID();
    running.current = request;
    const reply = await stockfish(revision, request, action).catch(
      () => "Failed" as const,
    );
    if (running.current !== request) return;
    running.current = "";
    if (reply === "Reselect") engine.select("");
    if (typeof reply === "object" && "Report" in reply) setReport(reply.Report);
    else setResult(reply);
    setPending(null);
  }
  if (guided) return null;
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
