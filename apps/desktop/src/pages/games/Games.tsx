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
import { Chat, Coach, useCoach } from "./Coach";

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

type Lane = "board" | "library" | "accounts";

function refreshTarget(action: LibraryAction | null) {
  if (!action || typeof action !== "object" || !("Accounts" in action))
    return "";
  const request = action.Accounts;
  return typeof request === "object" && "Refresh" in request
    ? request.Refresh.username
    : "";
}

function laneOfAction(action: LibraryAction | null): Lane {
  return action && typeof action === "object" && "Accounts" in action
    ? "accounts"
    : "library";
}

type BoardRequest = { revision: string; action: WorkspaceAction };

function boardRevision(value: LibraryReply) {
  return BigInt(value.board?.revision ?? value.board?.view?.revision ?? "0");
}

function mergeReply(
  prev: LibraryReply | undefined,
  result: LibraryReply,
  lane: Lane,
  otherLaneUnchanged: boolean,
): LibraryReply {
  if (!prev) return result;
  const delta = boardRevision(result) - boardRevision(prev);
  const older = BigInt(result.revision) < BigInt(prev.revision);
  const { revision, games, studies, collections } = older ? prev : result;
  const summary = { revision, games, studies, collections };
  // Saving a coach turn can advance the library revision without changing the board.
  if (lane === "board")
    return {
      ...prev,
      ...summary,
      board: delta < 0 ? prev.board : result.board,
    };

  const board = delta > 0 ? result.board : prev.board;
  if (lane === "accounts") {
    const { entries, next } = otherLaneUnchanged && !older ? result : prev;
    return {
      ...prev,
      ...summary,
      board,
      entries,
      next,
      accounts: result.accounts,
      offline: result.offline,
      progress: result.progress,
      account_result: result.account_result,
    };
  }
  if (result.notice === "Restored") return { ...result, board };
  const status = otherLaneUnchanged && !older ? result : prev;
  return {
    ...result,
    ...summary,
    board,
    accounts: status.accounts,
    offline: status.offline,
    progress: status.progress,
    account_result: prev.account_result,
  };
}

export function useLibrary() {
  const [reply, setReply] = useState<LibraryReply>();
  const [busy, setBusy] = useState<Record<Lane, boolean>>({
    board: false,
    library: false,
    accounts: false,
  });
  const [laneFailure, setLaneFailure] = useState<Record<Lane, string>>({
    board: "",
    library: "",
    accounts: "",
  });
  const [refreshing, setRefreshing] = useState("");
  const [kind, setKind] = useState<InputKind>("Pgn");
  const [drafts, setDrafts] = useState({ Pgn: "", Fen: "", Manual: "" });
  const [file, setFile] = useState<Source>();
  const [report, setReport] = useState("");
  const [query, setQuery] = useState(initialQuery);
  const generations = useRef<Record<Lane, number>>({
    board: 0,
    library: 0,
    accounts: 0,
  });
  const pollSeq = useRef(0);
  const retryOpen = useRef<BoardRequest | null>(null);
  const [lastAccount, setLastAccount] = useState<LibraryAction>();
  const [statusFailed, setStatusFailed] = useState(false);
  const coach = useCoach(
    reply?.board?.revision ?? reply?.board?.view?.revision ?? "0",
    reply?.revision ?? "0",
    () => void send("board", null, reply?.revision ?? "0"),
  );

  function setLaneBusy(lane: Lane, value: boolean) {
    setBusy((prev) => ({ ...prev, [lane]: value }));
  }
  function setLaneFailureValue(lane: Lane, value: string) {
    setLaneFailure((prev) => ({ ...prev, [lane]: value }));
  }

  useEffect(() => {
    if (busy.library || !reply?.progress) return;
    const scheduled = !reply.offline && reply.accounts.some((a) => a.minutes);
    if (!scheduled && !reply.progress.nodes) return;
    const seq = ++pollSeq.current;
    let timer = window.setTimeout(update, 3000);
    function update() {
      if (!reply || pollSeq.current !== seq) return;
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
          if (pollSeq.current !== seq) return;
          setStatusFailed(false);
          setReply((prev) =>
            prev && BigInt(revision) >= BigInt(prev.revision)
              ? {
                  ...prev,
                  progress,
                  accounts,
                  games,
                  studies,
                  entries,
                  next,
                  revision,
                  offline,
                }
              : prev,
          );
        },
        () => {
          if (pollSeq.current !== seq) return;
          setStatusFailed(true);
          timer = window.setTimeout(update, 3000);
        },
      );
    }
    return () => {
      pollSeq.current++;
      window.clearTimeout(timer);
    };
  }, [reply, busy.library, query]);

  function begin(
    lane: Lane,
    board: BoardRequest | null,
    action: LibraryAction | null,
  ) {
    if (lane === "board")
      retryOpen.current =
        board && typeof board.action === "object" && "Open" in board.action
          ? board
          : null;
    if (lane === "accounts") setRefreshing(refreshTarget(action));
    setLaneBusy(lane, true);
    setLaneFailureValue(lane, "");
    if (lane === "library") setReport("");
    const other = lane === "accounts" ? "library" : "accounts";
    const generation = generations.current[other];
    return () => !busy[other] && generation === generations.current[other];
  }

  async function send(
    lane: Lane,
    source: Source | null,
    revision: string,
    search: SearchInput = query,
    board: BoardRequest | null = null,
    action: LibraryAction | null = null,
  ) {
    const active = ++generations.current[lane];
    const otherLaneUnchanged = begin(lane, board, action);
    const outcome = await localLibrary(
      revision,
      source,
      search,
      board,
      action,
    ).then(
      (value) => ({ ok: true as const, value }),
      () => ({ ok: false as const }),
    );
    if (active !== generations.current[lane]) return;
    if (outcome.ok) {
      const unchanged = otherLaneUnchanged();
      setReply((prev) => mergeReply(prev, outcome.value, lane, unchanged));
      if (lane !== "board") setStatusFailed(false);
      if (lane === "library") setReport(source?.label ?? "");
    } else setLaneFailureValue(lane, text.failed);
    setLaneBusy(lane, false);
    if (lane === "accounts") setRefreshing("");
  }
  useEffect(() => {
    void send("library", null, "0");
    return () => {
      generations.current.board++;
      generations.current.library++;
      generations.current.accounts++;
    };
  }, []);

  function reset() {
    if (reply && laneFailure.library === text.fileError)
      setLaneFailureValue("library", "");
    setReport("");
  }
  async function choose(selected: File) {
    reset();
    setLaneBusy("library", true);
    try {
      setFile(await selectedPgn(selected));
    } catch {
      setLaneFailureValue("library", text.fileError);
    } finally {
      setLaneBusy("library", false);
    }
  }
  function submit(raw: string) {
    if (!reply) return void send("library", null, "0", query);
    const source =
      kind === "Pgn" && file ? file : { kind, label: text[kind], raw };
    const first = { ...query, before: null };
    setQuery(first);
    void send("library", source, reply.revision, first);
  }
  function retryAccount() {
    if (!reply || !lastAccount) return;
    void send("accounts", null, reply.revision, query, null, lastAccount);
  }
  return {
    coach,
    reply,
    statusFailed,
    lanes: {
      board: { pending: busy.board, failure: laneFailure.board },
      library: { pending: busy.library, failure: laneFailure.library },
      accounts: { pending: busy.accounts, failure: laneFailure.accounts },
    },
    refreshing,
    kind,
    report,
    query,
    backup: (action: LibraryAction) => {
      const restore = typeof action === "object" && "Restore" in action;
      if (restore) coach.select("");
      void send(
        "library",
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
      const lane = laneOfAction(action);
      if (lane === "accounts") setLastAccount(action);
      if (
        lane === "accounts" &&
        typeof action === "object" &&
        "Accounts" in action &&
        typeof action.Accounts === "object" &&
        "Configure" in action.Accounts
      )
        coach.select("");
      const next = refreshTarget(action) ? { ...query, before: null } : query;
      setQuery(next);
      void send(lane, null, reply.revision, next, null, action);
    },
    board: (action: WorkspaceAction) => {
      coach.reset();
      void send("board", null, reply?.revision ?? "0", query, {
        revision: reply?.board?.revision ?? reply?.board?.view?.revision ?? "0",
        action,
      });
    },
    refreshBoard: () => {
      void send(
        "board",
        null,
        reply?.revision ?? "0",
        query,
        reply?.board?.view ? null : retryOpen.current,
      );
    },
    search: (next: SearchInput) => {
      setQuery(next);
      void send("library", null, reply?.revision ?? "0", next);
    },
    retryAccount,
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
  if (!view || view.temporary) return null;
  const { game, record, revision } = view;
  return (
    <form
      className="source-actions"
      onSubmit={(event) => {
        event.preventDefault();
        l.act({ Collect: { game, name, add: true } });
      }}
    >
      <fieldset disabled={l.lanes.library.pending || !!l.lanes.library.failure}>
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
  active,
}: {
  library: Model;
  active: boolean;
}) {
  return (
    <>
      {l.reply?.board && (
        <Board
          secondaryActions={<TemporarySave library={l} />}
          active={active}
          coachPanel={<Chat visible={active} model={l.coach} reply={l.reply} />}
          coach={l.coach}
          state={l.reply.board}
          pending={l.lanes.board.pending}
          unavailable={!!l.lanes.board.failure}
          act={l.board}
          refresh={l.refreshBoard}
        />
      )}
    </>
  );
}

export function Games({
  library: l,
  mode = "games",
  analyze,
}: {
  library: Model;
  mode?: string;
  analyze?: () => void;
}) {
  const catalog =
    mode === "games" ||
    (mode === "analysis" && !l.reply?.board?.view && !!l.reply);
  const coach = mode === "coach";
  const library = {
    ...l,
    board(action: WorkspaceAction) {
      l.board(action);
      analyze?.();
    },
  };
  useEffect(() => {
    if (mode === "coach" && l.coach.lesson) analyze?.();
  }, [mode, l.coach.lesson, analyze]);
  return (
    <div className="games">
      <div hidden={mode !== "analysis"}>
        <Workspace library={l} active={mode === "analysis"} />
      </div>
      {!l.reply && !catalog && <LibraryStatus library={l} />}
      {coach && l.reply && <Coach model={l.coach} reply={l.reply} />}
      <div id="mode-games" hidden={!catalog} tabIndex={-1}>
        <Catalog library={library} />
      </div>
    </div>
  );
}

function LibraryStatus({ library: l }: { library: Model }) {
  if (!l.lanes.library.failure) return <p role="status">{text.loading}</p>;
  return (
    <div role="alert">
      {l.lanes.library.failure}
      <button onClick={() => l.submit("")}>{text.retry}</button>
    </div>
  );
}

function DefaultAction({ library: l }: { library: Model }) {
  const view = l.reply?.board?.view;
  return (
    view &&
    !view.temporary && (
      <button
        disabled={l.lanes.board.pending}
        onClick={() => l.board("Default")}
      >
        {text.defaultBoard}
      </button>
    )
  );
}

function Catalog({ library: l }: { library: Model }) {
  return (
    <>
      <DefaultAction library={l} />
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
        <fieldset disabled={l.lanes.library.pending || !l.reply}>
          <Editor library={l} />
        </fieldset>
        {l.lanes.library.failure && (
          <p role="alert">{l.lanes.library.failure}</p>
        )}
        <button
          className="submit"
          disabled={l.lanes.library.pending}
          type="submit"
        >
          <Import aria-hidden />
          {l.lanes.library.failure === text.failed ? text.retry : text.save}
        </button>
      </form>
      <div role="status" aria-live="polite">
        {l.lanes.library.pending && (l.reply ? text.saving : text.loading)}
        {l.reply && l.report && <Report reply={l.reply} label={l.report} />}
      </div>
      {l.reply?.accounts && (
        <Accounts
          statusFailed={l.statusFailed}
          reply={l.reply}
          pending={l.lanes.accounts.pending}
          failure={l.lanes.accounts.failure}
          retry={l.retryAccount}
          refreshing={l.refreshing}
          act={l.act}
        />
      )}
    </>
  );
}

function TemporarySave({ library: l }: { library: Model }) {
  const view = l.reply?.board?.view;
  if (!view?.temporary) return null;
  return (
    <section aria-label={text.saveTemporary}>
      <button
        type="button"
        disabled={[
          l.lanes.library.pending,
          l.lanes.board.pending,
          l.lanes.board.failure,
          view.path.length + view.children.length <= 1,
        ].some(Boolean)}
        onClick={() => l.act({ SaveTemporary: { board: view.revision } })}
      >
        {text.saveTemporary}
      </button>
      <TemporaryFeedback notice={l.reply?.notice ?? "Ready"} />
      {l.lanes.library.failure && <p role="alert">{l.lanes.library.failure}</p>}
    </section>
  );
}

function TemporaryFeedback({ notice }: Pick<LibraryReply, "notice">) {
  if (
    notice !== "TemporarySaved" &&
    notice !== "TemporarySaveFailed" &&
    notice !== "Conflict"
  )
    return null;
  return (
    <p role={notice === "TemporarySaved" ? "status" : "alert"}>
      {text[notice]}
    </p>
  );
}
