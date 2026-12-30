import { useState } from "react";
import { text } from "../../shared/i18n";
import type {
  LibraryReply,
  LibraryAction,
  SearchInput,
  WorkspaceAction,
} from "../../shared/ipc";

interface Model {
  lanes: { library: { pending: boolean; failure: string } };
  reply?: LibraryReply;
  query: SearchInput;
  search: (query: SearchInput) => void;
  board: (action: WorkspaceAction) => void;
  act: (action: LibraryAction) => void;
}
const kinds = ["All", "Games", "Studies"] as const;
const results = ["1-0", "0-1", "1/2-1/2", "*"];

function Entries({ library: l }: { library: Model }) {
  if (l.lanes.library.pending) return <p role="status">{text.loading}</p>;
  if (l.lanes.library.failure || !l.reply) return null;
  return (
    <>
      {l.reply.entries.length === 0 ? (
        <p role="status">{text.noMatches}</p>
      ) : (
        <ul className="library-entries" aria-label={text.savedGames}>
          {l.reply.entries.map((entry) => (
            <li key={entry.id}>
              <strong>
                {entry.white || text.unknownPlayer} —{" "}
                {entry.black || text.unknownPlayer}
              </strong>
              <span>
                {entry.study ? text.study : text.game} · #{entry.id} ·{" "}
                {entry.date || text.unknownDate} · {entry.result}
              </span>
              {entry.ambiguous && <span>{text.Ambiguous}</span>}
              {entry.collections?.map((name) => (
                <button
                  type="button"
                  key={name}
                  onClick={() =>
                    l.act({ Collect: { game: entry.id, name, add: false } })
                  }
                >
                  {text.uncollect} «{name}» · #{entry.id}
                </button>
              ))}
              <button
                type="button"
                onClick={() =>
                  l.board({ Open: { game: entry.id, record: null } })
                }
              >
                {text.openGame} #{entry.id}
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="formats">
        <button
          type="button"
          disabled={!l.query.before}
          onClick={() => l.search({ ...l.query, before: null })}
        >
          {text.firstPage}
        </button>
        <button
          type="button"
          disabled={!l.reply.next}
          onClick={() =>
            l.search({ ...l.query, before: l.reply?.next ?? null })
          }
        >
          {text.nextPage}
        </button>
      </div>
    </>
  );
}

export function Browse({ library: l }: { library: Model }) {
  const [player, setPlayer] = useState(l.query.player);
  const [kind, setKind] = useState<SearchInput["kind"]>(l.query.kind);
  const [result, setResult] = useState(l.query.result ?? "");
  const [collection, setCollection] = useState(l.query.collection ?? "");
  const names = new Set(l.reply?.collections);
  if (collection) names.add(collection);
  return (
    <section
      aria-label={text.savedGames}
      className="browse"
      aria-busy={l.lanes.library.pending}
    >
      <h2>{text.savedGames}</h2>
      {l.reply?.notice === "CollectionFailed" && (
        <p role="alert">{text.CollectionFailed}</p>
      )}
      {(l.reply?.notice === "Collected" || l.reply?.notice === "Removed") && (
        <p role="status">{text[l.reply.notice]}</p>
      )}
      <form
        onSubmit={(event) => {
          event.preventDefault();
          l.search({
            player,
            kind,
            result: result || null,
            before: null,
            collection: collection || null,
          });
        }}
      >
        <label htmlFor="player-search">{text.playerSearch}</label>
        <input
          id="player-search"
          maxLength={256}
          value={player}
          onChange={(event) => setPlayer(event.target.value)}
        />
        <label htmlFor="kind-filter">{text.kindFilter}</label>
        <select
          id="kind-filter"
          value={kind}
          onChange={(event) => {
            const selected = kinds.find(
              (value) => value === event.target.value,
            );
            if (selected) setKind(selected);
          }}
        >
          {kinds.map((value) => (
            <option key={value} value={value}>
              {text[value]}
            </option>
          ))}
        </select>
        <label htmlFor="result-filter">{text.resultFilter}</label>
        <select
          id="result-filter"
          value={result}
          onChange={(event) => setResult(event.target.value)}
        >
          <option value="">{text.anyResult}</option>
          {results.map((value) => (
            <option key={value} value={value}>
              {value}
            </option>
          ))}
        </select>
        <label htmlFor="collection-filter">{text.collection}</label>
        <select
          id="collection-filter"
          value={collection}
          onChange={(event) => setCollection(event.target.value)}
        >
          <option value="">{text.All}</option>
          {Array.from(names, (name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
        <button type="submit">{text.search}</button>
      </form>
      <Entries library={l} />
      {l.lanes.library.failure && (
        <button type="button" onClick={() => l.search(l.query)}>
          {text.retrySearch}
        </button>
      )}
    </section>
  );
}
