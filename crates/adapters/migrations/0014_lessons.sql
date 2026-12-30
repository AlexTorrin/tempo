-- A wait accepts one submission. Further trials get fresh wait IDs.
CREATE TABLE lesson_waits (
    id INTEGER PRIMARY KEY,
    branch INTEGER NOT NULL REFERENCES dialogue_sessions(id),
    turn INTEGER NOT NULL REFERENCES dialogue_turns(id),
    checkpoint INTEGER NOT NULL REFERENCES move_reviews(id),
    created INTEGER NOT NULL DEFAULT (unixepoch()),
    hints INTEGER NOT NULL DEFAULT 0 CHECK(hints BETWEEN 0 AND 2),
    closed INTEGER NOT NULL DEFAULT 0 CHECK(closed IN (0,1)),
    request INTEGER CHECK(request > 0),
    uci TEXT CHECK(length(uci) BETWEEN 4 AND 5),
    constrained_run INTEGER REFERENCES engine_runs(id),
    resulting_run INTEGER REFERENCES engine_runs(id),
    submitted INTEGER,
    CHECK((request IS NULL AND uci IS NULL AND submitted IS NULL
            AND constrained_run IS NULL AND resulting_run IS NULL)
       OR (request IS NOT NULL AND uci IS NOT NULL AND submitted IS NOT NULL))
) STRICT;
CREATE UNIQUE INDEX lesson_active ON lesson_waits(branch) WHERE closed=0;

CREATE TRIGGER close_previous_question AFTER UPDATE OF head ON dialogue_sessions
WHEN NEW.head <> OLD.head
BEGIN
    UPDATE lesson_waits SET closed=1 WHERE branch=NEW.id AND closed=0;
END;
