CREATE TABLE sync_cursors (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(id),
    position INTEGER NOT NULL CHECK(position >= 0),
    paging INTEGER NOT NULL CHECK(paging IN (0,1))
);

CREATE TABLE host_backoff (
    platform TEXT PRIMARY KEY CHECK(platform IN ('lichess','chess.com')),
    retry_at INTEGER NOT NULL CHECK(retry_at >= 0)
);
