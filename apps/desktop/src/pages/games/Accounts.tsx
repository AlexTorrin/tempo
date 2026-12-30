import { useState } from "react";
import { text } from "../../shared/i18n";
import type { LibraryAction, LibraryReply } from "../../shared/ipc";

type Site = LibraryReply["accounts"][number]["site"];
const sites = { Lichess: "Lichess", ChessCom: "Chess.com" };

function feedback(result: LibraryReply["account_result"]) {
  if (!result) return null;
  if (typeof result === "string") return text[result];
  if ("Http" in result) return `HTTP ${result.Http}. ${text.NetworkFailure}`;
  if ("RetryAt" in result) {
    const date = new Date(Number(result.RetryAt) * 1000);
    return Number.isNaN(date.getTime())
      ? text.NetworkFailure
      : `${text.retryAfter}: ${date.toLocaleString(document.documentElement.lang || "ru")}`;
  }
  const { processed, skipped, more } = result.Refreshed;
  return `${text.processed}: ${processed} · ${text.skipped}: ${skipped}. ${more ? text.moreGames : ""}`;
}

interface Props {
  statusFailed: boolean;
  reply: LibraryReply;
  pending: boolean;
  failure: string;
  retry: () => void;
  refreshing: string;
  act: (action: LibraryAction) => void;
}

function QuickControls({
  reply: { progress },
  pending,
  act,
  statusFailed,
}: Props) {
  const [nodes, setNodes] = useState("20000");
  return (
    <fieldset disabled={pending}>
      <legend>{text.autoReview}</legend>
      {statusFailed && <p role="alert">{text.statusFailed}</p>}
      <p>{text.quickHint}</p>
      <p role="status">
        {text.remaining}: {progress.pending} ·{" "}
        {progress.nodes
          ? progress.running
            ? text.quickRunning
            : text.quickWaiting
          : text.QuickPaused}
      </p>
      {progress.failed && <p role="alert">{text.quickFailed}</p>}
      {progress.nodes ? (
        <>
          <span>
            {text.nodeTarget}: {progress.nodes}
          </span>
          <button type="button" onClick={() => act({ Accounts: "PauseQuick" })}>
            {text.pauseQuick}
          </button>
        </>
      ) : (
        <>
          <label>
            {text.nodeTarget}
            <input
              type="number"
              min={1}
              max={100000000}
              value={nodes}
              onChange={(e) => setNodes(e.target.value)}
            />
          </label>
          <button
            type="button"
            disabled={
              !Number.isInteger(Number(nodes)) ||
              Number(nodes) < 1 ||
              Number(nodes) > 100000000
            }
            onClick={() =>
              act({ Accounts: { StartQuick: { nodes: Number(nodes) } } })
            }
          >
            {text.startQuick}
          </button>
        </>
      )}
    </fieldset>
  );
}

function AccountStatus({
  pending,
  refreshing,
  failure,
  retry,
  accountResult,
}: Pick<Props, "pending" | "failure" | "retry" | "refreshing"> & {
  accountResult: LibraryReply["account_result"];
}) {
  return (
    <>
      <p role="status">
        {pending
          ? refreshing
            ? `${text.refreshing} ${refreshing}`
            : text.loading
          : feedback(accountResult)}
      </p>
      {!pending && failure && (
        <>
          <p role="alert">{failure}</p>
          <button type="button" onClick={retry}>
            {text.retry}
          </button>
        </>
      )}
    </>
  );
}

export function Accounts(props: Props) {
  const { reply, pending, refreshing, act } = props;
  const [site, setSite] = useState<Site>("Lichess");
  const [name, setName] = useState("");
  return (
    <section className="accounts">
      {reply.progress && <QuickControls {...props} />}
      <form
        className="accounts"
        aria-label={text.accounts}
        onSubmit={(event) => {
          event.preventDefault();
          act({
            Accounts: {
              Configure: { site, username: name.trim(), connected: true },
            },
          });
        }}
      >
        <h2>{text.accounts}</h2>
        <p>{text.syncHint}</p>
        {reply.progress?.syncing && <p role="status">{text.syncRunning}</p>}
        {reply.progress?.sync_failed && !reply.offline && (
          <p role="alert">{text.syncFailed}</p>
        )}
        <button
          type="button"
          disabled={pending && !refreshing}
          onClick={() =>
            act({ Accounts: reply.offline ? "Online" : "Offline" })
          }
        >
          {reply.offline ? text.enableNetwork : text.stopNetwork}
        </button>
        <AccountStatus
          pending={pending}
          refreshing={props.refreshing}
          failure={props.failure}
          retry={props.retry}
          accountResult={reply.account_result}
        />
        <fieldset disabled={pending}>
          <legend>{text.connect}</legend>
          <label htmlFor="site">{text.platform}</label>
          <select
            id="site"
            value={site}
            onChange={(event) =>
              setSite(
                event.target.value === "ChessCom" ? "ChessCom" : "Lichess",
              )
            }
          >
            {Object.entries(sites).map(([id, label]) => (
              <option key={id} value={id}>
                {label}
              </option>
            ))}
          </select>
          <label htmlFor="username">{text.username}</label>
          <input
            id="username"
            autoComplete="off"
            spellCheck={false}
            required
            maxLength={64}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
          <button type="submit" disabled={!name.trim()}>
            {text.connect}
          </button>
        </fieldset>
        {!reply.accounts.length && <p>{text.noAccounts}</p>}
        <ul className="library-entries">
          {reply.accounts.map(({ site, username, white, black, minutes }) => {
            const label = `${sites[site]} · ${username}`;
            return (
              <li key={label}>
                <strong>{label}</strong>
                <label>
                  {text.schedule}
                  <select
                    disabled={pending}
                    aria-label={`${text.schedule} ${label}`}
                    value={minutes ?? ""}
                    onChange={(event) =>
                      act({
                        Accounts: {
                          Schedule: {
                            site,
                            username,
                            minutes: Number(event.target.value) || null,
                          },
                        },
                      })
                    }
                  >
                    <option value="">{text.unscheduled}</option>
                    {[
                      ...new Set([
                        5,
                        15,
                        60,
                        360,
                        1440,
                        ...(minutes ? [minutes] : []),
                      ]),
                    ].map((m) => (
                      <option key={m} value={m}>
                        {m}
                      </option>
                    ))}
                  </select>
                </label>
                <span>
                  {text.white}: {white} · {text.black}: {black}
                </span>
                <div className="formats">
                  <button
                    type="button"
                    disabled={pending || reply.offline}
                    aria-label={`${text.refreshGames} ${label}`}
                    onClick={() =>
                      act({ Accounts: { Refresh: { site, username } } })
                    }
                  >
                    {text.refreshGames}
                  </button>
                  <button
                    type="button"
                    disabled={pending}
                    aria-label={`${text.disconnect} ${label}`}
                    onClick={() =>
                      act({
                        Accounts: {
                          Configure: { site, username, connected: false },
                        },
                      })
                    }
                  >
                    {text.disconnect}
                  </button>
                </div>
              </li>
            );
          })}
        </ul>
      </form>
    </section>
  );
}
