import { useEffect, useRef, useState } from "react";
import { memories as t, text } from "../../shared/i18n";
import {
  memorySettings,
  type MemoryAction,
  type MemoryReply,
  type MemoryScope,
  type WorkspaceView,
} from "../../shared/ipc";

type Query = Parameters<typeof memorySettings>[1];
type Row = MemoryReply["entries"][number];
type Style = MemoryReply["style"];
type Send = (action: MemoryAction, query?: Query) => void;
type Props = { view: WorkspaceView | null; refresh: () => void };
const initial: Query = { scope: "Profile", phrase: null, offset: 0 };
const scopes: MemoryScope[] = ["Profile", "Chess", "Teaching", "Dialogue"];
const tones: Style["preset"][] = ["Socratic", "Friendly", "Strict", "Adaptive"];
const bytes = (value: string) => new TextEncoder().encode(value).length;

function Editor({
  label,
  draft,
  change,
  limit,
}: {
  label: string;
  draft: string;
  change: (value: string) => void;
  limit: number;
}) {
  const size = bytes(draft);
  return (
    <>
      <label>
        {label}
        <textarea
          rows={3}
          value={draft}
          aria-invalid={size > limit}
          onChange={(e) => change(e.target.value)}
        />
      </label>
      <span className={size > limit ? "rejected" : undefined}>
        {size} / {limit} {t.bytes}
      </span>
    </>
  );
}

function Persona({ saved, send }: { saved: Style; send: Send }) {
  const [preset, setPreset] = useState(saved.preset);
  const [prompt, setPrompt] = useState(saved.prompt);
  return (
    <fieldset>
      <legend>
        {t.style} · {t[saved.preset]}
      </legend>
      <label>
        {t.preset}
        <select
          value={preset}
          onChange={(e) => setPreset(tones[e.target.selectedIndex])}
        >
          {tones.map((tone) => (
            <option key={tone} value={tone}>
              {t[tone]}
            </option>
          ))}
        </select>
      </label>
      <Editor label={t.prompt} draft={prompt} change={setPrompt} limit={1024} />
      <p>{t.styleHelp}</p>
      <div>
        {t.preview} · {t.samples[preset]}
        <bdi>{prompt}</bdi>
      </div>
      <button
        disabled={bytes(prompt) > 1024}
        onClick={() => send({ SetStyle: { preset, prompt: prompt.trim() } })}
      >
        {t.saveStyle}
      </button>
      <button onClick={() => send("Reset")}>{t.reset}</button>
    </fieldset>
  );
}

function Search({ query, send }: { query: Query; send: Send }) {
  const [phrase, setPhrase] = useState(query.phrase ?? "");
  const long = bytes(phrase) > 256;
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (!long)
          send("Read", { ...query, phrase: phrase.trim() || null, offset: 0 });
      }}
    >
      <label>
        {t.scope}
        <select
          value={query.scope}
          onChange={(e) =>
            send("Read", { ...initial, scope: scopes[e.target.selectedIndex] })
          }
        >
          {scopes.map((scope) => (
            <option key={scope} value={scope}>
              {t[scope]}
            </option>
          ))}
        </select>
      </label>
      <label>
        {t.phrase}
        <input
          value={phrase}
          aria-invalid={long}
          onChange={(e) => setPhrase(e.target.value)}
        />
      </label>
      {long && (
        <p role="alert">
          {bytes(phrase)} / 256 {t.bytes}
        </p>
      )}
      <button disabled={long}>{t.search}</button>
    </form>
  );
}

function NewNote({
  scope,
  view,
  send,
}: {
  scope: MemoryScope;
  view: Props["view"];
  send: Send;
}) {
  const [draft, setDraft] = useState("");
  const [link, setLink] = useState(scope === "Chess");
  const source = view?.node.startsWith("s:")
    ? { game: view.game, record: view.record, node: view.node }
    : null;
  if (scope === "Chess" && !source) return <p>{t.needsSource}</p>;
  return (
    <fieldset>
      <Editor label={t.newNote} draft={draft} change={setDraft} limit={4096} />
      {source && (
        <label>
          <input
            type="checkbox"
            checked={link}
            disabled={scope === "Chess"}
            onChange={(e) => setLink(e.target.checked)}
          />
          {t.link} · {source.game} / {source.record} / {source.node}
        </label>
      )}
      <button
        disabled={!draft.trim() || bytes(draft) > 4096}
        onClick={() =>
          send(
            { Add: { text: draft.trim(), source: link ? source : null } },
            { ...initial, scope },
          )
        }
      >
        {t.add}
      </button>
    </fieldset>
  );
}

function originLabel(origin: Row["origin"]) {
  if (origin === "Player") return t.player;
  if ("Summary" in origin)
    return [t.summary, origin.Summary.join(", ")].join(" · ");
  const { sample, exceptions, confidence } = origin.Pattern;
  return [
    t.pattern,
    t.sample + " " + sample,
    t.exceptions + " " + exceptions,
    t.confidence + " " + confidence + "%",
  ].join(" · ");
}

function Note({ row, send }: { row: Row; send: Send }) {
  const [mode, setMode] = useState<"edit" | "forget" | "view">("view");
  const [draft, setDraft] = useState(row.text);
  const { id, source, origin } = row;
  const editable = origin === "Player" || "Pattern" in origin;
  const date = new Date(Number(row.reviewed) * 1000);
  return (
    <article>
      <h3>
        #{id} · {originLabel(origin)}
      </h3>
      <p>
        {t.reviewed} ·{" "}
        {date.toLocaleDateString(document.documentElement.lang || "ru")}
        {row.stale && " · " + t.stale}
      </p>
      {source && (
        <p>
          {text.game} #{source.game} · {text.sourceRecord} #{source.record} ·{" "}
          {t.position} {source.node}
        </p>
      )}
      <bdi>{row.text}</bdi>
      {mode === "view" ? (
        <div className="formats">
          {editable && (
            <button onClick={() => setMode("edit")}>{t.edit}</button>
          )}
          <button onClick={() => send({ Export: id })}>{t.export}</button>
          <button onClick={() => setMode("forget")}>{t.forget}</button>
        </div>
      ) : (
        <fieldset>
          <p>{t.warning}</p>
          {mode === "edit" ? (
            <>
              <Editor
                label={t.edit}
                draft={draft}
                change={setDraft}
                limit={4096}
              />
              <button
                disabled={!draft.trim() || bytes(draft) > 4096}
                onClick={() => send({ Correct: { id, text: draft.trim() } })}
              >
                {t.save}
              </button>
            </>
          ) : (
            <button data-destructive onClick={() => send({ Forget: id })}>
              {t.confirm}
            </button>
          )}
          <button
            onClick={() => {
              setMode("view");
              setDraft(row.text);
            }}
          >
            {t.cancel}
          </button>
        </fieldset>
      )}
    </article>
  );
}

function Page({
  query,
  result,
  send,
  view,
  versions,
}: {
  query: Query;
  result: MemoryReply;
  versions: { style: number; add: number };
  send: Send;
  view: Props["view"];
}) {
  const { offset, scope } = query;
  return (
    <>
      <Persona
        key={versions.style + "/" + JSON.stringify(result.style)}
        saved={result.style}
        send={send}
      />
      <Search
        key={scope + "/" + (query.phrase ?? "")}
        query={query}
        send={send}
      />
      <NewNote
        key={scope + "/" + versions.add}
        scope={scope}
        view={view}
        send={send}
      />
      {!result.entries.length && <p>{t.empty}</p>}
      {result.entries.map((row) => (
        <Note key={row.id + "/" + result.revision} row={row} send={send} />
      ))}
      {offset > 0 && (
        <button onClick={() => send("Read", { ...query, offset: offset - 50 })}>
          {t.prev}
        </button>
      )}
      {result.more && (
        <button onClick={() => send("Read", { ...query, offset: offset + 50 })}>
          {t.next}
        </button>
      )}
    </>
  );
}

function success(action: MemoryAction, reply: MemoryReply) {
  if (reply.exported) return text.exported + " · " + reply.exported;
  if (action === "Read") return "";
  if (typeof action === "object" && "Forget" in action) return t.removed;
  return t.changed;
}

export function Memories({ view, refresh }: Props) {
  const [query, setQuery] = useState(initial);
  const [result, setResult] = useState<MemoryReply>();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const generation = useRef(0);
  const [versions, setVersions] = useState({ style: 0, add: 0 });

  useEffect(
    () => () => {
      generation.current++;
    },
    [],
  );

  const send: Send = (action, next = query) => {
    const active = ++generation.current;
    setPending(true);
    setError("");
    setNotice("");
    void memorySettings(result?.revision ?? "0", next, action).then(
      (reply) => {
        if (active !== generation.current) return;
        setPending(false);
        if (reply.conflict) {
          setError(t.conflict);
        } else {
          setQuery(next);
          setResult(reply);
          if (action === "Reset")
            setVersions((v) => ({ ...v, style: v.style + 1 }));
          if (typeof action === "object" && "Add" in action)
            setVersions((v) => ({ ...v, add: v.add + 1 }));
          setNotice(success(action, reply));
        }
        if (action !== "Read" && !reply.exported) refresh();
      },
      () => {
        if (active !== generation.current) return;
        setPending(false);
        setError(t.error);
      },
    );
  };
  return (
    <section className="backups models memories" aria-label={t.title}>
      <h2>{t.title}</h2>
      <button disabled={pending} onClick={() => send("Read")}>
        {result || error ? t.refresh : t.open}
      </button>
      {pending && <p role="status">{text.loading}</p>}
      {error && <p role="alert">{error}</p>}
      {notice && <p role="status">{notice}</p>}
      {result && (
        <>
          <p>{t.privacy}</p>
          <fieldset disabled={pending || !!error}>
            <Page
              query={query}
              result={result}
              send={send}
              view={view}
              versions={versions}
            />
          </fieldset>
        </>
      )}
    </section>
  );
}
