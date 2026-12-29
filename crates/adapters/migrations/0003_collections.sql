CREATE TABLE memberships (
    name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 64),
    game_id INTEGER NOT NULL REFERENCES games(id),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    PRIMARY KEY(name, game_id)
);
CREATE INDEX game_memberships ON memberships(game_id, name);
CREATE TABLE collection_state (
    id INTEGER PRIMARY KEY CHECK(id=1),
    revision INTEGER NOT NULL CHECK(revision>=0)
);
INSERT INTO collection_state VALUES(1,0);
