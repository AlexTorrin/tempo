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
  reply: LibraryReply;
  pending: boolean;
  refreshing: string;
  act: (action: LibraryAction) => void;
}

export function Accounts({ reply, pending, refreshing, act }: Props) {
  const [site, setSite] = useState<Site>("Lichess");
  const [name, setName] = useState("");
  return (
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
      <button
        type="button"
        disabled={pending && !refreshing}
        onClick={() => act({ Accounts: reply.offline ? "Online" : "Offline" })}
      >
        {reply.offline ? text.enableNetwork : text.stopNetwork}
      </button>
      <p role="status">
        {pending
          ? refreshing
            ? `${text.refreshing} ${refreshing}`
            : text.loading
          : feedback(reply.account_result)}
      </p>
      <fieldset disabled={pending}>
        <legend>{text.connect}</legend>
        <label htmlFor="site">{text.platform}</label>
        <select
          id="site"
          value={site}
          onChange={(event) =>
            setSite(event.target.value === "ChessCom" ? "ChessCom" : "Lichess")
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
        {reply.accounts.map(({ site, username, white, black }) => {
          const label = `${sites[site]} · ${username}`;
          return (
            <li key={label}>
              <strong>{label}</strong>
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
  );
}
