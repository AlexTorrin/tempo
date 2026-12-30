CREATE TABLE memories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    scope INTEGER NOT NULL CHECK(scope BETWEEN 1 AND 4),
    node INTEGER REFERENCES nodes(id),
    body TEXT NOT NULL CHECK(length(body) BETWEEN 1 AND 4096),
    reviewed INTEGER NOT NULL DEFAULT (unixepoch()),
    kind TEXT NOT NULL CHECK(kind IN ('player','pattern','summary')),
    sample INTEGER,
    exceptions INTEGER,
    confidence INTEGER,
    CHECK(scope <> 1 OR node IS NOT NULL),
    CHECK(kind <> 'summary' OR scope = 4),
    CHECK(CASE WHEN kind = 'pattern' THEN
        node IS NOT NULL AND sample IS NOT NULL AND exceptions IS NOT NULL
        AND confidence IS NOT NULL AND sample BETWEEN 1 AND 4294967295
        AND exceptions BETWEEN 0 AND sample-1 AND confidence BETWEEN 0 AND 100
        ELSE sample IS NULL AND exceptions IS NULL AND confidence IS NULL END)
) STRICT;
CREATE INDEX memories_source ON memories(scope,node,reviewed);

CREATE TABLE memory_inputs (
    summary INTEGER NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
    input INTEGER NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
    PRIMARY KEY(summary,input),
    CHECK(input < summary)
) STRICT;
CREATE INDEX memory_dependents ON memory_inputs(input);
CREATE VIRTUAL TABLE memory_search USING fts5(body);
