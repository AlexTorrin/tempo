CREATE TABLE quick_jobs (
    game_id INTEGER PRIMARY KEY REFERENCES games(id),
    due INTEGER NOT NULL DEFAULT (unixepoch()),
    failures INTEGER NOT NULL DEFAULT 0 CHECK(failures BETWEEN 0 AND 7)
);
CREATE INDEX quick_due ON quick_jobs(due, game_id);
