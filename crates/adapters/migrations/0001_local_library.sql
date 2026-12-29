CREATE TABLE imports (
    id INTEGER PRIMARY KEY,
    format TEXT NOT NULL CHECK(format IN ('pgn','fen','manual')),
    label TEXT NOT NULL,
    digest BLOB NOT NULL CHECK(length(digest) = 32),
    raw BLOB NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX imports_digest ON imports(format, digest);
CREATE TRIGGER immutable_import BEFORE UPDATE ON imports
BEGIN SELECT RAISE(ABORT, 'immutable import'); END;
CREATE TRIGGER retain_import BEFORE DELETE ON imports
BEGIN SELECT RAISE(ABORT, 'immutable import'); END;

CREATE TABLE games (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('game','study')),
    white TEXT NOT NULL,
    black TEXT NOT NULL,
    played_on TEXT NOT NULL,
    root_fen TEXT NOT NULL,
    moves TEXT NOT NULL,
    result TEXT NOT NULL,
    context TEXT NOT NULL,
    ambiguous_with INTEGER REFERENCES games(id),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX game_identity ON games(kind, white, black, played_on, root_fen, result);

CREATE TABLE records (
    id INTEGER PRIMARY KEY,
    import_id INTEGER NOT NULL REFERENCES imports(id),
    ordinal INTEGER NOT NULL CHECK(ordinal > 0),
    byte_start INTEGER NOT NULL,
    byte_len INTEGER NOT NULL CHECK(byte_len > 0),
    digest BLOB NOT NULL,
    game_id INTEGER REFERENCES games(id),
    tags TEXT,
    error_ply INTEGER,
    problem TEXT,
    CHECK((game_id IS NULL) = (problem IS NOT NULL)),
    UNIQUE(import_id, ordinal)
);
CREATE INDEX game_records ON records(game_id);
CREATE INDEX record_digest ON records(digest);

CREATE TABLE positions (
    id INTEGER PRIMARY KEY,
    lookup BLOB NOT NULL,
    fen TEXT NOT NULL,
    UNIQUE(lookup, fen)
);
CREATE TABLE nodes (
    id INTEGER PRIMARY KEY,
    record_id INTEGER NOT NULL REFERENCES records(id),
    parent INTEGER,
    branch INTEGER NOT NULL CHECK(branch >= 0),
    ply INTEGER NOT NULL CHECK(ply >= 0),
    position_id INTEGER NOT NULL REFERENCES positions(id),
    uci TEXT,
    san TEXT,
    comments TEXT NOT NULL,
    nags BLOB NOT NULL,
    UNIQUE(record_id, id),
    FOREIGN KEY(record_id, parent) REFERENCES nodes(record_id, id),
    UNIQUE(record_id, parent, branch),
    CHECK((parent IS NULL) = (ply = 0)),
    CHECK((uci IS NULL) = (ply = 0) AND (san IS NULL) = (ply = 0))
);
CREATE UNIQUE INDEX one_root ON nodes(record_id) WHERE parent IS NULL;
