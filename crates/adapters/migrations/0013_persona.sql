CREATE TABLE coach_persona (
    id INTEGER PRIMARY KEY CHECK(id = 1),
    tone TEXT NOT NULL CHECK(tone IN ('friendly','strict','socratic','adaptive')),
    prompt TEXT NOT NULL CHECK(length(CAST(prompt AS BLOB)) <= 1024 AND instr(prompt, char(0)) = 0)
) STRICT;
INSERT INTO coach_persona VALUES (1,'socratic','');
