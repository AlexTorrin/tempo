-- User hypotheses are overlays. Imported nodes and source bytes are never edited.
CREATE TABLE review_nodes (
    id INTEGER PRIMARY KEY,
    record_id INTEGER NOT NULL REFERENCES records(id),
    source_parent INTEGER,
    review_parent INTEGER,
    ply INTEGER NOT NULL CHECK(ply > 0 AND ply <= 10000),
    fen TEXT NOT NULL,
    uci TEXT NOT NULL,
    san TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    CHECK((source_parent IS NULL) != (review_parent IS NULL)),
    UNIQUE(record_id,id),
    FOREIGN KEY(record_id,source_parent) REFERENCES nodes(record_id,id),
    FOREIGN KEY(record_id,review_parent) REFERENCES review_nodes(record_id,id)
);
CREATE UNIQUE INDEX review_source_move ON review_nodes(record_id,source_parent,uci)
    WHERE source_parent IS NOT NULL;
CREATE UNIQUE INDEX review_child_move ON review_nodes(record_id,review_parent,uci)
    WHERE review_parent IS NOT NULL;
CREATE TABLE workspace (
    id INTEGER PRIMARY KEY CHECK(id=1),
    revision INTEGER NOT NULL CHECK(revision >= 0),
    record_id INTEGER REFERENCES records(id),
    source_node INTEGER,
    review_node INTEGER,
    black INTEGER NOT NULL CHECK(black IN (0,1)),
    CHECK((record_id IS NULL AND source_node IS NULL AND review_node IS NULL)
       OR (record_id IS NOT NULL AND ((source_node IS NULL) != (review_node IS NULL)))),
    FOREIGN KEY(record_id,source_node) REFERENCES nodes(record_id,id),
    FOREIGN KEY(record_id,review_node) REFERENCES review_nodes(record_id,id)
);
INSERT INTO workspace(id,revision,black) VALUES(1,0,0);
