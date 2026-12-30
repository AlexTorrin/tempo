import { useEffect, useRef, useState } from "react";
import { coach as t, text } from "../../shared/i18n";
import {
  coachTurn,
  type CoachAction,
  type CoachReply,
  type LibraryReply,
} from "../../shared/ipc";

type Result = CoachReply["result"];
type Events = CoachReply["events"];
type Card = Extract<Result, { Card: unknown }>["Card"];
type Frame = Extract<Result, { Frame: unknown }>["Frame"];
type Preview = { card: Card; request: number; frame?: Frame; revision: string };
type Job = ReturnType<typeof coachTurn>;

function description(stage: Events[number]["stage"]) {
  if (typeof stage === "string") return t[stage];
  if ("Tool" in stage) return stage.Tool;
  if ("Nodes" in stage) return `${text.nodes}: ${stage.Nodes}`;
  return `${t.tokens}: ${stage.Tokens ?? "?"}`;
}

function answer(result: Result) {
  if (typeof result === "string") return t[result];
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

export function useCoach(revision: string, refresh: () => void) {
  const [account, setAccount] = useState("");
  const [events, setEvents] = useState<Events>([]);
  const [dialogue, setDialogue] = useState<string[]>([]);
  const [preview, setPreview] = useState<Preview>();
  const [busy, setBusy] = useState(false);
  const current = useRef<Job | null>(null);
  const cancelled = useRef(false);
  const active = preview?.revision === revision ? preview : undefined;

  function reset() {
    const job = current.current;
    current.current = null;
    if (job) void job("Cancel").catch(() => undefined);
    setBusy(false);
    setPreview(undefined);
    setDialogue([]);
    setEvents([]);
  }
  useEffect(
    () => () => {
      const job = current.current;
      current.current = null;
      if (job) void job("Cancel").catch(() => undefined);
    },
    [],
  );

  function publish(result: Result, request: number) {
    if (typeof result === "object" && "Card" in result)
      setPreview({ card: result.Card, request, revision });
    else if (typeof result === "object" && "Frame" in result && active)
      setPreview({ ...active, frame: result.Frame });
    else if (result !== "Busy") setPreview(undefined);
    setDialogue((old) => [...old.slice(-9), answer(result)]);
    if (
      result === "Stale" ||
      (typeof result === "object" && "Opened" in result)
    )
      refresh();
  }

  async function ask(action: CoachAction, label: string) {
    if (current.current) return;
    const job = coachTurn(revision, account || null);
    current.current = job;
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
    try {
      const { result, request, events } = await job(action);
      if (current.current !== job) return;
      setEvents(events);
      if (cancelled.current && action !== "Loss") publish("Cancelled", request);
      else publish(result, request);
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
  return {
    active,
    account,
    events,
    dialogue,
    busy,
    ask,
    seek,
    reset,
    select: (value: string) => {
      reset();
      setAccount(value);
    },
    cancel: () => {
      cancelled.current = true;
      void current.current?.("Cancel").catch(() => undefined);
    },
  };
}

type Model = ReturnType<typeof useCoach>;

export function Playback({ model: m }: { model: Model }) {
  useEffect(() => {
    function dismiss(event: KeyboardEvent) {
      if (event.key === "Escape" && !m.busy) m.seek(0);
    }
    document.addEventListener("keydown", dismiss);
    return () => document.removeEventListener("keydown", dismiss);
  }, [m]);
  if (!m.active) return null;
  const { card, frame } = m.active;
  const steps = frame?.steps ?? 0;
  return (
    <fieldset disabled={m.busy}>
      <legend>
        {t.line} #{card.run} · {steps}/{card.length} · {(frame ?? card).san} (
        {(frame ?? card).uci})
      </legend>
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

export function Coach({
  model: m,
  reply,
  disabled,
}: {
  model: Model;
  reply: LibraryReply;
  disabled: boolean;
}) {
  const accounts = reply.accounts ?? [];
  return (
    <section aria-label={t.title} className="workspace">
      <h2>{t.title}</h2>
      <fieldset disabled={disabled || m.busy || !!m.active}>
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
        {reply.board?.view && (
          <>
            <button
              onClick={() =>
                void m.ask(
                  {
                    Explain: {
                      english: document.documentElement.lang === "en",
                    },
                  },
                  t.explain,
                )
              }
            >
              {t.explain}
            </button>
            <p>{t.hint}</p>
          </>
        )}
      </fieldset>
      <div role="log">
        {m.dialogue.map((line, i) => (
          <p key={i}>
            {i % 2 ? `${t.title}: ` : "› "}
            {line}
          </p>
        ))}
      </div>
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
    </section>
  );
}
