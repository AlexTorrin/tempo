import { useEffect, useRef, useState } from "react";
import { text } from "../../shared/i18n";
import { stockfish, type EngineResult } from "../../shared/ipc";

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
  revision: string;
  disabled: boolean;
}
export function Analysis({ revision, disabled }: Props) {
  const [selection, setSelection] = useState("");
  return (
    <Panel
      key={revision}
      revision={revision}
      disabled={disabled}
      selection={selection}
      select={setSelection}
    />
  );
}

function Panel({
  revision,
  disabled,
  selection,
  select,
}: Props & { selection: string; select: (id: string) => void }) {
  const [result, setResult] = useState<EngineResult | null>(null);
  const [pending, setPending] = useState(false);
  const running = useRef("");
  useEffect(
    () => () => {
      if (running.current) cancel(revision, running.current);
      running.current = "";
    },
    [revision],
  );

  async function submit(data?: FormData) {
    if (pending || disabled) return;
    setPending(true);
    setResult(null);
    const request = crypto.randomUUID();
    running.current = request;
    const action = data
      ? {
          Analyze: {
            selection,
            threads: Number(data.get("threads")),
            hash: Number(data.get("hash")),
            nodes: Number(data.get("nodes")),
            multipv: Number(data.get("multipv")),
          },
        }
      : { Select: { english: document.documentElement.lang === "en" } };
    const reply = await stockfish(revision, request, action).catch(
      () => "Failed" as const,
    );
    if (running.current !== request) return;
    running.current = "";
    if (reply === "Selected") select(request);
    if (reply === "Reselect") select("");
    setResult(reply);
    setPending(false);
  }
  return (
    <form
      className="engine"
      onSubmit={(event) => {
        event.preventDefault();
        if (selection) void submit(new FormData(event.currentTarget));
      }}
      onChange={() => setResult(null)}
    >
      <fieldset disabled={disabled || pending}>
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
              {result === "Failed" ? text.again : text.analyze}
            </button>
          </>
        )}
      </fieldset>
      {pending && (
        <>
          <p role="status">{text.loading}</p>
          <button
            type="button"
            onClick={() => cancel(revision, running.current)}
          >
            {text.stopEngine}
          </button>
        </>
      )}
      {result && <Evidence result={result} />}
    </form>
  );
}
