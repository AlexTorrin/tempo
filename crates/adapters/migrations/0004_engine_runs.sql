CREATE TABLE engine_runs (
    id INTEGER PRIMARY KEY,
    completed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    compatibility TEXT NOT NULL CHECK (json_valid(compatibility)),
    evidence TEXT NOT NULL CHECK (json_valid(evidence)),
    checksum BLOB NOT NULL CHECK (length(checksum) = 32)
) STRICT;
CREATE INDEX engine_compatible ON engine_runs(compatibility, id DESC);
