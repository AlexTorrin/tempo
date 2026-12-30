import { useEffect, useRef, useState } from "react";
import { FileUp, HardDrive, Import, X } from "lucide-react";
import { text } from "../../shared/i18n";
import {
  localLibrary,
  selectedPgn,
  type InputKind,
  type LibraryReply,
  type LibraryAction,
  type Source,
  type SearchInput,
  type WorkspaceAction,
} from "../../shared/ipc";
import { Accounts } from "./Accounts";
import { Browse } from "./Browse";
import { Board } from "./Board";
import { Coach, useCoach } from "./Coach";

const initialQuery: SearchInput = {
  player: "",
  kind: "All",
  result: null,
  before: null,
  collection: null,
};
const hints = { Pgn: text.pgnHint, Fen: text.fenHint, Manual: text.manualHint };
const samples = {
  Pgn: "1. e4 e5 2. Nf3 Nc6 *",
  Fen: "7k/8/8/8/8/8/8/7K b - - 0 42",
  Manual: "e4 e5 Nf3 Nc6",
};

function refreshTarget(action: LibraryAction | null) {
  if (!action || typeof action !== "object" || !("Accounts" in action))
    return "";
  const request = action.Accounts;
  return typeof request === "object" && "Refresh" in request
    ? request.Refresh.username
    : "";
}

export function useLibrary() {
  const [reply, setReply] = useState<LibraryReply>();
  const [failure, setFailure] = useState("");
  const [refreshing, setRefreshing] = useState("");
  const [pending, setPending] = useState(true);
  const [kind, setKind] = useState<InputKind>("Pgn");
  const [drafts, setDrafts] = useState({ Pgn: "", Fen: "", Manual: "" });
  const [file, setFile] = useState<Source>();
  const [report, setReport] = useState("");
  const [query, setQuery] = useState(initialQuery);
  const generation = useRef(0);
  const [statusFailed, setStatusFailed] = useState(false);
  const coach = useCoach(
    reply?.board?.revision ?? reply?.board?.view?.revision ?? "0",
    reply?.revision ?? "0",
    () => void send(null, reply?.revision ?? "0"),
  );

  useEffect(() => {
    if (pending || !reply?.progress) return;
    const scheduled = !reply.offline && reply.accounts.some((a) => a.minutes);
    if (!scheduled && !reply.progress.nodes) return;
    const active = generation.current;
    let disposed = false;
    let timer = window.setTimeout(update, 3000);
    function update() {
      if (!reply) return;
      void localLibrary(reply.revision, null, query).then(
        ({
          progress,
          accounts,
          games,
          studies,
          entries,
          next,
          revision,
          offline,
        }) => {
          if (disposed || generation.current !== active) return;
          setStatusFailed(false);
          setReply({
            ...reply,
            progress,
            accounts,
            games,
            studies,
            entries,
            next,
            revision,
            offline,
          });
        },
        () => {
          if (disposed || generation.current !== active) return;
          setStatusFailed(true);
          timer = window.setTimeout(update, 3000);
        },
      );
    }
    return () => {
      disposed = true;
      window.clearTimeout(timer);
    };
  }, [reply, pending, query]);

  async function send(
    source: Source | null,
    revision: string,
    search: SearchInput = query,
    board: { revision: string; action: WorkspaceAction } | null = null,
    action: LibraryAction | null = null,
  ) {
    const active = ++generation.current;
    setRefreshing(refreshTarget(action));
    setPending(true);
    setFailure("");
    setReport("");
    try {
      const result = await localLibrary(
        revision,
        source,
        search,
        board,
        action,
      );
      if (active !== generation.current) return;
      setReply(result);
      setStatusFailed(false);
      setReport(source?.label ?? "");
    } catch {
      if (active === generation.current) setFailure(text.failed);
    } finally {
      if (active === generation.current) {
        setPending(false);
        setRefreshing("");
      }
    }
  }
  useEffect(() => {
    void send(null, "0");
    return () => {
      generation.current++;
    };
  }, []);

  function reset() {
    if (reply && failure === text.fileError) setFailure("");
    setReport("");
  }
  async function choose(selected: File) {
    reset();
    setPending(true);
    try {
      setFile(await selectedPgn(selected));
    } catch {
      setFailure(text.fileError);
    } finally {
      setPending(false);
    }
  }
  function submit(raw: string) {
    if (!reply) return void send(null, "0", query);
    const source =
      kind === "Pgn" && file ? file : { kind, label: text[kind], raw };
    const first = { ...query, before: null };
    setQuery(first);
    void send(source, reply.revision, first);
  }
  return {
    coach,
    reply,
    statusFailed,
    failure,
    pending: pending || coach.busy,
    refreshing,
    kind,
    report,
    query,
    backup: (action: LibraryAction) => {
      const restore = typeof action === "object" && "Restore" in action;
      if (restore) coach.select("");
      void send(
        null,
        reply?.revision ?? "0",
        restore ? initialQuery : query,
        null,
        action,
      );
      if (restore) setQuery(initialQuery);
    },
    act: (action: LibraryAction) => {
      if (!reply) return;
      if (
        typeof action === "object" &&
        "Accounts" in action &&
        typeof action.Accounts === "object" &&
        "Configure" in action.Accounts
      )
        coach.select("");
      const next = refreshTarget(action) ? { ...query, before: null } : query;
      setQuery(next);
      void send(null, reply.revision, next, null, action);
    },
    board: (action: WorkspaceAction) => {
      coach.reset();
      void send(null, reply?.revision ?? "0", query, {
        revision: reply?.board?.revision ?? reply?.board?.view?.revision ?? "0",
        action,
      });
    },
    search: (next: SearchInput) => {
      setQuery(next);
      void send(null, reply?.revision ?? "0", next);
    },
    choose,
    submit,
    file: kind === "Pgn" ? file : undefined,
    remove: () => {
      reset();
      setFile(undefined);
    },
    changeKind: (next: InputKind) => {
      reset();
      setKind(next);
    },
    draft: drafts[kind],
    edit: (value: string) => {
      reset();
      setDrafts({ ...drafts, [kind]: value });
    },
  };
}

type Model = ReturnType<typeof useLibrary>;

function SourceActions({ library: l }: { library: Model }) {
  const [name, setName] = useState("");
  const [comments, setComments] = useState(true);
  const view = l.reply?.board?.view;
  if (!view) return null;
  const { game, record, revision } = view;
  return (
    <form
      className="source-actions"
      onSubmit={(event) => {
        event.preventDefault();
        l.act({ Collect: { game, name, add: true } });
      }}
    >
      <fieldset disabled={l.pending || !!l.failure}>
        <legend>
          {text.game} #{game} · {text.sourceRecord} #{record}
        </legend>
        <label htmlFor="collection-name">{text.collectionName}</label>
        <input
          id="collection-name"
          list="collection-list"
          maxLength={64}
          required
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
        <datalist id="collection-list">
          {l.reply?.collections?.map((value) => (
            <option key={value} value={value} />
          ))}
        </datalist>
        <button type="submit" disabled={!name.trim()}>
          {text.collect}
        </button>
        <p>{text.exportHint}</p>
        <label>
          <input
            type="checkbox"
            checked={comments}
            onChange={(event) => setComments(event.target.checked)}
          />{" "}
          {text.withComments}
        </label>
        <button
          type="button"
          onClick={() => l.act({ Export: { record, revision, comments } })}
        >
          {text.exportPgn}
        </button>
      </fieldset>
      {l.reply?.exported && (
        <p role="status">
          {text.exported}: {l.reply.exported}
        </p>
      )}
      {l.reply?.notice === "ExportFailed" && (
        <p role="alert">{text.ExportFailed}</p>
      )}
    </form>
  );
}

function Editor({ library: l }: { library: Model }) {
  const picker = useRef<HTMLInputElement>(null);
  return (
    <>
      <div role="group" aria-label={text.format} className="formats">
        {(["Pgn", "Fen", "Manual"] as const).map((kind) => (
          <button
            type="button"
            key={kind}
            aria-pressed={kind === l.kind}
            onClick={() => l.changeKind(kind)}
          >
            {text[kind]}
          </button>
        ))}
      </div>
      <label htmlFor="notation">{hints[l.kind]}</label>
      {l.file ? (
        <div className="file">
          {l.file.label}
          <button type="button" aria-label={text.remove} onClick={l.remove}>
            <X aria-hidden />
          </button>
        </div>
      ) : (
        <textarea
          key={l.kind}
          id="notation"
          name="notation"
          rows={5}
          spellCheck={false}
          value={l.draft}
          placeholder={samples[l.kind]}
          onChange={(event) => l.edit(event.target.value)}
        />
      )}
      {l.kind === "Pgn" && !l.file && (
        <>
          <input
            hidden
            ref={picker}
            type="file"
            accept=".pgn"
            onChange={(event) => {
              const selected = event.target.files?.[0];
              if (selected) void l.choose(selected);
              event.target.value = "";
            }}
          />
          <button
            className="choose"
            type="button"
            onClick={() => picker.current?.click()}
          >
            <FileUp aria-hidden />
            {text.choose}
          </button>
        </>
      )}
    </>
  );
}

function Report({ reply, label }: { reply: LibraryReply; label: string }) {
  if (reply.notice !== "Ready") return <p role="alert">{text[reply.notice]}</p>;
  return (
    <section className="report" aria-label={text.report}>
      <h3>
        {text.report} · {label}
      </h3>
      <ol>
        {reply.rows.map((row) => (
          <li key={row.ordinal} className={row.ply === null ? "" : "rejected"}>
            {text.record} {row.ordinal}
            {row.ply ? ` · ${text.ply} ${row.ply}` : ""} — {text[row.outcome]}
          </li>
        ))}
      </ol>
    </section>
  );
}

function Totals({ reply }: { reply?: LibraryReply }) {
  if (!reply) return null;
  return (
    <div className="totals">
      {reply.games === "0" && reply.studies === "0"
        ? text.empty
        : `${text.totals}: ${reply.games} · ${text.studies}: ${reply.studies}`}
    </div>
  );
}

function Workspace({
  library: l,
  analysis,
}: {
  library: Model;
  analysis?: boolean;
}) {
  const coach = l.reply && (
    <Coach
      model={l.coach}
      reply={l.reply}
      disabled={l.pending || !!l.failure}
    />
  );
  return (
    <>
      {!l.reply?.board?.view && coach}
      {l.reply?.board && (
        <Board
          coachPanel={coach}
          analysis={analysis}
          coach={l.coach}
          state={l.reply.board}
          pending={l.pending}
          unavailable={!!l.failure}
          act={l.board}
          refresh={() => l.search(l.query)}
        />
      )}
    </>
  );
}

export function Games({
  library: l,
  analysis,
}: {
  library: Model;
  analysis?: boolean;
}) {
  return (
    <div className="games">
      <Workspace library={l} analysis={analysis} />
      <div id="mode-games" tabIndex={-1}>
        <SourceActions library={l} />
        <div className="overview">
          <Totals reply={l.reply} />
          <span>
            <HardDrive size={16} aria-hidden />
            {text.local}
          </span>
        </div>
        <Browse library={l} />
        <form
          onSubmit={(event) => {
            event.preventDefault();
            const raw = new FormData(event.currentTarget).get("notation");
            l.submit(typeof raw === "string" ? raw : "");
          }}
        >
          <h2>{text.importTitle}</h2>
          <fieldset disabled={l.pending || !l.reply}>
            <Editor library={l} />
          </fieldset>
          {l.failure && <p role="alert">{l.failure}</p>}
          <button className="submit" disabled={l.pending} type="submit">
            <Import aria-hidden />
            {l.failure === text.failed ? text.retry : text.save}
          </button>
        </form>
        <div role="status" aria-live="polite">
          {l.pending && (l.reply ? text.saving : text.loading)}
          {l.reply && l.report && <Report reply={l.reply} label={l.report} />}
        </div>
        {l.reply?.accounts && (
          <Accounts
            statusFailed={l.statusFailed}
            reply={l.reply}
            pending={l.pending}
            refreshing={l.refreshing}
            act={l.act}
          />
        )}
      </div>
    </div>
  );
}
