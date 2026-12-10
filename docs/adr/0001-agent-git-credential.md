# 0001. The agent's git credential: a deploy key, and none at all in v1

Status: accepted for v1, with one open point (below). Decided in ticket #29, under spec #15
(Credentials).

## Context

The spec says the agent may hold git credentials limited to pushing its own card branch, and the
board keeps the founder's `gh` login for opening pull requests and merging. The type of the
agent's credential was left open: a deploy key, or a fine-grained personal access token limited
to the card's branch.

What the research notes on `research/agents-run` and `research/github-sync` say, read via
`git show`: the agent should hold no credentials it does not need ("remove credentials the agent
should not have ... so an unblocked command cannot succeed"), merge, release and pushes to
protected branches are denied by the gate, and Bash command matching is a fence, not a wall. The
GitHub sync note records that token scopes for the REST writes are not listed in the docs and
that a classic token with `repo` is the safe assumption. Neither note compares a deploy key with
a fine-grained token. The comparison below is reasoned from GitHub's documented behaviour and
has not been tried against a real repo.

## What each option can and cannot do

Neither option can be limited to one branch by itself. A deploy key is per repo (read, or read
and write). A fine-grained token is per repo and per permission, and GitHub has no per-branch
permission on it. A branch limit has to come from the repo (a branch protection rule or a
ruleset that stops pushes to anything but the card's own branch), plus the gate, which already
asks before `git push` of any branch except the card's and denies pushing the base branch.

| | Deploy key (write) | Fine-grained token (Contents: write) |
|---|---|---|
| Acts as | The repo, not a person | The founder's account |
| API reach | None: git over SSH only, so no merge, no PR, no issues | The REST API, limited to the permissions granted; merging needs Pull requests: write, which we never grant |
| Admin bypass of branch rules | A deploy key is not an admin; rulesets list deploy keys as an optional bypass actor, off by default | The founder is the actor, so an admin bypass of branch protection applies to it unless protection includes administrators |
| Blast radius if leaked | Push to this one repo | Push to the selected repos, under the founder's name |
| Expiry | None (revoke by removing the key) | Required, at most a year |

## Decision

1. The credential type is a **deploy key** with write access, one per connected repo, kept in
   the app data folder and handed to the agent only when a run needs to push, through
   `GIT_SSH_COMMAND` in the run's `env` (never through `allowed_env`).
2. **In v1 the agent needs no credential at all.** The board, not the agent, pushes the branch
   and opens the draft pull request, using the founder's own login (`GitHub::push_branch`,
   `create_draft_pr`, `update_pr`). The deploy key is only provisioned if a later ticket lets the
   agent push mid-run.
3. The agent never carries the board's `gh` login, enforced in three places and tested:
   - `RunRequest.allowed_env` drops `GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN`,
     `GITHUB_ENTERPRISE_TOKEN`, `GH_CONFIG_DIR` and `GH_HOST` even if the project file lists them
     (`pr::BOARD_GH_ENV`).
   - `RunRequest.env` pins `GH_CONFIG_DIR` to a folder that does not exist, so `gh` is signed
     out for the agent although `HOME` is passed through (`pr::AGENT_GH_CONFIG_DIR`).
   - The agent's settings allow no merge command and none of the variables above; the gate
     denies `gh pr merge` outright (not approvable) and asks the founder before `gh pr create`.
     The gate asks before `git push` of any branch but the card's own, and denies pushing the base
     branch and any force, delete or mirror push (the guard's `classify_push`).
     Tests: `crates/engine/tests/pull_request.rs` (credential scenario) and
     `src-tauri/src/gate_hook.rs` (settings).

Why a deploy key over a token: it has no API reach, so it cannot merge or open pull requests
even if every other guard failed; it is not the founder's identity; and it is not an admin that
branch rules can be bypassed by. The cost is that it is not branch-scoped and does not expire.

## Open point: branch protection for a solo owner

A deploy key cannot be limited to the card's branch, so the real limit has to be a ruleset on
the target repo: no direct pushes to the base branch, no force pushes, a pull request required.
Classic branch protection lets the repo owner bypass it unless "include administrators" is on,
and the merge itself is made by the founder, so protection must not block the founder's
merge. Still to confirm on the first real repo (dpaperwork):

- whether a ruleset with an empty bypass list binds the owner's own pushes and still lets the
  founder merge a pull request from the board;
- whether the repo's plan offers rulesets for a private repo;
- that a deploy key without the bypass option is refused when pushing the base branch.

Until that is confirmed, the guard (the gate refuses pushing the base branch and force pushes)
is the only enforced limit on the agent's branch, and v1 avoids the question by giving the
agent no push credential.

## Residual risk: the Claude login and `HOME`

The agent runs as the founder's OS user with `HOME` passed through, because `claude` finds its
own login there (`~/.claude`, `~/.claude.json`, the macOS keychain item). Giving it a different
`HOME` would sign it out, so that is not an option. What stops the agent reading the login is a
fence, not a wall: Claude Code deny rules (`Read(~/.claude/**)`, `Read(~/.claude.json)`,
`Read(~/.ssh/**)`, ... which Claude Code also applies to `cat`/`head`/`tail`/`sed`/`tee`) plus the
guard's text check on Bash commands and tool paths. A script the agent writes and runs that opens
those files itself, or a `cd ~` followed by a relative path, is not seen. The same holds for the
deploy key if it is ever provisioned. If this is not acceptable, the next step is an OS-level
sandbox (`sandbox.filesystem.denyRead`), which is not built.

## Consequences

- Real adapter calls (`git push`, `gh pr create --draft`, `gh pr edit`, `--attach`) live in
  `src-tauri/src/gh_cli.rs` and are untested against GitHub.
- Provisioning the deploy key (generate, register with the repo, store) is not built; it is not
  needed while the board does the pushing.

## Addendum: the board's own credential (Sign in with GitHub)

The decision above is unchanged: the agent has no credential that can merge or open pull requests. What changed is where the board's founder credential comes from. It is now either an OAuth token from the founder's own OAuth App (Device Flow, scope `repo`), held only in the macOS Keychain, or, when there is none, the `gh` CLI login as before. The OAuth token wins when both exist. The board hands it to `gh` and `git` as `GH_TOKEN` in the child's environment, never on a command line, and never to the agent: `GH_TOKEN`, `GITHUB_TOKEN` and the enterprise variants stay on the agent's strip list, and a test signs in with a token and checks the agent's environment. Signing out deletes the Keychain entry; revoking is done on GitHub (settings/applications).
