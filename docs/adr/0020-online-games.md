# 0020 · Finished online games (03A.1)

Accepted. A manual refresh will pass the provider's game ID and one PGN to
game-library for the selected platform and username. The adapter must check
provider completion and ID provenance before submission. PGN tags and comments
cannot choose an endpoint, grant access or supply the external ID. The domain
requires bounded input, legal replay, a decisive or drawn result and exactly
one matching player. Transport and SQL stay outside game-library.

SQLite serializes resolution and insertion per game. Platform and case-sensitive
external ID override offline heuristics: two identical short games can be
distinct. Local imports made earlier remain independent; do not infer ownership
from their tags. Reuse an online ID only for matching players, date, initial
position, moves and result. Keep different PGNs as separate immutable sources.
Accounts use platform and ASCII case-insensitive username, preserving first
spelling. Renames need later reconciliation. Accounts here represent observed
perspectives; refresh configuration for accounts with no games comes later.

Each added perspective advances the library revision even when the source
already exists. Restore replaces links and sources together under the existing
revision guards. As before, backups require matching schema versions.
