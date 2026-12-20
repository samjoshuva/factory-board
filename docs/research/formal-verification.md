# Can Proving use formal verification?

Checked 2026-12-19 against papers, tool documentation and this repo's code. **No formal verifier was installed or run.** Property tests and mutation checks were tried on five delivered Cards the same day ([results](#trial-on-five-delivered-cards)). Most papers cited are 2026 preprints, read mainly through their abstracts; their figures are the authors' own.

## Answer

Yes, as an optional step for small, pure, high-risk logic in a Codebase that chooses it. Not as the default way to prove a Card.

1. **The hard part is the specification, not the proof.** A verifier shows that code matches a formal statement. It cannot show that the statement is what the person asked for. If the Worker writes both, it can pass by stating something weak.
2. **Property tests plus mutation checks come first.** They work in the languages people already use, run as ordinary commands, and catch much of the same class of mistake. They give evidence, not proof.
3. **A team can try either today** as a `[[checks]]` command. Before Factory offers more, it needs protection for the specification, and an honest label for what was shown.

## What the methods give

| Method | What a pass means | Fits | Main limit |
| --- | --- | --- | --- |
| Example test (today's Behaviour proof) | These cases work | Anything | Only the cases someone thought of |
| Property test (fast-check, Hypothesis) | No counterexample in the inputs tried | Parsers, money, state changes, round trips | Random search can miss; a weak property passes |
| Mutation check (StrykerJS, cargo-mutants) | Small breaks in the code are noticed by the tests | Judging the tests themselves | Slow; some changes do not alter behaviour |
| Bounded model checking (Kani, Rust) | True for every input within the bound | Small Rust functions, panics, overflow | Says nothing past the bound; no concurrency |
| Model checking a design (TLA+, Quint) | The design's rule holds in the states explored | Ordering, retries, queues, sync | Checks the model, not the code |
| Deductive proof (Dafny, Verus, Lean, LemmaScript) | The code meets its specification for every input, given the tool's assumptions | Pure core logic | Specifications and proofs to write and maintain |

## What the evidence says

### Agents can write proofs, unevenly

- Given the formal specification, off-the-shelf models produced verified code for 82% of Dafny tasks, 44% of Verus and 27% of Lean ([vericoding benchmark](https://arxiv.org/abs/2509.22908)). The task sets differ per language, so this is not a fair ranking of the languages.
- Across whole repositories the best agent fully solved 24 of 43 ([Vero](https://arxiv.org/abs/2608.13522)). In its [results](https://arxiv.org/html/2608.13522), Claude Code with Opus 4.8 solved 9, and 12 repositories were solved by no configuration. The specifications were supplied there too. A Factory Card starts from words, which is harder.

### A passing proof can be empty

- Of verifier-accepted Java specifications in one study, 22.7% had no postcondition at all ([Spec-Harness](https://arxiv.org/abs/2604.00280)). Its feedback helped Codex and Claude Code write stronger ones.
- The vericoding authors [screen for](https://arxiv.org/html/2509.22908) `assume(false)`, `sorry` and postconditions changed to `ensures true`.
- Vero [freezes the specification](https://arxiv.org/html/2608.13522), puts only the agent's allowed regions into a fresh copy, and rejects unlisted axioms. Of the strongest agent's remaining specifications, 30% were still rejected as cheating.
- The useful test is to break the code or the property on purpose and see whether the tool notices. [TLA-Prover](https://arxiv.org/abs/2606.06133) and [DafnyCert](https://arxiv.org/abs/2611.15548) both do this.

### Lighter methods already find real bugs

- Cedar (AWS) proved properties of a model, then compared production Rust with the model on random inputs. Proofs found 4 bugs; differential and property testing found 21 ([paper](https://arxiv.org/abs/2407.01688)).
- An agent writing Hypothesis tests over 100 Python packages gave reports that were valid bugs 56% of the time ([paper](https://arxiv.org/abs/2510.09907)). That comes from [50 hand-picked reports out of 984](https://www.anthropic.com/research/property-based-testing), so many were wrong: a failing property is a lead, not a verdict.
- On injected bugs, agents told to write property tests found 42% to 83%, depending on the model ([PBT-Bench](https://arxiv.org/abs/2605.15229)).
- Kiro turns requirements into property tests, and [says plainly](https://kiro.dev/docs/specs/correctness/) that this is "not formal verification". We should be as plain.

## Tools by language

| Language | Start with | If proof is worth it | Notes |
| --- | --- | --- | --- |
| TypeScript | [fast-check](https://fast-check.dev/docs/introduction/), [StrykerJS](https://stryker-mutator.io/docs/stryker-js/incremental/) | [LemmaScript](https://github.com/midspiral/LemmaScript) | LemmaScript proves annotated TypeScript through Dafny or Lean. It is a tech preview, and [treats `number` as an exact integer or real](https://github.com/midspiral/LemmaScript/blob/main/MODEL.md), not as JavaScript's floating point |
| Rust | A property test library, [cargo-mutants](https://mutants.rs/in-diff.html) | [Kani](https://model-checking.github.io/kani/install-guide.html), then [Verus](https://github.com/verus-lang/verus) | Kani has prebuilt binaries for Apple silicon but [no support for concurrency or `await`](https://model-checking.github.io/kani/rust-feature-support.html). Verus covers a subset of Rust and warns that features may be broken or missing |
| Python | Hypothesis | [CrossHair](https://crosshair.readthedocs.io/en/latest/limitations.html) | CrossHair states that finding no counterexample does not guarantee the property. It runs the code it analyses |
| New, separate core | | [Dafny](https://dafny.org/latest/Installation) | Translates to JavaScript, Python, Go, Java and C#. The team then owns a second language |

LemmaScript is the most relevant to web apps. Its own [case studies](https://github.com/midspiral/LemmaScript/blob/main/CASE_STUDIES.md) include a React and Supabase task app whose domain rules are verified and imported directly by the UI. We have not checked them.

## How it meets Proving today

Read from the code on 2026-12-19.

- **It already fits as a Check.** Any command that exits non-zero on failure works, and its log is kept. cargo-mutants [exits 2](https://mutants.rs/exit-codes.html) when a mutant survives; StrykerJS fails only if [`thresholds.break`](https://stryker-mutator.io/docs/stryker-js/configuration/) is set.
- **Nothing stopped a Check that never ends** (fixed on 2026-12-20). `run_check` waited for the command with no time limit (`src-tauri/src/git_worktrees.rs`, `shell`). Verifiers do hang: Kani's guide shows a loop without a bound [never finishing](https://model-checking.github.io/kani/tutorial-loop-unwinding.html). This affects ordinary tests as well.
- **"Could not decide" looks like "wrong".** A non-zero exit is a failure of the work, unless the command could not start or also fails on the base branch. A solver that ran out of time would send the Card back and use up a retry.
- **Failing first proves little for a property or proof.** Behaviour proof accepts any failure on the base branch (`proof_behaviour.rs`), including one caused by a function that does not exist yet. A rule that held before and must keep holding fails this proof, because it passes on the base. Such rules belong in Checks.
- **The Worker can edit the specification.** Nothing marks a property or proof file as the person's. The Reviewer may notice a weakened one, but that is a model's judgement.
- **The judge sees a log.** It gets the first 6,000 characters of each evidence file. A verifier's log often does not say what was assumed or bounded.

## Recommendation

In order. Each step is useful without the next.

1. **Give every Check and Proof command a time limit**, with its own outcome: not a pass, and not the work's fault. Worth doing even if nothing else here is. Done on 2026-12-20 (`[limits] command_minutes`).
2. **Write a skill for property tests.** The trial supports this. Planning names the rules that must always hold, in plain words, so the person approves them with the plan. Building writes them as property tests. No engine change: skills already carry how a step is done. The skill must say: write rules from the request and not from the code, await every check, confirm the test fails when the safeguard is removed, and fail if no case was really checked.
3. **Offer a mutation check on changed lines**, once the path problem found in the trial has an answer for Next.js. It answers the question the Reviewer is asked today, whether a test would still pass with the behaviour broken, by running code. Show survivors as notes first, since some mutants change nothing. This supports the roadmap's "Catch gamed tests".
4. **Protect the specification.** Let a Codebase list specification paths whose changes a person must approve before merging, like `migration_paths`. Show added `assume`, `sorry`, `{:axiom}`, `//@ skip` and lowered bounds on the Card.
5. **Then a formal Proof kind, opt-in.** Wait for the roadmap's "Proof kinds are declared" item and add it there, not as a fifth built-in kind. Its evidence should hold the statement in plain words, the tool and version, the bounds, the assumptions and the result.

Wording: say "checked on 1,000 random inputs", "holds for lists up to 10 items" or "proved, assuming ...". The board already uses "proved" for a criterion with passing evidence, so a formal result must not borrow the word without its limits.

### Not recommended

- Formal proof by default, or for UI, integrations or most Cards.
- A model-written TLA+ model as a gate. The model can differ from the code. [Specular](https://arxiv.org/abs/2607.25333) deals with this by replaying each bug as a test on the real code, and that test is what would be worth keeping.
- Letting an agent decide that an undecided proof is good enough.
- Bundling a verifier with the app. The Codebase brings its own tools, as with its tests.

## Trials

1. **On delivered Cards:** done, see below.
2. **On this repo:** the engine is pure Rust behind `dispatch`, so random command sequences can test rules such as "no agent move passes a gate" and "a Card never exceeds its return limit". It has no property tests today. Kani would suit only small pure functions, such as `glob_match` in `gates.rs`.
3. **LemmaScript on one pure module**, only if the first trial shows faults property tests miss.

## Trial on five delivered Cards

Run 2026-12-19 on five Cards Factory had delivered to a private codebase, in a separate copy with its own database. Each was tested at its merge commit, then on the then-current base branch. The five were picked for having the most logic, so they favour the method. Claude wrote the rules and judged the results.

**Result: go on with steps 2 and 3.** The bar was one real fault or weak test. The trial found three real faults and weak tests on three Cards.

- Machine time per Card: 1 to 6 seconds for property tests, 10 to 195 seconds for mutation checks.
- Mutation checks, using only the tests each Card changed or added, ranged from 26 of 31 breaks caught to 8 of 23. Some uncaught breaks do not matter, such as label text.
- Some of the weak spots went unnoticed even by the full test suite, for example where test data could not tell a right count from a wrong one.

### Against today's Proving

Only two of the five went through the Reviewer. On one, the judge answered "cannot tell" on every criterion, and the Reviewer passed it with notes without reporting a fault in a function it had read. On the other, the Reviewer asked for a missing test, but the test added did not check all of the behaviour, and later reviews did not catch that.

### False alarms and traps

- Of 14 failing rules, 5 were not worth acting on.
- **A check can look passed.** fast-check 5 made `assert` always asynchronous. Without `await`, two failing rules were reported as "4 passed" beside a separate error count.
- **A mutation check can skip the code silently.** StrykerJS reads `[id]` in a path as a pattern and skipped those files with only a warning, so the first run scored 100% on one change. It also refuses line ranges for such paths. The trial patched its own copy to get round this, which a product cannot ask of people.
- One of the property tests had to be fixed several times before its result could be trusted. Expect the same from a Worker.

## Not settled

- Model cost per Card. The trial measured machine time only.
- Whether these tools run inside the Check sandbox, which limits writes and network. Not tried.
- Whether a person will read and correct a list of rules in a plan. Everything above depends on it.
