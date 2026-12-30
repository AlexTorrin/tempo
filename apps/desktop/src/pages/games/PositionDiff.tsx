import { useEffect, useRef, useState } from "react";
import { EvidenceBoard } from "../../features/board";
import { text } from "../../shared/i18n";
import { stockfish, type EngineResult } from "../../shared/ipc";

type Diff = Extract<EngineResult, { Comparison: unknown }>["Comparison"];
type Evidence = Diff["played"];

type Observation = Evidence["facts"][number];
type Selection = { card: Evidence; fact: Observation };
type Frame = "before" | "played" | "alternative";

function useHighlights() {
  const [hover, point] = useState<Selection | null>(null);
  const [focus, read] = useState<Selection | null>(null);
  const [pinned, pin] = useState<Selection | null>(null);
  const active = hover ?? focus ?? pinned;
  function clear() {
    point(null);
    read(null);
    pin(null);
  }
  function events(card: Evidence, fact: Observation) {
    const selected = { card, fact };
    const pressed = pinned?.fact === fact;
    return {
      "aria-pressed": pressed,
      "data-highlight": active?.fact === fact,
      onMouseEnter: () => point(selected),
      onMouseLeave: () => point(null),
      onFocus: () => {
        point(null);
        read(selected);
      },
      onBlur: () => read(null),
      onClick: () => pin(pressed ? null : selected),
    };
  }
  return { active, pinned, events, clear };
}

type Highlights = ReturnType<typeof useHighlights>;

function Fact({
  card,
  fact,
  highlights,
}: {
  card: Evidence;
  fact: Observation;
  highlights: Highlights;
}) {
  const label = `${text[fact.basis]} · ${fact.white ? text.white : text.black} · ${text[fact.feature]} ${fact.notation}`;
  const change = `${fact.before ?? "—"} → ${fact.after ?? "—"}`;
  const pinned =
    highlights.pinned?.fact === fact ? ` · ${text.pinnedFact}` : "";
  return (
    <button
      type="button"
      aria-label={`${label}: ${change}${pinned}`}
      data-fact={fact.id}
      {...highlights.events(card, fact)}
    >
      {label}: <b>{change}</b>
      {pinned}
    </button>
  );
}

function Card({
  card,
  title,
  highlights,
}: {
  card: Evidence;
  title: string;
  highlights: Highlights;
}) {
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
        <Fact key={fact.id} fact={fact} card={card} highlights={highlights} />
      ))}
      {facts.length > 3 && (
        <details>
          <summary>
            {text.otherChanges} ({facts.length - 3})
          </summary>
          {facts.slice(3).map((fact) => (
            <Fact
              key={fact.id}
              fact={fact}
              card={card}
              highlights={highlights}
            />
          ))}
        </details>
      )}
    </article>
  );
}

const empty: string[] = [];

function ComparisonBoard({
  diff,
  frame,
  navigate,
  active,
}: {
  diff: Diff;
  frame: Frame;
  navigate: (frame: Frame) => void;
  active: Selection | null;
}) {
  const [black, flip] = useState(false);
  const frames = [
    ["before", text.beforeDiff, diff.played.before_fen],
    ["played", `${text.played}: ${diff.played.san}`, diff.played.after_fen],
  ] as [Frame, string, string][];
  if (diff.alternative)
    frames.push([
      "alternative",
      `${text.engineChoice}: ${diff.alternative.san}`,
      diff.alternative.after_fen,
    ]);
  const [, label, fen] = frames.find(([id]) => frame === id) ?? frames[0];
  return (
    <div className="diff-board">
      <div className="formats">
        {frames.map(([id, name]) => (
          <button
            key={id}
            type="button"
            aria-pressed={id === frame}
            onClick={() => navigate(id)}
          >
            {name}
          </button>
        ))}
        <button type="button" aria-pressed={black} onClick={() => flip(!black)}>
          {text.flipDiff}
        </button>
      </div>
      <EvidenceBoard
        fen={fen}
        black={black}
        squares={active?.fact.squares ?? empty}
        label={`${text.diffBoard}: ${label}`}
      />
      <code className="position-fen">{fen}</code>
    </div>
  );
}

function Cards({ diff }: { diff: Diff }) {
  const toggle = useRef<HTMLButtonElement>(null);
  const highlights = useHighlights();
  const { active, clear } = highlights;
  const [visible, show] = useState(false);
  const [frame, setFrame] = useState<Frame>("played");
  const displayed = active ? factFrame(active, diff) : frame;
  function navigate(next: Frame) {
    clear();
    setFrame(next);
  }
  function keys(event: React.KeyboardEvent) {
    if (event.key === "Escape") {
      event.stopPropagation();
      clear();
      show(false);
      toggle.current?.focus();
    } else if (
      visible &&
      ["ArrowLeft", "ArrowRight", "Home"].includes(event.key)
    ) {
      event.preventDefault();
      event.stopPropagation();
      navigate(step(displayed, event.key, !!diff.alternative));
    }
  }
  return (
    <div
      className="diff-view"
      role="group"
      aria-label={text.compareMove}
      onKeyDown={keys}
    >
      <p>{text.pinHelp}</p>
      <button
        ref={toggle}
        type="button"
        aria-expanded={visible}
        onClick={() => {
          if (visible) clear();
          show(!visible);
        }}
      >
        {text.diffBoard}
      </button>
      <div className="diff-layout">
        <div className="diff-preview">
          {visible && (
            <ComparisonBoard
              diff={diff}
              active={active}
              frame={displayed}
              navigate={navigate}
            />
          )}
          <div role="status">
            {active &&
              `${active.card.san} · ${text[active.fact.feature]} · ${active.fact.squares.length ? `${text.highlighted}: ${active.fact.squares.join(", ")}` : text.aggregate}`}
          </div>
        </div>
        <div>
          <Card
            title={text.played}
            card={diff.played}
            highlights={highlights}
          />
          {diff.alternative ? (
            <Card
              title={text.engineChoice}
              card={diff.alternative}
              highlights={highlights}
            />
          ) : (
            <p>{text.sameChoice}</p>
          )}
        </div>
      </div>
    </div>
  );
}

function step(frame: Frame, key: string, alternative: boolean): Frame {
  if (key === "Home") return "before";
  if (key === "ArrowLeft") return frame === "alternative" ? "played" : "before";
  return frame === "before" || !alternative ? "played" : "alternative";
}

function factFrame({ card, fact }: Selection, diff: Diff): Frame {
  if (fact.after === null) return "before";
  return card === diff.played ? "played" : "alternative";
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
      <Cards diff={result} />
    </div>
  );
}
