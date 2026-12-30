import { useState } from "react";
import { EvidenceBoard } from "../../features/board";
import { coach as t, text } from "../../shared/i18n";
import type { CoachReply } from "../../shared/ipc";

type Question = Extract<CoachReply["result"], { Lesson: unknown }>["Lesson"];
type Feedback = NonNullable<Question["feedback"]>;
const titles = { trial: t.trial, source: text.played, best: text.engineChoice };
const lines = ["trial", "source", "best"] as const;
const empty: string[] = [];

function loss(value: number | null) {
  return value === null ? text.Unavailable : `${text.loss}: ${value / 100}`;
}

export function Replay({
  feedback: f,
  root,
  black,
}: {
  feedback: Feedback;
  root: string;
  black: boolean;
}) {
  const [selected, select] = useState<keyof typeof titles>("trial");
  const [ply, seek] = useState(0);
  const { frames, facts, run, pv } = f[selected];
  const [san, fen] = frames[ply - 1] ?? [text.beforeDiff, root];
  const status = `${titles[selected]} · ${ply}/${frames.length} · ${san}`;
  return (
    <>
      <p role="status">
        {f.accepted === null ? t.unknown : f.accepted ? t.sound : t.rethink}
      </p>
      <p>
        {t.expectation} {f.best.frames[0][0]} (Stockfish #{f.best.run}):
      </p>
      <ul>
        {(["source", "trial"] as const).map((key) => {
          const line = f[key];
          return (
            <li key={key}>
              {titles[key]}: {line.frames[0][0]} ·{" "}
              {loss(key === "trial" ? f.trial_loss : f.source_loss)} ·{" "}
              {line.frames[1]
                ? `${t.reply}: ${line.frames[1][0]}`
                : text.noWitness}{" "}
              · #{line.run}
            </li>
          );
        })}
      </ul>
      <p>
        {lines.filter((key) => f[key].frames.length > 1).length > 1
          ? t.compareReplies
          : t.observe}
      </p>
      <div className="formats">
        {lines.map((key) => (
          <button
            key={key}
            aria-pressed={key === selected}
            onClick={() => {
              select(key);
              seek(0);
            }}
          >
            {titles[key]}: {f[key].frames.map(([move]) => move).join(" ")}
          </button>
        ))}
      </div>
      <p role="status">
        {status} · Stockfish #{run} · PV {pv}
      </p>
      <div className="formats">
        <button disabled={!ply} onClick={() => seek(ply - 1)}>
          {t.back}
        </button>
        <button disabled={ply >= frames.length} onClick={() => seek(ply + 1)}>
          {t.next}
        </button>
      </div>
      <EvidenceBoard fen={fen} black={black} squares={empty} label={status} />
      <p className="position-fen" aria-label={text.positionFen}>
        {fen}
      </p>
      {frames.length === 1 && <p>{text.noWitness}</p>}
      <h4>
        {text.afterMove} {frames[0][0]}
      </h4>
      {facts.map((fact) => (
        <p key={fact.id} data-fact={fact.id}>
          {text[fact.basis]} · {fact.white ? text.white : text.black} ·{" "}
          {text[fact.feature]} {fact.notation}: {fact.before ?? "—"} →{" "}
          {fact.after ?? "—"}
        </p>
      ))}
    </>
  );
}
