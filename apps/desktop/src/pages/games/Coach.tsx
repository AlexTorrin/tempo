import { useEffect, useRef, useState } from "react";
import { coach as t, text } from "../../shared/i18n";
import { explanation } from "./Comment";
import {
  coachTurn,
  type CoachAction,
  type CoachReply,
  type LibraryReply,
} from "../../shared/ipc";

type Result = CoachReply["result"];
type Guide = Extract<CoachAction, { Guide: unknown }>["Guide"];
type Lesson = Extract<Result, { Lesson: unknown }>["Lesson"];
type Events = CoachReply["events"];
type Card = Extract<Result, { Card: unknown }>["Card"];
type Frame = Extract<Result, { Frame: unknown }>["Frame"];
type Preview = { card: Card; request: number; frame?: Frame; revision: string };
type Job = ReturnType<typeof coachTurn>;
type Archive = CoachReply["archive"];
type Saved = Extract<Archive, { Saved: unknown }>["Saved"];
type Branches = Extract<Archive, { List: unknown }>["List"];

function description(stage: Events[number]["stage"]) {
  if (typeof stage === "string") return t[stage];
  if ("Tool" in stage) return stage.Tool;
  if ("Nodes" in stage) return `${text.nodes}: ${stage.Nodes}`;
  return `${t.tokens}: ${stage.Tokens ?? "?"}`;
}

function answer(result: Result) {
  if (typeof result === "string") return t[result];
  if ("Lesson" in result) return t.question;
  if ("Takeaway" in result) return `${t.takeawaySaved} #${result.Takeaway}`;
  if ("Examples" in result) return t.examples;
  if ("Opened" in result) {
    const date = new Date(Number(result.Opened.utc) * 1000);
    return `${result.Opened.white ? t.white : t.black} · ${date.toLocaleString(document.documentElement.lang || "ru")}`;
  }
  if ("Frame" in result) return result.Frame.san;
  const { compare, predict, san, run } = result.Card;
  const prompt =
    compare === null
      ? t.Fallback
      : `${compare ? t.compare : t.trace} ${predict ? t.predict : t.change}`;
  return `${t.line} #${run} · ${san}. ${prompt}`;
}

export function useCoach(
  revision: string,
  library: string,
  refresh: () => void,
) {
  const [account, setAccount] = useState("");
  const [events, setEvents] = useState<Events>([]);
  const [dialogue, setDialogue] = useState<string[]>([]);
  const [preview, setPreview] = useState<Preview>();
  const [exercise, setExercise] = useState<{
    lesson: Lesson;
    revision: string;
  }>();
  const lesson = exercise?.revision === revision ? exercise.lesson : undefined;
  const [busy, setBusy] = useState(false);
  const [reading, setReading] = useState(false);
  const [saved, setSaved] = useState<Saved>();
  const [branches, setBranches] = useState<Branches>();
  const [warning, setWarning] = useState("");
  const [examples, setExamples] =
    useState<Extract<Result, { Examples: unknown }>["Examples"]>();
  const current = useRef<Job | null>(null);
  const progressTimer = useRef<number | undefined>(undefined);
  const cancelled = useRef(false);
  const opener = useRef<HTMLElement | null>(null);
  const returnFocus = useRef(false);
  const active = preview?.revision === revision ? preview : undefined;
  useEffect(() => {
    if (returnFocus.current && !active && !busy) {
      returnFocus.current = false;
      opener.current?.focus();
    }
  }, [active, busy]);

  function reset() {
    returnFocus.current = false;
    window.clearInterval(progressTimer.current);
    const job = current.current;
    current.current = null;
    if (job) void job("Cancel").catch(() => undefined);
    setBusy(false);
    setReading(false);
    setBranches(undefined);
    setExamples(undefined);
    setWarning("");
    setPreview(undefined);
    setExercise(undefined);
    setDialogue([]);
    setEvents([]);
  }
  useEffect(
    () => () => {
      window.clearInterval(progressTimer.current);
      const job = current.current;
      current.current = null;
      if (job) void job("Cancel").catch(() => undefined);
    },
    [],
  );

  function fresh() {
    reset();
    setSaved(undefined);
  }

  function start() {
    const job = coachTurn(
      revision,
      account || null,
      library,
      saved?.branch.id ?? null,
    );
    current.current = job;
    setBranches(undefined);
    setWarning("");
    return job;
  }

  function accept(history: Saved) {
    setSaved(history);
    setDialogue([]);
    refresh();
  }

  function showLesson(action: Guide, result: Result) {
    if (typeof result === "object" && "Lesson" in result) {
      if ("Update" in action && result.Lesson.wait !== action.Update.wait)
        throw new Error("Unmatched lesson");
      setExercise({ lesson: result.Lesson, revision: result.Lesson.revision });
      refresh();
    } else if (typeof result === "object" && "Takeaway" in result) {
      setWarning(answer(result));
      refresh();
    } else if (result === "Restored" || result === "Stale") {
      setExercise(undefined);
      setWarning(result === "Stale" ? t.Stale : "");
      refresh();
    } else setWarning(answer(result));
  }

  async function guide(action: Guide) {
    if (current.current) return;
    const job = start();
    setReading(true);
    try {
      const reply = await job({ Guide: action });
      if (current.current === job) {
        const { archive, result } = reply;
        if (archive && archive !== "Unsaved" && "Saved" in archive)
          accept(archive.Saved);
        showLesson(action, result);
      }
    } catch {
      if (current.current === job) {
        setWarning(t.Failed);
        refresh();
      }
    } finally {
      if (current.current === job) {
        current.current = null;
        setReading(false);
      }
    }
  }

  function restoreConversation(history: Saved, result: Result) {
    setEvents([]);
    setPreview(undefined);
    setExercise(
      typeof result === "object" && "Lesson" in result
        ? { lesson: result.Lesson, revision: result.Lesson.revision }
        : undefined,
    );
    accept(history);
    if (typeof result === "string" && result !== "History")
      setWarning(answer(result));
  }

  function browsed({ archive, result }: CoachReply) {
    if (typeof result === "object" && "Examples" in result) {
      setExamples(result.Examples);
      return;
    }
    if (result === "Restored") {
      setExercise(undefined);
      setPreview(undefined);
      refresh();
      return;
    }
    if (!archive || archive === "Unsaved") {
      setWarning(result === "Stale" ? t.outdated : t.retry);
      refresh();
    } else if ("List" in archive) setBranches(archive.List);
    else restoreConversation(archive.Saved, result);
  }

  async function browse(action: CoachAction) {
    if (current.current) return;
    const job = start();
    setReading(true);
    try {
      const reply = await job(action);
      if (current.current !== job) return;
      browsed(reply);
    } catch {
      if (current.current !== job) return;
      setWarning(t.retry);
      refresh();
    } finally {
      if (current.current === job) {
        current.current = null;
        setReading(false);
      }
    }
  }

  function updatePreview(result: Result, request: number) {
    if (typeof result === "object" && "Card" in result)
      setPreview({ card: result.Card, request, revision });
    else if (typeof result === "object" && "Frame" in result && active)
      setPreview({ ...active, frame: result.Frame });
    else if (result !== "Busy") setPreview(undefined);
  }

  function publish(result: Result, request: number, archive?: Archive) {
    updatePreview(result, request);
    if (archive && archive !== "Unsaved" && "Saved" in archive)
      return accept(archive.Saved);
    if (archive === "Unsaved") setWarning(t.unsaved);
    setDialogue((old) => [...old.slice(-9), answer(result)]);
    if (
      result === "Stale" ||
      archive === "Unsaved" ||
      (typeof result === "object" && "Opened" in result)
    )
      refresh();
  }

  function rememberOpener(action: CoachAction, trigger?: HTMLElement) {
    if (typeof action === "object" && "Explain" in action)
      opener.current =
        trigger ??
        (document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null);
  }

  async function ask(
    action: CoachAction,
    label: string,
    trigger?: HTMLElement,
  ) {
    if (current.current) return;
    rememberOpener(action, trigger);
    const job = start();
    cancelled.current = false;
    setDialogue((old) => [...old.slice(-8), label]);
    setEvents([]);
    setBusy(true);
    const timer = window.setInterval(() => {
      void job(cancelled.current ? "Cancel" : "Progress")
        .then((reply) => {
          if (current.current === job)
            setEvents((old) =>
              reply.events.length > old.length ? reply.events : old,
            );
        })
        .catch(() => undefined);
    }, 400);
    progressTimer.current = timer;
    try {
      const { result, request, events, archive } = await job(action);
      if (current.current !== job) return;
      setEvents(events);
      if (cancelled.current && action !== "Loss") {
        publish("Cancelled", request);
        if (archive) refresh();
      } else publish(result, request, archive);
    } catch {
      if (current.current !== job) return;
      publish("Failed", 0);
      if (action === "Loss") refresh();
    } finally {
      window.clearInterval(timer);
      if (current.current === job) {
        current.current = null;
        setBusy(false);
      }
    }
  }
  function seek(steps: number) {
    if (!active) return;
    if (!steps) returnFocus.current = true;
    const { card, frame, request } = active;
    void ask(
      {
        Seek: {
          card: request,
          sequence: frame?.sequence ?? card.overlay,
          overlay: card.overlay,
          run: card.run,
          steps,
        },
      },
      steps ? `${t.line} · ${steps}/${card.length}` : t.close,
    );
  }
  function dismiss() {
    if (!busy) return seek(0);
    returnFocus.current = true;
    window.clearInterval(progressTimer.current);
    const job = current.current;
    current.current = null;
    if (job) void job("Cancel").catch(() => undefined);
    setBusy(false);
    setPreview(undefined);
  }
  return {
    active,
    guide,
    lesson,
    account,
    events,
    dialogue,
    discuss: (question: string, response: string) =>
      setDialogue((old) => [...old.slice(-8), question, response]),
    saved,
    branches,
    examples,
    warning,
    reading,
    browse,
    fresh,
    busy,
    blocked: busy || reading || !!active,
    ask,
    seek,
    dismiss,
    reset,
    select: (value: string) => {
      fresh();
      setAccount(value);
    },
    cancel: () => {
      cancelled.current = true;
      void current.current?.("Cancel").catch(() => undefined);
    },
  };
}

type Model = ReturnType<typeof useCoach>;

function Examples({ model: m }: { model: Model }) {
  const [phrase, setPhrase] = useState("");
  return (
    <fieldset disabled={m.blocked}>
      <legend>{t.examples}</legend>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void m.browse({ Examples: phrase });
        }}
      >
        <label>
          {t.weakness}
          <input
            value={phrase}
            maxLength={256}
            onChange={(e) => setPhrase(e.target.value)}
          />
        </label>
        <button type="submit">{t.findExamples}</button>
      </form>
      <p>{t.exampleScope}</p>
      {m.examples?.length === 0 && <p role="status">{t.noExamples}</p>}
      <ul>
        {m.examples?.map((e) => (
          <li key={e.id}>
            <p>{e.text}</p>
            <button onClick={() => void m.browse({ Example: e.id })}>
              {t.openExample} #{e.id} · {e.source?.node}
            </button>
          </li>
        ))}
      </ul>
    </fieldset>
  );
}

function History({ model: m }: { model: Model }) {
  return (
    <>
      <fieldset disabled={m.blocked}>
        <button onClick={() => void m.browse("History")}>{t.History}</button>
        <button onClick={m.fresh}>{t.fresh}</button>
        <p>{t.privacy}</p>
        {m.branches?.length === 0 && <p role="status">{t.empty}</p>}
        {m.branches?.map((b) => (
          <div key={b.id}>
            <button onClick={() => void m.browse({ Resume: b.id })}>
              {t.resume} #{b.id}
            </button>{" "}
            {t.count}: {b.count} {b.parent && `${t.parent} #${b.parent}`}
          </div>
        ))}
        {m.saved && (
          <>
            <p role="status">
              {t.branch} #{m.saved.branch.id} · {t.count}:{" "}
              {m.saved.branch.count}
            </p>
            <ol reversed className="coach-history">
              {m.saved.turns
                .map((turn, i) => (
                  <li key={turn.id}>
                    <p>
                      › <bdi>{turn.player}</bdi>
                    </p>
                    <p>
                      {t.title}: <bdi>{turn.coach}</bdi>
                    </p>
                    <button onClick={() => void m.browse({ Fork: turn.id })}>
                      {t.fork} {i + 1}
                    </button>
                  </li>
                ))
                .reverse()}
            </ol>
          </>
        )}
      </fieldset>
      {m.reading && <p role="status">{t.Progress}</p>}
      {m.warning && <p role="alert">{m.warning}</p>}
    </>
  );
}

export function Playback({ model: m }: { model: Model }) {
  useEffect(() => {
    if (!m.active) return;
    function dismiss(event: KeyboardEvent) {
      if (event.key === "Escape") m.dismiss();
    }
    document.addEventListener("keydown", dismiss);
    return () => document.removeEventListener("keydown", dismiss);
  }, [m]);
  if (!m.active) return null;
  const { card, frame } = m.active;
  const steps = frame?.steps ?? 0;
  return (
    <fieldset disabled={m.busy} className="coach-overlay">
      <legend>
        {t.line} #{card.run} · {steps}/{card.length} · {(frame ?? card).san} (
        {(frame ?? card).uci})
      </legend>
      <p>{t.overlay}</p>
      {frame && (
        <p className="position-fen" aria-label={t.previewFen}>
          {frame.fen}
        </p>
      )}
      <div className="formats">
        <button disabled={steps < 2} onClick={() => m.seek(steps - 1)}>
          {t.back}
        </button>
        <button
          disabled={steps >= card.length}
          onClick={() => m.seek(steps + 1)}
        >
          {t.next}
        </button>
        <button onClick={() => m.seek(0)}>{t.close}</button>
      </div>
    </fieldset>
  );
}

function PositionPrompt({
  model: m,
  view,
}: {
  model: Model;
  view?: LibraryReply["board"]["view"];
}) {
  if (!view || view.temporary) return null;
  return (
    <>
      <button
        onClick={(event) =>
          void m.ask(
            { Explain: { english: document.documentElement.lang === "en" } },
            t.explain,
            event.currentTarget,
          )
        }
      >
        {t.explain}
      </button>
    </>
  );
}

export function Coach({
  model: m,
  reply,
}: {
  model: Model;
  reply: LibraryReply;
}) {
  const accounts = reply.accounts ?? [];
  if (m.lesson) return null;
  return (
    <section aria-label={t.title} className="workspace">
      <fieldset disabled={m.blocked}>
        {accounts.length > 1 && (
          <label>
            {t.scope}
            <select
              value={m.account}
              onChange={(e) => m.select(e.target.value)}
            >
              <option value="">{t.auto}</option>
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.site === "Lichess" ? "Lichess" : "Chess.com"} ·{" "}
                  {a.username}
                </option>
              ))}
            </select>
          </label>
        )}
        {accounts.length ? (
          <button onClick={() => void m.ask("Loss", t.loss)}>{t.loss}</button>
        ) : (
          <p>{t.connect}</p>
        )}
      </fieldset>
      <History model={m} />
      <Examples model={m} />
      <Messages model={m} />
    </section>
  );
}

function Messages({
  model: m,
  chat = false,
}: {
  model: Model;
  chat?: boolean;
}) {
  const log = useRef<HTMLDivElement>(null);
  const turns = chat ? (m.saved?.turns ?? []) : [];
  useEffect(() => {
    if (log.current) log.current.scrollTop = log.current.scrollHeight;
  }, [m.dialogue, m.saved, m.warning, m.busy]);
  return (
    <div ref={log} className="conversation">
      <div role="log">
        {chat && !turns.length && !m.dialogue.length && <p>{text.chatReady}</p>}
        {[
          ...turns.flatMap((turn) => [turn.player, turn.coach]),
          ...m.dialogue,
        ].map((line, i) => (
          <p key={i} className={i % 2 ? "answer" : "question"}>
            <span className="sr-only">{i % 2 ? `${t.title}: ` : "› "}</span>
            <bdi>{line}</bdi>
          </p>
        ))}
      </div>
      {chat && m.warning && <p role="alert">{m.warning}</p>}
      <Activity model={m} />
    </div>
  );
}

function Activity({ model: m }: { model: Model }) {
  return (
    <>
      {m.busy && <button onClick={m.cancel}>{t.cancel}</button>}
      <p role="status">
        {m.busy &&
          (m.events.length
            ? description(m.events[m.events.length - 1].stage)
            : t.Progress)}
      </p>
      {!!m.events.length && (
        <details>
          <summary>{t.activity}</summary>
          <ol>
            {m.events.map((e) => (
              <li key={e.sequence}>
                {description(e.stage)} · {e.millis} {t.ms}
              </li>
            ))}
          </ol>
        </details>
      )}
    </>
  );
}

export function Chat({
  model: m,
  reply,
  visible,
}: {
  model: Model;
  reply: LibraryReply;
  visible: boolean;
}) {
  const view = reply.board.view;
  const info = view?.effects && explanation(view.effects);
  return (
    <section id="mode-coach" className="chat" aria-label={t.title}>
      <h2>{t.title}</h2>
      {!info && view?.temporary && !m.saved && !m.dialogue.length ? (
        <p>{text.chatStart}</p>
      ) : (
        visible && <Messages model={m} chat />
      )}
      <fieldset disabled={m.blocked}>
        {info && (
          <>
            <button
              onClick={() =>
                m.discuss(text.askMove, `${info.idea} ${info.pros}`)
              }
            >
              {text.askMove}
            </button>
            <button onClick={() => m.discuss(text.askRisk, info.cons)}>
              {text.askRisk}
            </button>
          </>
        )}
        <PositionPrompt model={m} view={view} />
      </fieldset>
    </section>
  );
}
