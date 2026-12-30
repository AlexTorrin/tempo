import { useState } from "react";
import { PositionDiff } from "./PositionDiff";
import { coach, text } from "../../shared/i18n";
import type { MoveReport } from "../../shared/ipc";

type Row = MoveReport["plies"][number];
type Verified = Exclude<Row["decision"], string>["Verified"];
interface Props {
  guide: (node: string, checkpoint: string) => void;
  revision: string;
  locked: boolean;
  report: MoveReport;
  jump: (node: string) => void;
  refresh: ((node: string) => void) | null;
}

function point(sample: Verified["start"] | null) {
  if (!sample) return "—";
  const { score, expectation_bp } = sample;
  const value =
    "Mate" in score ? `${text.mate} ${score.Mate}` : `${score.Cp} ${text.cp}`;
  return expectation_bp === null
    ? value
    : `${expectation_bp / 100}% (${value})`;
}

function label(row: Row, index: number) {
  return `${index + 1} · ${row.white ? text.white : text.black} · ${row.uci}`;
}

function Decision({ decision }: Pick<Row, "decision">) {
  if (typeof decision === "string") return <p>{text[decision]}</p>;
  const d = decision.Verified;
  return (
    <>
      <p>
        <b data-grade={d.grade}>{text[d.grade]}</b> {d.forced && text.forced} ·{" "}
        {text.loss}: {d.loss_bp / 100} · {text.Best}: {d.best}
      </p>
      <p>
        {text.whiteScore}: {point(d.start)} → {point(d.end)}
      </p>
      <p>
        Stockfish #{d.run} · {text.nodeTarget}: {d.budget}
      </p>
    </>
  );
}

function Chart({ report, jump }: Pick<Props, "report" | "jump">) {
  return (
    <div className="review-chart" role="group" aria-label={text.chart}>
      {report.plies.map((row, i) => {
        const d =
          typeof row.decision === "string" ? null : row.decision.Verified;
        const description = d ? `${point(d.start)} → ${point(d.end)}` : "";
        return (
          <button
            type="button"
            key={row.node}
            onClick={() => jump(row.node)}
            aria-label={`${text.afterMove} ${label(row, i)} ${description}`}
            title={`${label(row, i)} ${description}`}
          >
            <svg viewBox="0 0 32 108" aria-hidden="true">
              <path d="M0 54H32" stroke="var(--border)" />
              {[d?.start, d?.end].map(
                (sample, side) =>
                  sample?.expectation_bp != null && (
                    <circle
                      key={side}
                      cx={side ? 26 : 6}
                      cy={104 - sample.expectation_bp / 100}
                      r="3"
                    />
                  ),
              )}
              {d?.start.expectation_bp != null &&
                d.end?.expectation_bp != null && (
                  <line
                    x1="6"
                    x2="26"
                    y1={104 - d.start.expectation_bp / 100}
                    y2={104 - d.end.expectation_bp / 100}
                    stroke="currentColor"
                    strokeWidth="2"
                  />
                )}
            </svg>
            {i + 1}
          </button>
        );
      })}
    </div>
  );
}

export function Review({
  report,
  jump,
  refresh,
  revision,
  locked,
  guide,
}: Props) {
  const [selected, select] = useState<{
    report: MoveReport;
    node: string;
  } | null>(null);
  const openNode = selected?.report === report ? selected.node : null;
  if (!report.plies.length) return <p role="status">{text.reviewEmpty}</p>;
  const critical = report.plies.flatMap((row, i) =>
    typeof row.decision !== "string" && row.decision.Verified.loss_bp > 500
      ? [
          <button
            type="button"
            key={row.before}
            onClick={() => jump(row.before)}
          >
            {label(row, i)} · {text[row.decision.Verified.grade]}
          </button>,
        ]
      : [],
  );
  return (
    <>
      <p role="status">
        {text.coverage}: {text.white} {report.white.join("/")} · {text.black}{" "}
        {report.black.join("/")}
      </p>
      <p>
        {report.classifier} · {text.thresholds}
      </p>
      {!refresh && <p>{coach.guideEngine}</p>}
      {critical.length > 0 && (
        <>
          <h3>{text.critical}</h3>
          <div className="formats">{critical}</div>
        </>
      )}
      <p>{text.chart}</p>
      <Chart report={report} jump={jump} />
      <ol className="review-list">
        {report.plies.map((row, i) => (
          <li key={row.node}>
            <button type="button" onClick={() => jump(row.node)}>
              {text.afterMove} {label(row, i)}
            </button>
            <Decision decision={row.decision} />
            {row.checkpoint && (
              <button
                type="button"
                disabled={!refresh}
                onClick={() =>
                  row.checkpoint && guide(row.node, row.checkpoint)
                }
              >
                {coach.why} · {i + 1}
              </button>
            )}
            {row.checkpoint && (
              <button
                type="button"
                aria-expanded={openNode === row.node}
                onClick={() =>
                  select(
                    openNode === row.node ? null : { report, node: row.node },
                  )
                }
              >
                {openNode === row.node ? text.closeDiff : text.compareMove}{" "}
                {i + 1} · {row.uci}
              </button>
            )}
            {!locked && row.checkpoint && openNode === row.node && (
              <PositionDiff
                revision={revision}
                node={row.node}
                checkpoint={row.checkpoint}
                uci={row.uci}
                white={row.white}
              />
            )}
            {refresh && (
              <button type="button" onClick={() => refresh(row.node)}>
                {text.refreshMove} {i + 1} · {row.uci}
              </button>
            )}
          </li>
        ))}
      </ol>
    </>
  );
}
