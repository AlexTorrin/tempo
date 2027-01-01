# UX.3.9 · Engine lines above move history

This amends ADR 0055. Automatic evaluation requests MultiPV 5 within the
session budget. The panel and arrows show up to five actual continuations.
Manual analysis retains its configured width. Switching off cancels pending
automatic work and keeps completed evidence until the position changes.

The desktop host extends the generated `EngineLine` reply with `san`.
For each variation it replays the original UCI moves through chess-core
from the selected snapshot, failing the reply on an illegal move. This
applies equally to cached, new and transient evidence. Storage is unchanged.

React uses UCI for arrows and numbered SAN for the lines. It converts
side-to-move scores to White's perspective for display only, keeping mate
distances separate from centipawns. Board orientation has no effect.
