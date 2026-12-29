# 0019 · Desktop move review (02B.4)

ARCHITECTURE and PLUGIN_SDK: extend the existing generated Stockfish
command. Resolve the record from the acknowledged board revision in Rust.
Check the revision again after reading evidence. The UI drops obsolete
replies, cancels searches on navigation and sends source keys through the
existing revision-checked board selector. No new capability or plugin.

SECURITY and DATABASE: saved reports can be read locally without selecting
an executable. Quick, Deep and single-node Refresh share the trusted
selection, budget, cancellation and restore lock with position analysis.
Refresh accepts only a source key on the current main line. Reuse migration
0005; interrupted passes leave completed checkpoints available on reload.

ENGINE_ANALYSIS and CHESS_KNOWLEDGE: only a replayed Verified decision
exposes scores, a top move, grade, loss and root run ID. The critical list
uses the Deep loss cutoff (>500 bp). Keep uncertainty separate. Chart
samples use White expectation from independent before and after runs;
missing samples stay blank. Do not join adjacent moves across different
budgets or substitute a centipawn value for mate.

DESIGN_SYSTEM: each chart pair is a keyboard button to the resulting node,
with numeric text and a move list alternative. Critical buttons open the
decision root. Show verified counts over all main line moves by side.
