# Can E2B and Daytona host a Factory run? (#199)

Checked 2026-12-18 against each vendor's documentation. **Nothing here was run**: no account was used and no sandbox was started. "Not documented" means the pages read did not say. Prices and limits change, so re-read the cited pages before relying on them.

## Answer

Both can do the core shape of ADR 0012 on paper: a clone goes in, commands run, a git bundle comes out through a file API. E2B should be first. Two things that work locally do not carry over and must be settled first:

1. **The board tools.** `claude_runner` offers them over HTTP on a port of this Mac. A cloud sandbox cannot reach that port.
2. **The login.** The person's Claude login must not go into a remote sandbox. A run there uses their own spend-limited API key, so model use is billed per token and not from their plan.

## Decided: the person brings the sandbox

Factory owns and hosts nothing for a remote run (founder, 2026-12-18, in line with [ADR 0005](../adr/0005-open-source-desktop-bring-your-own-account.md)). Each person picks a provider and enters their own details. There is no Factory account with E2B or Daytona, no shared key, no relay and no bill that passes through us.

| The person enters or does | Kept where |
| --- | --- |
| Provider (E2B or Daytona) and its API key | The key in the keychain; the choice in settings |
| A model API key with a spend limit | Their provider's secret store, so the proxy can inject it. Never in `factory.toml` |
| Size and, if they have one, their own template or snapshot name | The Place profile |
| Plan and limits (for example Daytona's top-up for network lists) | Their account with the provider |

Factory is open source and provides only the infrastructure. So the `Place` port is public and not tied to one vendor: anyone can add an adapter, including for a machine they run themselves. Remote Places are optional; the local worktree stays the default.

Factory ships the adapter, the template definition and the gate hook. The template is built in the person's own account. Settings must test the details before a Card can use them, and say plainly what is missing.

## E2B and Daytona side by side

| Question | E2B | Daytona |
| --- | --- | --- |
| Create and stop | SDKs (JS, Python), CLI, REST with `X-API-Key`. `kill`, `pause`, `connect`. No Rust SDK seen | SDKs (Python, TypeScript, Ruby, Go, Java), CLI, REST with a bearer key. `stop`, `archive`, `delete`. No Rust SDK seen |
| Files and bundle | `files.write` and `files.read`, signed upload and download URLs. Size limit not documented | Upload and download, streaming variants. Size limit not documented |
| Running the agent | Streamed stdout and stderr, stdin to a running process, `SIGTERM` or `SIGKILL` to one process | Sessions with streamed logs and input to a running command; PTY. Signals other than Ctrl+C not documented |
| Stopping everything it started | Not documented per process. Killing the sandbox ends it | Not documented per process. Stopping the sandbox ends it |
| How long | Default 5 minutes, set per sandbox. Continuous maximum 1 hour (Hobby) or 24 hours (Pro); pausing resets it | Auto-stops after 15 minutes idle by default; can be turned off. Optional wall-clock TTL |
| Resume | Pause keeps disk and memory, kept until killed by default | A stopped container keeps disk, not memory. Only VM sandboxes can pause with memory |
| Network limits | Per sandbox: internet off, or allow and deny lists (domain, IP, CIDR). Domains filtered on ports 80 and 443 only | Per sandbox only on Tier 3 and 4. Tier 1 and 2 are held to the organisation's list and cannot set their own |
| Compute price | $0.000014 per vCPU-second, $0.0000045 per GiB-second, disk free | $0.0504 per vCPU-hour, $0.0162 per GiB-hour, $0.000108 per GiB-hour of disk |
| 1 hour at 2 vCPU, 4 GiB | about $0.17 | about $0.17 |
| Plans | Hobby $0 with $100 once, 10 at a time. Pro $150 a month, 100 at a time | $200 free compute. Tier 2 needs a card and $25, Tier 3 a $500 top-up |
| Size | Default 2 vCPU, 512 MiB; up to 8 vCPU, 8 GiB on the standard plans | Default 1 vCPU, 1 GiB, 3 GiB disk; up to 4 vCPU, 8 GiB, 10 GiB disk |
| Whose account | The person's own key and bill | The person's own key and bill |
| Own infrastructure | Enterprise BYOC; an open-source single-machine build is linked | Own runners on request. The main `daytona` repository on GitHub is archived |

Compute for a Card is small: at this size, 30 minutes is about $0.08. The model calls, on an API key, will cost far more.

## What runs inside

| | E2B | Daytona |
| --- | --- | --- |
| Claude Code | Official `claude` template | Preinstalled in the default snapshot (2.1.220) |
| API key kept outside the sandbox | Yes: an egress proxy adds it to requests to `api.anthropic.com`. If the secret is missing the request is sent without it | Yes: the sandbox sees a placeholder that the proxy swaps in headers, for listed hosts only |
| Headless Chromium | Not documented. A desktop template exists | Not documented. VNC and computer use exist |
| Database for Card services | Not documented. Docker runs inside, so a container can | Not documented. Docker-in-Docker images exist |
| Our gate hook | Should run: it is a static Linux program and a settings file. Not tried | Same. Not tried |

Injection keeps the key's value from the agent's code. It does not stop that code from **using** it: any process that calls the listed host gets the key added. The spend limit still matters.

The hook is built for `aarch64` Linux today. Neither vendor's default architecture is documented; Daytona requires local images to be AMD64, so plan for an `x86_64` build.

## Network rule

The rule to keep (from the Open Factory read): any policy denies everything else, and deny beats allow.

- **E2B** can express "deny all, then allow these". Two differences: **allow beats deny** there, and once any domain is allowed, **DNS to `8.8.8.8` is opened for all traffic** unless `dnsServers` is set. That is a way out for data until a live test shows otherwise.
- **Daytona** takes an allow list or block-all, not both at creation. On Tier 1 and 2 the sandbox cannot be narrowed, and the default list includes GitHub, npm and other places data could go. Its proxy re-signs TLS with its own certificate, which programs with pinned certificates must be given.

So a Daytona Place must refuse to run when it cannot apply the list, as the Docker one refuses without `sbx`.

## Credentials

- Into the sandbox: a model API key per run or per person, spend-capped, injected by the proxy. Never the founder's Claude login, a GitHub token or a git credential.
- Out of the sandbox: a git bundle, read through the file API. The sandbox never pushes.
- The Place's own API key (E2B or Daytona) stays in the keychain on the Mac, never in `factory.toml`.
- Terms for the login case are in [claude-terms.md](claude-terms.md). An API key is the path it names as safe.
- Daytona's acceptable use page makes the account holder responsible for what their agents do. No limit on unattended agent use was found in either vendor's terms (E2B's terms page and Daytona's acceptable use page; Daytona's full terms were not read).

## The `Place` port

Today `Worktrees` (`crates/engine/src/ports.rs`) does two jobs, and `agent_sandbox.rs` is a second, private version of "somewhere else to run" that only the Claude runner can see.

**Split `Worktrees`:**

| Stays git work on this Mac | Becomes work done in a Place |
| --- | --- |
| `create`, `remove`, `changed_files`, `diff`, `branch_state`, `merge_branch`, `update_base`, `merge_into_base`, `main_branch`, `branches`, `checkout_base`, `remove_checkout`, `commit_ids` | `run_command`, `run_check`, `run_on_base`, `run_on_clean_base`, `run_series_on_base`, `capture_screenshot`, `ensure_service`, `with_served_app` |

The right-hand methods that compare against the base branch make their own checkout today. In a Place, the bundle must carry the base too.

**Proposed shape** (names to be settled in the prefactor):

```rust
/// Data a Project or phase names. No behaviour.
struct PlaceProfile { kind: String, image: Option<String>, cpus: u32, memory_mb: u32,
                      setup: Vec<String>, domains: Vec<String>, browser: bool }

trait Place {
    /// Make or resume the Card's workspace from a bundle. Fails closed if the profile
    /// cannot be applied.
    fn open(&self, card: CardId, profile: &PlaceProfile, bundle: &Path) -> Result<Box<dyn Workspace>, EngineError>;
}

trait Workspace {
    fn run(&self, command: &str, env: &CommandEnv) -> Result<CommandOutput, EngineError>;
    /// A long-lived process with piped input and output: the agent, or a server.
    fn spawn(&self, command: &str, env: &CommandEnv) -> Result<Box<dyn Process>, EngineError>;
    fn bundle_out(&self, branch: &str) -> Result<PathBuf, EngineError>;
    fn pause(&self) -> Result<(), EngineError>;
    fn destroy(&self) -> Result<(), EngineError>;
}
```

| The engine owns | An adapter owns |
| --- | --- |
| Which Place a Card or phase uses, the profile, the network list, the order of steps, when a bundle goes in or out, retries, caps, and that a run does not start if the Place or the canary fails | Provider calls, moving files, starting and stopping processes, injecting secrets, translating the network list |

Local worktree, Docker Sandbox, E2B and Daytona become four adapters. The Claude runner keeps its stream parsing and asks a `Process` for input and output instead of building `claude` or `sbx` commands itself. Host git still never runs in a clone an agent has worked in.

## Order, and what comes first

A warning for whoever builds it: E2B's headless Claude example runs `claude --dangerously-skip-permissions`. As in ADR 0012, the board passes its own permission mode and hook, never a vendor's default.

E2B first, as assumed. It sets network limits per sandbox with no paid tier named as a condition, documents stdin to a running process, keeps memory across pause, and has a Claude template with key injection. Daytona needs a $500 top-up before a Place can set its own network list.

Raise now: the `Worktrees` split above. It is a refactor that does not depend on any vendor.

Before raising the `Place` port and an E2B adapter:

1. **Decide how board tools reach the board.** Options: a relay on the stdin and stdout the host already holds (not checked whether the `claude` CLI supports this for tools); a small stdio server in the sandbox that passes requests through files the host watches; or remote runs without board tools. A tunnel into the Mac conflicts with local-first, and a hosted relay is ruled out: Factory runs no service.
2. **Say at setup that remote runs are billed per token** on the person's own API key, beside the sandbox's own price.
3. **Run a live E2B spike**: the guard canary inside the sandbox; the DNS route with a deny-all list; key injection; Stop ending every process; a bundle round trip; Chromium and Postgres in a custom template.

## Sources

E2B: [sandbox](https://docs.e2b.dev/sandbox.md), [persistence](https://docs.e2b.dev/sandbox/persistence.md), [commands](https://docs.e2b.dev/commands.md), [streaming](https://docs.e2b.dev/commands/streaming.md), [upload](https://docs.e2b.dev/filesystem/upload.md), [network](https://docs.e2b.dev/network/internet-access.md), [public access](https://docs.e2b.dev/network/restrict-public-access.md), [billing](https://docs.e2b.dev/billing.md), [pricing](https://e2b.dev/pricing), [Claude Code](https://docs.e2b.dev/agents/claude-code.md), [secrets](https://docs.e2b.dev/secrets/inject.md), [BYOC](https://docs.e2b.dev/byoc.md), [Docker](https://docs.e2b.dev/template/examples/docker.md), [terms](https://e2b.dev/terms).

Daytona: [sandboxes](https://www.daytona.io/docs/en/sandboxes.md) (the lifecycle defaults came through a summary; check them), [authentication](https://www.daytona.io/docs/en/authentication.md), [network limits](https://www.daytona.io/docs/en/network-limits.md), [limits](https://www.daytona.io/docs/en/limits.md), [pricing](https://www.daytona.io/pricing), [files](https://www.daytona.io/docs/en/file-system-operations.md), [processes](https://www.daytona.io/docs/en/process-code-execution.md), [Claude Code](https://www.daytona.io/docs/en/guides/claude/claude-code-run-cli-sandbox.md), [secrets](https://www.daytona.io/docs/en/secrets.md), [snapshots](https://www.daytona.io/docs/en/snapshots.md), [acceptable use](https://www.daytona.io/docs/en/acceptable-use.md), [GitHub](https://github.com/daytonaio).
