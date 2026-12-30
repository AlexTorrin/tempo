import { useRef, useState } from "react";
import { models as m, text } from "../../shared/i18n";
import {
  modelSettings,
  type ModelAction,
  type ModelReply,
} from "../../shared/ipc";

type Send = (action: ModelAction) => void;
type Panel = { send: Send; reply: ModelReply };
const clearForm = new Set<ModelAction>(["Stop", "Forget"]);
const tasks = [m.explain, m.summary];
function usd(value: string) {
  const digits = value.padStart(10, "0");
  return `$${digits.slice(0, -9)}.${digits.slice(-9)}`;
}

export function Models({ offline }: { offline: boolean }) {
  const [reply, setReply] = useState<ModelReply>();
  const [pending, setPending] = useState(false);
  const [failed, setFailed] = useState(false);
  const [form, resetForm] = useState(0);
  const latest = useRef(0);
  const send: Send = (action) => {
    const id = ++latest.current;
    if (clearForm.has(action)) resetForm(id);
    setPending(true);
    setFailed(false);
    void modelSettings(reply?.revision ?? "0", action).then(
      (result) => {
        if (id !== latest.current) return;
        setReply(result);
        setPending(false);
      },
      () => {
        if (id === latest.current) {
          setFailed(true);
          setPending(false);
          setReply(undefined);
        }
      },
    );
  };
  return (
    <section className="backups models">
      {!reply && (
        <button disabled={pending} onClick={() => send("Read")}>
          {failed ? text.retry : m.open}
        </button>
      )}
      {failed && <p role="alert">{m.Failed}</p>}
      {pending && <p role="status">{text.loading}</p>}
      {(pending || reply || failed) && (
        <button onClick={() => send("Stop")}>{m.stop}</button>
      )}
      {reply && (
        <fieldset disabled={pending}>
          <legend>{m.open}</legend>
          {!pending && <Feedback reply={reply} />}
          <div hidden={!!reply.preview}>
            <Local reply={reply} send={send} />
          </div>
          <h3>{m.cloud}</h3>
          {offline && <p>{m.Offline}</p>}
          {reply.remaining === null ? (
            <Funding key={form} send={send} />
          ) : (
            <Cloud reply={reply} send={send} offline={offline} />
          )}
          <button onClick={() => send("Forget")}>{m.forget}</button>
        </fieldset>
      )}
    </section>
  );
}
function Feedback({ reply: r }: { reply: ModelReply }) {
  const ok = [
    "Ready",
    "Found",
    "Tested",
    "Stopped",
    "Forgotten",
    "Funded",
    "Cancelled",
  ].includes(r.status);
  return (
    <div role={ok ? "status" : "alert"}>
      {m[r.status]} {r.status === "Found" && r.models.length}
      {r.attempts > 0 && (
        <p>
          {r.elapsed} {m.ms} · {m.attempts}: {r.attempts} · {m.tokens}:{" "}
          {r.tokens ?? "—"} {r.estimate && `${m.estimate}: ${usd(r.estimate)}`}
        </p>
      )}
    </div>
  );
}
function Local({ reply, send }: Panel) {
  const [address, setAddress] = useState("127.0.0.1:1234");
  const [model, setModel] = useState("");
  const [summary, setSummary] = useState(false);
  const [limit, setLimit] = useState("256");
  const [source, setSource] = useState("");
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        send({ Probe: { address, model, summary, limit: Number(limit) } });
      }}
    >
      <h3>{m.local}</h3>
      {reply.local.map(
        (v, i) =>
          v && (
            <p key={tasks[i]}>
              {tasks[i]}: {v.model} · {v.address} · {v.mode} · {v.limit}
            </p>
          ),
      )}
      <label>
        {m.address}
        <input
          required
          value={address}
          onChange={(e) => setAddress(e.target.value)}
        />
      </label>
      <button
        type="button"
        onClick={() => {
          setSource(address);
          send({ Discover: { address } });
        }}
      >
        {m.discover}
      </button>
      {source === address && reply.models.length > 0 && (
        <label>
          {m.choose}
          <select value={model} onChange={(e) => setModel(e.target.value)}>
            <option value="">—</option>
            {reply.models.map((id) => (
              <option key={id}>{id}</option>
            ))}
          </select>
        </label>
      )}
      <label>
        {m.manual}
        <input
          required
          maxLength={256}
          value={model}
          onChange={(e) => setModel(e.target.value)}
        />
      </label>
      <label>
        {m.limit}
        <input
          required
          type="number"
          min="1"
          max="1024"
          value={limit}
          onChange={(e) => setLimit(e.target.value)}
        />
      </label>
      {tasks.map((task, i) => (
        <label key={task}>
          <input
            name="task"
            type="radio"
            checked={summary === !!i}
            onChange={() => setSummary(!!i)}
          />
          {task}
        </label>
      ))}
      <button>{m.test}</button>
    </form>
  );
}
function fieldValue(data: FormData, name: string) {
  const value = data.get(name);
  return typeof value === "string" ? value : "";
}
function route(data: FormData, prefix: string) {
  const model = fieldValue(data, prefix);
  const number = (field: string) => Number(data.get(prefix + field));
  return model
    ? {
        model,
        input: number("input"),
        output: number("output"),
        window: number("window"),
        limit: number("limit"),
      }
    : null;
}
function Funding({ send }: { send: Send }) {
  return (
    <form
      autoComplete="off"
      onSubmit={(e) => {
        e.preventDefault();
        const data = new FormData(e.currentTarget);
        const secret = e.currentTarget.querySelector("input[type=password]");
        if (secret instanceof HTMLInputElement) secret.value = "";
        send({
          Fund: {
            explain: route(data, "0"),
            summary: route(data, "1"),
            cents: Number(data.get("cap")),
            key: fieldValue(data, "key") || null,
            save: data.has("save"),
          },
        });
      }}
    >
      <p>{m.warning}</p>
      {tasks.map((task, i) => (
        <fieldset key={task}>
          <legend>{task}</legend>
          <label>
            {m.model}
            <input name={String(i)} maxLength={256} />
          </label>
          {(["input", "output", "window", "limit"] as const).map((field) => (
            <label key={field}>
              {m[field]}
              <input
                name={i + field}
                type="number"
                min="1"
                max={field === "limit" ? 1024 : 4294967295}
                defaultValue={field === "limit" ? 256 : undefined}
              />
            </label>
          ))}
        </fieldset>
      ))}
      <label>
        {m.cap}
        <input required name="cap" type="number" min="1" max="4294967295" />
      </label>
      <label>
        {m.key}
        <input
          type="password"
          name="key"
          maxLength={512}
          autoComplete="new-password"
        />
      </label>
      <label>
        <input type="checkbox" name="save" />
        {m.save}
      </label>
      <button>{m.fund}</button>
    </form>
  );
}
function Cloud({ reply: r, send, offline }: Panel & { offline: boolean }) {
  return (
    <>
      <p>
        {m.remaining}: {usd(r.remaining ?? "0")}
      </p>
      {r.preview ? (
        <>
          <p>{m.purpose}</p>
          <code dir="ltr">{r.preview.body}</code>
          <p>
            {m.maximum}: {usd(r.preview.maximum)}
          </p>
          <button onClick={() => send("Read")}>{m.cancel}</button>
          <button disabled={offline} onClick={() => send("Approve")}>
            {m.approve}
          </button>
        </>
      ) : (
        <>
          <label>
            <input
              type="checkbox"
              checked={r.background}
              onChange={(e) => send({ Background: e.target.checked })}
            />
            {m.background}
          </label>
          {r.cloud.map(
            (id, i) =>
              id && (
                <button
                  key={tasks[i]}
                  disabled={offline}
                  onClick={() => send({ Preview: !!i })}
                >
                  {m.preview} · {tasks[i]}: {id}
                </button>
              ),
          )}
        </>
      )}
    </>
  );
}
