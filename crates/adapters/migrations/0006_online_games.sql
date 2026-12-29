CREATE TABLE accounts (
    id INTEGER PRIMARY KEY,
    platform TEXT NOT NULL CHECK(platform IN ('lichess','chess.com')),
    username TEXT NOT NULL COLLATE NOCASE CHECK(length(username) BETWEEN 1 AND 64),
    UNIQUE(platform, username),
    UNIQUE(platform, id)
);

CREATE TABLE online_games (
    platform TEXT NOT NULL CHECK(platform IN ('lichess','chess.com')),
    external_id TEXT NOT NULL CHECK(length(external_id) BETWEEN 1 AND 64),
    game_id INTEGER NOT NULL UNIQUE REFERENCES games(id),
    PRIMARY KEY(platform, external_id),
    UNIQUE(platform, game_id)
);

CREATE TABLE account_games (
    id INTEGER PRIMARY KEY,
    platform TEXT NOT NULL,
    account_id INTEGER NOT NULL,
    game_id INTEGER NOT NULL,
    is_white INTEGER NOT NULL CHECK(is_white IN (0,1)),
    FOREIGN KEY(platform, account_id) REFERENCES accounts(platform, id),
    FOREIGN KEY(platform, game_id) REFERENCES online_games(platform, game_id),
    UNIQUE(account_id, game_id),
    UNIQUE(game_id, is_white)
);
