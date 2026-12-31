import { Memories } from "./Memories";
import { StockfishSettings } from "../../features/stockfish";
import { Models } from "./Models";
import { useEffect, useState } from "react";
import { RotateCw } from "lucide-react";
import {
  getAppInfo,
  type AppInfo,
  type LibraryAction,
  type SearchInput,
  type LibraryReply,
} from "../../shared/ipc";
import { text } from "../../shared/i18n";

type Controls = {
  reply?: LibraryReply;
  lanes: { library: { pending: boolean; failure: string } };
  backup: (action: LibraryAction) => void;
  query: SearchInput;
  search: (query: SearchInput) => void;
};

function About() {
  const [attempt, setAttempt] = useState(0);
  const [info, setInfo] = useState<AppInfo | "error" | null>(null);

  useEffect(() => {
    let active = true;
    void getAppInfo().then(
      (result) => {
        if (active) setInfo(result);
      },
      () => {
        if (active) setInfo("error");
      },
    );
    return () => {
      active = false;
    };
  }, [attempt]);

  return (
    <>
      <h2>{text.about}</h2>
      {!info ? (
        <p role="status">{text.loading}</p>
      ) : info === "error" ? (
        <>
          <p role="alert">{text.error}</p>
          <button
            onClick={() => {
              setInfo(null);
              setAttempt(attempt + 1);
            }}
          >
            <RotateCw aria-hidden size={16} />
            {text.retry}
          </button>
        </>
      ) : (
        <dl>
          <dt>{text.version}</dt>
          <dd>{info.version}</dd>
          <dt>{text.platform}</dt>
          <dd>{info.platform}</dd>
        </dl>
      )}
    </>
  );
}

export function Settings({ library }: { library: Controls }) {
  return (
    <section className="settings" id="mode-settings" tabIndex={-1}>
      <About />
      <StockfishSettings
        revision={library.reply?.board?.revision}
        disabled={library.lanes.library.pending}
      />
      <Backups
        reply={library.reply}
        pending={library.lanes.library.pending}
        failure={library.lanes.library.failure}
        backup={library.backup}
      />
      <Memories
        key={
          library.reply?.notice === "Restored" ? library.reply.request : "live"
        }
        view={library.reply?.board?.view ?? null}
        refresh={() => library.search(library.query)}
      />
      <Models offline={library.reply?.offline ?? true} />
    </section>
  );
}

function Backups({
  reply,
  pending,
  failure,
  backup,
}: Pick<Controls, "reply" | "backup"> & { pending: boolean; failure: string }) {
  const [listed, setListed] = useState(false);
  const notice = reply?.notice;
  const failed =
    notice === "BackupFailed" ||
    notice === "RestoreFailed" ||
    notice === "Conflict";
  return (
    <section className="backups">
      <h2>{text.backups}</h2>
      <p>{text.backupHint}</p>
      <button disabled={pending || !reply} onClick={() => backup("Backup")}>
        {text.createBackup}
      </button>
      <button
        disabled={pending}
        onClick={() => {
          setListed(true);
          backup("ListBackups");
        }}
      >
        {text.listBackups}
      </button>
      {pending ? (
        <p role="status">{text.loading}</p>
      ) : failure ? (
        <p role="alert">{text.backupUnknown}</p>
      ) : failed ? (
        <p role="alert">{text[notice]}</p>
      ) : (
        reply && (
          <Snapshot
            key={`${reply.request}:${reply.revision}`}
            reply={reply}
            backup={backup}
            listed={listed}
          />
        )
      )}
    </section>
  );
}

function Snapshot({
  reply,
  backup,
  listed,
}: Pick<Controls, "backup"> & { reply: LibraryReply; listed: boolean }) {
  const [name, setName] = useState(reply.backups?.[0]);
  const [confirm, setConfirm] = useState(false);
  if (reply.notice === "Restored") return <p role="status">{text.Restored}</p>;
  if (!name) return listed ? <p role="status">{text.noBackups}</p> : null;
  return (
    <>
      {reply.notice === "BackupCreated" && (
        <p role="status">{text.BackupCreated}</p>
      )}
      <label>
        {text.selectBackup}
        <select
          disabled={confirm}
          value={name}
          onChange={(e) => setName(e.target.value)}
        >
          {reply.backups.map((file) => (
            <option key={file} value={file}>
              {new Date(Number(file.slice(0, 13))).toLocaleString(
                document.documentElement.lang === "en" ? "en" : "ru",
              )}{" "}
              · {file.slice(14, 22)}
            </option>
          ))}
        </select>
      </label>
      <code>backups/{name}</code>
      {confirm ? (
        <>
          <p role="alert">{text.restoreWarning}</p>
          <button onClick={() => setConfirm(false)}>
            {text.cancelRestore}
          </button>
          <button
            onClick={() =>
              backup({ Restore: { name, board: reply.board.revision } })
            }
          >
            {text.confirmRestore}
          </button>
        </>
      ) : (
        <button onClick={() => setConfirm(true)}>{text.restore}</button>
      )}
    </>
  );
}
