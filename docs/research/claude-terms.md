# Claude login terms check (ticket #13)

Researched 2026-12-09. Not legal advice. This note reports what the sources say and does not give a verdict beyond them. Terms change; re-read the cited pages before relying on this.

## Question

May a local desktop app, used only by its owner on their own Mac, start the official `claude` CLI as a child process under the owner's own Pro/Max login, to run coding tasks in git worktrees, several at once and unattended?

## Sources (all primary, fetched 2026-12-09)

- Claude Code, Legal and compliance: https://code.claude.com/docs/en/legal-and-compliance
- Claude Code, Authentication: https://code.claude.com/docs/en/authentication
- Claude Code, Run programmatically (headless): https://code.claude.com/docs/en/headless
- Agent SDK overview: https://code.claude.com/docs/en/agent-sdk/overview
- Consumer Terms (shown as effective Oct 8, 2025): https://www.anthropic.com/legal/consumer-terms
- Usage Policy (shown as effective Dec 8, 2026): https://www.anthropic.com/legal/aup
- Commercial Terms (version Jun 17, 2025): https://www.anthropic.com/legal/commercial-terms
- Help Center, Claude Code with Pro or Max: https://support.claude.com/en/articles/11145838-using-claude-code-with-your-pro-or-max-plan

## What the sources say

### Explicitly allowed

- Pro/Max are valid logins for Claude Code. Authentication: "Claude Pro, Max, or Ultra subscription: log in with your claude.ai account."
- OAuth is for Claude Code itself. Legal and compliance: OAuth "is designed to support ordinary use of Claude Code and other native Anthropic applications."
- An end user may use the unmodified CLI with their own subscription. Legal and compliance: the restriction does not prevent "an end user from signing in to the unmodified Claude Code binary with their own Claude subscription."
- Running the CLI non-interactively is a documented feature. Headless page: `claude -p "..."`, and "run the CLI as a subprocess" with `--output-format json` (Agent SDK overview). Unattended use is documented too: "Pass `--permission-prompts none` when nobody is available to answer permission prompts, for example in a scheduled job."
- Long-lived subscription tokens for scripts are documented. Authentication: `claude setup-token` makes a token for "CI pipelines, scripts, or other environments," which "authenticates with your Claude subscription." (The same page notes `--bare` does not read it.)
- The Help Center says Claude Code logins draw on shared plan limits ("the same usage limits shared across Claude and Claude Code").

### Explicitly forbidden or restricted

- Third-party login and routing. Legal and compliance: "Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users."
- Handling credentials. Same page: developers "may not collect, store, or intermediate Claude.ai credentials or session tokens."
- Agent SDK note: "Unless previously approved, Anthropic does not allow third party developers to offer claude.ai login or rate limits for their products, including agents built on the Claude Agent SDK."
- Modifying the binary or its auth. Legal and compliance: "The Claude Code binary must not be modified."
- Reselling. Same page: customers "may not pay for, resell, or intermediate Claude usage on their end users' behalf."
- Usage Policy names the pattern: no "services that route requests through consumer subscriptions" and no reselling or proxying access through "unauthorized means."
- Consumer Terms: no sharing of account login information, and automated access is barred "through automated or non-human means" (bot, script or otherwise), with exceptions "when you are accessing our Services via an Anthropic API Key" or "where we otherwise explicitly permit it."
- Limits. Legal and compliance: advertised Pro/Max limits "assume ordinary, individual usage of Claude Code and the Agent SDK." Anthropic "may" enforce "without prior notice."

### Unaddressed (not found in the sources above)

- A desktop app owned by the same person who holds the login, spawning the unmodified CLI locally. The restrictions are written about third-party developers serving "their users" and about hosted products. The self-use case is neither named as allowed nor as forbidden.
- Running several CLI sessions at once. The Help Center page does not address concurrency; the only limits it gives are the five-hour and weekly caps.
- Defining "ordinary, individual usage." No threshold for unattended or long-running automation is published in these pages.
- Whether the Consumer Terms automation clause ("bot, script") reaches `claude -p` on a subscription. The docs themselves document `claude -p`, `setup-token` and scheduled jobs for subscription users, which reads as the "explicitly permit" exception, but no page states that link outright.
- Prohibited-use list in the Agent SDK note carries "Unless previously approved," so Anthropic can grant exceptions case by case.

## Comparison with the Agent SDK note

The SDK note and the Legal page both target a third-party developer who offers claude.ai login, handles tokens, or routes subscription usage for other people. A personal desktop app that launches the stock `claude` binary, which does its own login with the owner's own account, and does not read, store or pass on the token, sits outside that wording on its face. It stays close to the line in three ways:

- If the app itself performed OAuth, read the keychain, or injected `CLAUDE_CODE_OAUTH_TOKEN` taken from the login, it would start to look like "collect, store, or intermediate."
- If the app is ever shared with other people, each user would run it under their own login; the Legal page allows end users to sign in to the unmodified binary themselves, but offering a login or limits for them is what the SDK note forbids.
- Using the Agent SDK package (not the CLI) inside the app is the case the SDK note names, so a subscription login there is the riskier reading.

## Safe alternative

API key authentication, which the Legal page and the SDK note both point developers to ("should use API key authentication through Claude Console or a supported cloud provider"). Set `ANTHROPIC_API_KEY` (it outranks the subscription login in precedence; in `-p` mode "the key is always used when present") or an `apiKeyHelper`. Cost: pay-per-token billing instead of the plan's flat limits. Cloud provider credentials (Bedrock, Google, Foundry) are also listed as valid. For questions about a specific use, the Legal page suggests contacting sales.

## Open questions for the owner

- Is the personal-use case worth a written question to Anthropic (sales contact above) before building around a subscription login?
- Does the product need an API-key mode from day one so a policy change does not block it?
