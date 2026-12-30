# 0044 · Accepted · Memory controls and personal teaching style

- Architecture. The main window calls one generated `memory_settings`
  command with request, session, library revision, scope, phrase, offset and
  one typed action. Settings loads explicitly. On a conflict or an unknown
  write outcome the panel requires a read before another change. Never
  replay a mutation on retry. A stale response from a closed panel cannot
  update the new panel.
- Memory. The memory port reads 50 entries and the persona from a single
  SQLite snapshot. An extra match enables paging. Preserve scoped literal
  FTS search, review time, staleness, exact source and provenance. Accept
  only player-authored additions from this command. Correct, forget and
  export a visible ID at the observed revision. Corrections turn patterns
  into player statements. Summaries are derived and can only be forgotten.
  The existing adapter deletes dependent summaries and their index rows.
- Database. Migration 0013 adds the singleton persona, initially Socratic
  with no custom text. Set and reset advance the shared library counter
  under an immediate transaction. Verify and replace this row on restore.
  Backups still require a matching schema and migration history.
- Agent runtime and plugin SDK. Four presets and up to 1024 UTF-8 bytes
  of personal preferences guide question selection on the configured
  loopback explanation route. Encode them as data inside a separate JSON
  field. Only a validated choice from the existing typed plan reaches the
  presenter. Never turn style into a tool grant, engine evidence, executable
  content or a cloud request. The preview illustrates the selected tone
  locally and displays personal text verbatim.
- Security and design. Render text with React escaping and bidi isolation.
  Export one entry, its scope and metadata as JSON in the app-data exports
  directory chosen by Rust. Never accept a path or include the persona in
  an entry export. These files and SQLite backups are unencrypted. Forgetting
  leaves earlier copies intact. Explain this before confirming deletion.
  Keep busy states and recovery inside the localized Settings panel.
