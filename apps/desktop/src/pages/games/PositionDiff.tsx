import { useEffect, useState } from "react";
import { text } from "../../shared/i18n";
import { stockfish, type EngineResult } from "../../shared/ipc";

type Diff = Extract<EngineResult, { Comparison: unknown }>["Comparison"];
type Evidence = Diff["played"];

function Fact({ fact }: { fact: Evidence["facts"][number] }) {
  return (
    <p data-fact={fact.id}>
      {text[fact.basis]} · {fact.white ? text.white : text.black} ·{" "}
      {text[fact.feature]} {fact.notation}:{" "}
      <b>
        {fact.before ?? "—"} → {fact.after ?? "—"}
      </b>
    </p>
  );
}

function Card({ card, title }: { card: Evidence; title: string }) {
  const { witness, facts } = card;
  return (
    <article className="diff-card" aria-label={`${title}: ${card.san}`}>
      <h4>
        {title}: {card.san}
      </h4>
      <p>
        Stockfish #{card.run} · PV {card.pv}
      </p>
      {witness && witness[0].length >= 2 && witness[0][0] === card.san ? (
        <p>
          {text.continuation}: <b>{witness[0].join(" ")}</b>
          <br />
          {text.lineDelta}: {witness[1] > 0 ? "+" : ""}
          {witness[1]}
        </p>
      ) : (
        <p>{text.noWitness}</p>
      )}
      {facts.slice(0, 3).map((fact) => (
        <Fact key={fact.id} fact={fact} />
      ))}
      {facts.length > 3 && (
        <details>
          <summary>
            {text.otherChanges} ({facts.length - 3})
          </summary>
          {facts.slice(3).map((fact) => (
            <Fact key={fact.id} fact={fact} />
          ))}
        </details>
      )}
    </article>
  );
}

interface Props {
  white: boolean;
  revision: string;
  node: string;
  checkpoint: string;
  uci: string;
}
function match(
  reply: EngineResult,
  { node, checkpoint, uci }: Pick<Props, "node" | "checkpoint" | "uci">,
) {
  if (reply === "Stale") return "stale" as const;
  if (typeof reply !== "object" || !("Comparison" in reply))
    return "error" as const;
  const diff = reply.Comparison;
  return diff.node === node &&
    diff.checkpoint === checkpoint &&
    diff.played.uci === uci
    ? diff
    : ("stale" as const);
}

function Assessment({
  decision,
  white,
}: {
  decision: Diff["decision"];
  white: boolean;
}) {
  const side = white ? text.white : text.black;
  if (typeof decision === "string")
    return (
      <p>
        {side} · {text[decision]}
      </p>
    );
  const { grade, loss_bp } = decision.Verified;
  return (
    <p>
      {side} · <b data-grade={grade}>{text[grade]}</b> · {text.loss}:{" "}
      {loss_bp / 100}
    </p>
  );
}

export function PositionDiff({
  revision,
  node,
  checkpoint,
  uci,
  white,
}: Props) {
  const [result, setResult] = useState<Diff | "error" | "stale" | null>(null);
  const [attempt, retry] = useState(0);
  useEffect(() => {
    let active = true;
    void stockfish(revision, crypto.randomUUID(), {
      Compare: { node, checkpoint },
    })
      .then((reply) => {
        if (active) setResult(match(reply, { node, checkpoint, uci }));
      })
      .catch(() => {
        if (active) setResult("error");
      });
    return () => {
      active = false;
    };
  }, [revision, node, checkpoint, uci, attempt]);
  if (!result) return <p role="status">{text.loading}</p>;
  if (result === "stale") return <p role="alert">{text.staleDiff}</p>;
  if (result === "error")
    return (
      <div role="alert">
        {text.failedDiff}{" "}
        <button
          type="button"
          onClick={() => {
            setResult(null);
            retry(attempt + 1);
          }}
        >
          {text.retry}
        </button>
      </div>
    );
  return (
    <div role="region" aria-label={`${text.compareMove} ${uci}`}>
      <Assessment decision={result.decision} white={white} />
      <p>{text.diffHelp}</p>
      <Card title={text.played} card={result.played} />
      {result.alternative ? (
        <Card title={text.engineChoice} card={result.alternative} />
      ) : (
        <p>{text.sameChoice}</p>
      )}
    </div>
  );
}
