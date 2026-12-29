CREATE TABLE review_generation (
    id INTEGER PRIMARY KEY CHECK(id=1),
    generation INTEGER NOT NULL
) STRICT;
INSERT INTO review_generation VALUES(1,0);

CREATE UNIQUE INDEX node_edge ON nodes(record_id,parent,id);
CREATE TABLE move_reviews (
    id INTEGER PRIMARY KEY,
    record_id INTEGER NOT NULL,
    before_node INTEGER NOT NULL,
    after_node INTEGER NOT NULL,
    classifier TEXT NOT NULL,
    budget INTEGER NOT NULL CHECK(budget BETWEEN 1 AND 100000000),
    root_run INTEGER NOT NULL REFERENCES engine_runs(id),
    constrained_run INTEGER REFERENCES engine_runs(id),
    resulting_run INTEGER REFERENCES engine_runs(id),
    completed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(record_id,before_node,after_node) REFERENCES nodes(record_id,parent,id)
) STRICT;
CREATE INDEX latest_review ON move_reviews(after_node,classifier,id DESC);
