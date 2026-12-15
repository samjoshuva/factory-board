# Open source, desktop only, each user's own agent account

Status: accepted. Public since 2026-12-14.

The factory and its default Workflows are released under Apache-2.0. Workflows dpaperwork builds for a client stay private to that client. It stays a desktop app with no hosted version; Windows support comes before the first non-developer client.

Every user signs in to Claude Code or Codex with their own account or API key. dpaperwork never supplies, resells or routes model access. See the research note on Claude's terms (`docs/research/claude-terms.md` on the `research/claude-terms` branch); it is not legal advice and must be re-checked before release.

The repository went public on 2026-12-14 with its full history, issues and pull requests. The first plan was a fresh history, to leave out dpaperwork's product spec and local paths. A scan of every commit, issue and comment found no secrets and no local paths, so the founder chose to keep one repository instead of a private and a public one.
