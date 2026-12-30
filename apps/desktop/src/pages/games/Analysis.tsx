import { useEffect, useRef, useState } from "react";
import { text } from "../../shared/i18n";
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

const limits = [
  ["threads", text.threads, 1, 16],
  ["hash", text.hash, 16, 512],
  ["multipv", text.variations, 1, 8],
  ["nodes", text.nodes, 20000, 100000000],
] as const;

function cancel(revision: string, target: string) {
  void stockfish(revision, crypto.randomUUID(), { Cancel: { target } }).catch(
    () => undefined,
  );
}

interface Props {
  guide: (node: string, checkpoint: string) => void;
  guided: boolean;
  jump: (node: string) => void;
  revision: string;
  disabled: boolean;
}
export function Analysis({ revision, disabled, jump, guide, guided }: Props) {
  const [selection, setSelection] = useState("");
  return (
    <Panel
      key={revision}
      guide={guide}
      guided={guided}
      jump={jump}
      revision={revision}
      disabled={disabled}
      selection={selection}
      select={setSelection}
    />
  );
}

function Panel({
  guide,
  guided,
  jump,
  revision,
  disabled,
  selection,
  select,
}: Props & { selection: string; select: (id: string) => void }) {
  const [result, setResult] = useState<EngineResult | null>(null);
  const [pending, setPending] = useState<"search" | "other" | null>(null);
  const [report, setReport] = useState<MoveReport | null>(null);
  const [reviewing, setReviewing] = useState(false);
  const form = useRef<HTMLFormElement>(null);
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
    if (selection && form.current?.reportValidity())
      void submit(new FormData(form.current), pass);
  }

  function actionFor(
    data: FormData | "Report" | undefined,
    pass: ReviewPass | null,
  ) {
    if (data === "Report") return data;
    if (!data)
      return { Select: { english: document.documentElement.lang === "en" } };
    return {
      Analyze: {
        pass,
        selection,
        threads: Number(data.get("threads")),
        hash: Number(data.get("hash")),
        nodes: Number(data.get("nodes")),
        multipv: Number(data.get("multipv")),
      },
    };
  }

  async function submit(
    data?: FormData | "Report",
    pass: ReviewPass | null = null,
  ) {
    if (pending || disabled) return;
    setPending(data instanceof FormData ? "search" : "other");
    setReviewing(data === "Report" || pass !== null);
    setResult(null);
    const request = crypto.randomUUID();
    running.current = request;
    const action = actionFor(data, pass);
    const reply = await stockfish(revision, request, action).catch(
      () => "Failed" as const,
    );
    if (running.current !== request) return;
    running.current = "";
    if (reply === "Selected") select(request);
    if (reply === "Reselect") select("");
    if (typeof reply === "object" && "Report" in reply) setReport(reply.Report);
    else setResult(reply);
    setPending(null);
  }
  if (guided) return null;
  return (
    <form
      ref={form}
      className="engine"
      onSubmit={(event) => {
        event.preventDefault();
        run(null);
      }}
      onChange={() => setResult(null)}
    >
      <fieldset disabled={locked}>
        <legend>Stockfish</legend>
        <button type="button" onClick={() => void submit()}>
          {text.selectEngine}
        </button>
        {selection && (
          <>
            <div className="limits">
              {limits.map(([name, label, value, max]) => (
                <label key={name}>
                  {label}
                  <input
                    name={name}
                    type="number"
                    required
                    min={1}
                    max={max}
                    defaultValue={value}
                  />
                </label>
              ))}
            </div>
            <button type="submit">
              {result === "Failed" && !reviewing ? text.again : text.analyze}
            </button>
          </>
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
          {selection && (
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
            refresh={selection ? (node) => run({ Refresh: { node } }) : null}
          />
        )}
      </fieldset>
    </form>
  );
}
