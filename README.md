# Tempo · OpenCode project kit
Personal chess coach • Linux first • private GitHub project

The Linux shell is in `apps/desktop`. See [Linux setup](docs/LINUX.md) for prerequisites, `just dev`, `just check` and the manual demo.

Original project kit workflow:

1. Extract the archive at the root of an empty private GitHub checkout. Include .opencode and .gitignore. Avoid overwriting an existing project.
2. Start OpenCode in that directory with a development model of your choice. Its credentials are separate from Tempo's in-app providers.
3. In Build mode run /bootstrap. If unavailable, paste prompts/BOOTSTRAP.md into the session. Expect one working slice and evidence, not the entire backlog.
4. Use /next-task for each following slice. Use /review and /verify before accepting a phase. /architecture-check audits boundaries. Check docs/PROGRESS.md when changing sessions.

Start with docs/PRODUCT.md for the experience, docs/TASKS.md for acceptance criteria and docs/ARCHITECTURE.md for ownership. Source links in docs/REFERENCES.md. Keep the repo private. No real games, prompts containing personal details or keys in Git.
