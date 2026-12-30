CREATE TABLE dialogue_turns (
    id INTEGER PRIMARY KEY,
    previous INTEGER REFERENCES dialogue_turns(id) CHECK(previous < id),
    depth INTEGER NOT NULL CHECK(depth BETWEEN 1 AND 256),
    player TEXT NOT NULL CHECK(length(CAST(player AS BLOB)) BETWEEN 1 AND 4096),
    coach TEXT NOT NULL CHECK(length(CAST(coach AS BLOB)) BETWEEN 1 AND 4096),
    created INTEGER NOT NULL DEFAULT (unixepoch()),
    board_revision INTEGER NOT NULL CHECK(board_revision > 0),
    record_id INTEGER NOT NULL REFERENCES records(id),
    source_node INTEGER,
    review_node INTEGER,
    black INTEGER NOT NULL CHECK(black IN (0,1)),
    fen TEXT NOT NULL,
    CHECK((source_node IS NULL) != (review_node IS NULL)),
    FOREIGN KEY(record_id,source_node) REFERENCES nodes(record_id,id),
    FOREIGN KEY(record_id,review_node) REFERENCES review_nodes(record_id,id)
) STRICT;

CREATE TABLE dialogue_sessions (
    id INTEGER PRIMARY KEY,
    parent INTEGER REFERENCES dialogue_sessions(id) CHECK(parent < id),
    fork_turn INTEGER REFERENCES dialogue_turns(id),
    head INTEGER NOT NULL REFERENCES dialogue_turns(id),
    touched INTEGER NOT NULL UNIQUE,
    CHECK((parent IS NULL) = (fork_turn IS NULL))
) STRICT;
