ALTER TABLE workspace ADD COLUMN default_board INTEGER NOT NULL DEFAULT 0
    CHECK (default_board IN (0,1));
UPDATE workspace SET default_board=1 WHERE record_id IS NULL;
