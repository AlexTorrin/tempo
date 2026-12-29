# 0011 · Local SQLite snapshots (01B.4)

Settings uses the existing main-window `local_library` command. `Backup`,
`ListBackups` and `Restore` are mutually exclusive with board edits and
imports. No plugin capability or filesystem command is added. React shows
localized keyboard controls, requires confirmation, and never retries a
destructive request automatically. A rejected transport can leave the outcome
unknown; refresh before retrying.

The SQLite adapter owns app-data `backups/`. A blocking worker uses SQLite's
online backup API through the same pinned `libsqlite3-sys` as SQLx, locking
both handles through finish. This includes committed WAL data. A checked,
closed single file is published without overwrite under a millisecond
timestamp and SHA-256 digest. The digest detects accidental changes; it
does not authenticate files. Use only trusted local copies. Backups are
unencrypted and exclude external exports, credentials and UI preferences.

Restore accepts a generated basename only. Copy the regular file into a fresh
temporary file, verify its digest and attach it on a dedicated connection
with trusted schema disabled. Require matching schema and migration history,
SQLite integrity, foreign keys, singleton state and valid annotation JSON.
Under `BEGIN IMMEDIATE`, reject stale library or board revisions even when no
board is open. Replace rows in dependency order, recreate the import deletion
guard in the same transaction, advance both revisions and read back the
summary and cursor before commit. Failures roll back. Keeping the live file
in place preserves pooled connections and WAL coordination.

No schema migration is required. Future schema changes must review the
restore table list and compatibility checks. Recovery requires a working
Tempo profile with matching migrations; a fresh profile can use files
copied into its backups directory. Large restores need temporary disk space
and can hold the SQLite write lock for the duration of replacement.
