import { createContext, useContext, useState, type ReactNode } from "react";
import { text } from "../../shared/i18n";
import { stockfish } from "../../shared/ipc";

const limits = [
  ["threads", text.threads, 16],
  ["hash", text.hash, 512],
  ["multipv", text.variations, 8],
  ["nodes", text.nodes, 100000000],
] as const;

const defaults = { threads: "1", hash: "16", multipv: "1", nodes: "20000" };

function useSession(openSettings: () => void, restored = "") {
  const [values, setValues] = useState(defaults);
  const [selection = restored, select] = useState<string>();
  const [automatic, setAutomatic] = useState(false);
  const [pending, setPending] = useState(false);
  const [notice, setNotice] = useState("");
  const budget = {
    threads: Number(values.threads),
    hash: Number(values.hash),
    multipv: Number(values.multipv),
    nodes: Number(values.nodes),
  };
  const valid = limits.every(
    ([name, , max]) =>
      Number.isInteger(budget[name]) &&
      budget[name] >= 1 &&
      budget[name] <= max,
  );
  async function choose(revision: string) {
    if (pending) return;
    setPending(true);
    setNotice("");
    const request = crypto.randomUUID();
    const reply = await stockfish(revision, request, {
      Select: { english: document.documentElement.lang === "en" },
    }).catch(() => "Failed" as const);
    if (reply === "Selected") select(request);
    else if (reply === "Cancelled") setNotice(text.engineCancelled);
    else if (reply === "Busy") setNotice(text.engineBusy);
    else if (reply === "Stale") setNotice(text.engineStale);
    else setNotice(text.engineSelectAgain);
    setPending(false);
  }
  return {
    automatic,
    setAutomatic,
    ready: Boolean(selection) && valid && !pending,
    values,
    setValues,
    selection,
    select,
    pending,
    notice,
    budget,
    valid,
    choose,
    openSettings,
  };
}

const Session = createContext<ReturnType<typeof useSession> | null>(null);

export function StockfishSession({
  restored,
  children,
  openSettings,
}: {
  restored?: string;
  children: ReactNode;
  openSettings: () => void;
}) {
  const session = useSession(openSettings, restored);
  return <Session.Provider value={session}>{children}</Session.Provider>;
}

export function useStockfish() {
  const session = useContext(Session);
  if (!session) throw new Error("Missing Stockfish session");
  return session;
}

export function StockfishSettings({
  revision,
  disabled,
}: {
  revision?: string;
  disabled: boolean;
}) {
  const { values, setValues, selection, pending, notice, choose, valid } =
    useStockfish();
  return (
    <section
      className="backups stockfish-settings"
      aria-labelledby="stockfish-title"
    >
      <h2 id="stockfish-title">Stockfish</h2>
      <button
        type="button"
        disabled={!revision || pending || disabled}
        onClick={() => revision && void choose(revision)}
      >
        {text.selectEngine}
      </button>
      {pending ? (
        <span role="status">{text.loading}</span>
      ) : (
        selection && <span role="status">{text.engineSelected}</span>
      )}
      {notice && <span role="status">{notice}</span>}
      <div className="limits">
        {limits.map(([name, label, max]) => (
          <label key={name}>
            {label}
            <input
              name={name}
              type="number"
              required
              min={1}
              max={max}
              value={values[name]}
              onChange={(event) =>
                setValues({ ...values, [name]: event.target.value })
              }
            />
          </label>
        ))}
      </div>
      {!valid && <span role="alert">{text.invalidLimits}</span>}
      <span>{text.limitHint}</span>
    </section>
  );
}
