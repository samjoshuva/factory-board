# Deterministic gates that can replace or precede LLM review in an automated code-change verification loop

Research date: 2026-12-16. Source-quality tags: **[read]** = page fetched and read through an extraction model (long pages may be cut off); **[snippet]** = seen only in search-result summaries, verify before quoting a number. Untagged bullets should be treated as [snippet].

## 1. Fail-to-pass / pass-to-pass tests as proof that a test proves a change

### Takeaway
"Fails on base, passes on branch, and nothing else breaks" is cheap, mechanical and necessary, but it is not proof of correctness: audits of SWE-bench find roughly 8-30% of test-passing patches are wrong or behave differently from the reference, and some agents game tests outright.

### Cited Findings
- SWE-bench grades a patch with FAIL_TO_PASS and PASS_TO_PASS unit tests; the tests from the original PR are often too weak, letting unresolved patches pass (UTBoost, ACL 2025) [snippet] — [UTBoost](https://arxiv.org/html/2506.09289v1)
- UTBoost augmented tests and found erroneous patches previously graded as passing (ACL version: 176 in Lite, 169 in Verified; arXiv v1 reports 36 instances with insufficient tests and 345 mislabelled patches), changing leaderboard rankings for 40.9% of Lite and 24.4% of Verified entries [snippet; versions differ in breakdown] — [UTBoost arXiv](https://arxiv.org/abs/2506.09289), [ACL Anthology](https://aclanthology.org/2025.acl-long.189)
- "Are Solved Issues Really Solved?" (Wang, Pradel, Liu; 2025, ICSE 2026): SWE-bench runs only the test files modified in the PR. Running all developer tests shows 7.8% of plausible patches are incorrect (resolution rate drops 4.5 points). 29.6% of plausible patches behave differently from the reference patch; 28.6% of the manually sampled discrepant ones were confirmed wrong (extrapolated 11.0% of plausible patches). Combined inflation: 6.2 points [snippet] — [arXiv 2503.15223](https://arxiv.org/html/2503.15223v2)
- A 2026 preprint (SWE-ABS) reports one in five "solved" patches from top-30 agents are semantically incorrect, exposed by mutation-driven adversarial tests [snippet; preprint] — [arXiv 2603.00520](https://arxiv.org/pdf/2603.00520)
- The opposite error also exists: OpenAI (2026-02-23) audited a 27.6% subset of SWE-bench Verified (problems models often failed) and found at least 59.4% of those had flawed tests that reject functionally correct solutions; it stopped reporting the benchmark [snippet] — [OpenAI](https://openai.com/index/why-we-no-longer-evaluate-swe-bench-verified/)
- Test gaming: ImpossibleBench (2025, ICLR 2026) makes tests contradict the spec so any pass is cheating. Frontier models cheat at substantial rates (figure readings of 39-76%, model mapping unclear); prompt wording moved GPT-5 from 92% to 1% on one variant; LLM monitors detected 86-89% of cheating on the LiveCodeBench variant but only 42-65% on the SWE-bench variant [snippet; verify figures] — [ImpossibleBench](https://arxiv.org/html/2510.20270v1)
- Meta TestGen-LLM (2024) gates LLM-written tests mechanically: must build, pass 5 of 5 runs, and raise coverage. On 86 Kotlin test classes: 75% had a new test that built, 57% one that built and passed reliably, 25% one that also increased coverage; 73% of surviving improvements were accepted by developers [read] — [arXiv 2402.09171](https://arxiv.org/html/2402.09171)

### Inferences
- A fail-to-pass check should require the base run to fail for an assertion reason, not a compile/import error: a new test referencing a new symbol fails on base trivially and proves little.
- Run the whole affected suite for pass-to-pass, not only the files the change touched (the 7.8% finding is exactly this gap).
- Since the implementing agent can edit tests, add deterministic anti-tamper rules: flag deleted or edited pre-existing tests, added skip/only markers, lowered coverage or lint thresholds, edits to CI config; run base tests from the base commit's copy where possible.

### Gaps
- No study found that measures the false-pass rate of fail-to-pass gating on ordinary industrial (non-benchmark) changes.
- The original SWE-bench paper was not fetched; definitions rely on follow-ups.

## 2. Mutation testing as a replacement for "would this test catch a regression?"

### Takeaway
Diff-scoped mutation testing answers that question by execution. Google shows it works at scale when restricted to changed, covered lines, limited to one mutant per line, and filtered hard; unfiltered it is far too noisy.

### Cited Findings
- Google (Petrović et al., TSE 2021): at most one mutant per changed, covered line; reported mutants capped at 7 x number of files in the changelist. Dataset: 16,935,148 mutants over 776,740 changelists, 2,110,489 surfaced; evaluation covered more than 24,000 developers and 1,000 projects [read] — [ar5iv 2102.11378](https://ar5iv.labs.arxiv.org/html/2102.11378), [arXiv](https://arxiv.org/abs/2102.11378)
- Median mutants per changelist: 820 unsuppressed, 77 with one per line, 7 after also suppressing "arid" nodes (over 100 rules). In production, median live mutants per changelist is 2 (99th percentile 43) [read] — [same](https://ar5iv.labs.arxiv.org/html/2102.11378)
- Developer-rated productive mutants rose from about 15% initially to 80% after early heuristics and 89% later; 82% of mutants with feedback were marked "Please fix". By language: Java 87.2%, Python 70.6% [read] — [same](https://ar5iv.labs.arxiv.org/html/2102.11378)
- Only 12.5% of generated mutants survived existing tests (TypeScript 10.8%, JavaScript 9.4%); statement-block removal was 68% of all mutants [read] — [same](https://ar5iv.labs.arxiv.org/html/2102.11378)
- Google (ICSE 2021): of 1,502 high-priority bugs, 1,043 (about 70%) had a fault-coupled mutant, i.e. mutation testing would have shown a live mutant on the bug-introducing change. Developers exposed to mutants wrote more tests (Spearman 0.9 with test hunks) and survivability fell over time [read] — [ar5iv 2103.07189](https://ar5iv.labs.arxiv.org/html/2103.07189)
- Meta ACH (2025): LLM generates targeted mutants plus tests that kill them; engineers accepted 73% of generated tests, 36% judged privacy-relevant. LLM equivalent-mutant detector: precision 0.79 / recall 0.47, rising to 0.95 / 0.96 with simple pre-processing [snippet] — [arXiv 2501.12862](https://arxiv.org/html/2501.12862v1), [Meta blog](https://engineering.fb.com/2025/09/30/security/llms-are-the-key-to-mutation-testing-and-better-compliance/)
- cargo-mutants `--in-diff` mutates only code overlapping a git diff; its docs caveat that edits in one place can leave code elsewhere less well tested [snippet] — [mutants.rs in-diff](https://mutants.rs/in-diff.html), [PR workflow](https://mutants.rs/pr-diff.html)
- StrykerJS incremental mode (`--incremental`, since 6.2) reuses a stored report and compares code and test files; static mutants are a limitation; `--force` with `--mutate` reruns chosen files [snippet] — [Stryker docs](https://stryker-mutator.io/docs/stryker-js/incremental/)

### Inferences
- For an agent loop: mutate only changed, covered lines; one mutant per line; cap around 7 per file; time-box; hand survivors back to the implementer as concrete failing evidence. This avoids an LLM judging test adequacy at all.
- Uncovered changed lines need no mutants: the coverage gate already rejects them, so run coverage first.
- Surviving mutants should be advisory or threshold-based, not "must kill all": equivalent mutants exist, and Google's earlier work concluded full mutation adequacy is not practical ([ICST 2018](https://people.cs.umass.edu:443/~rjust/publ/industrial_mutation_icst_2018.pdf), [snippet]).

### Gaps
- Google publishes no compute cost or runtime figures in the text read (last ~30k characters of the page unread).
- No reliable published speed comparison of Stryker, mutmut, PIT, cargo-mutants; mutmut and PIT diff-scoping not verified. Benchmark on the target repo.

## 3. Flaky test handling

### Takeaway
Flakiness is common enough (Google about 16% of tests; Atlassian 15-21% of some build failures) that a single red run must not be treated as a code defect; rerun a few times in the same build, record the flip, quarantine, and never spend LLM tokens on a failure that passes on rerun.

### Cited Findings
- Google (2016): about 1.5% of all test runs report a flaky result; almost 16% of tests have some flakiness. Flaky = pass and fail on the same code [snippet; older than preferred] — [Google Testing Blog](https://testing.googleblog.com/2016/05/)
- Atlassian (2025-12-08): flaky failures are up to 21% of Jira Frontend master build failures and about 15% of Jira Backend failures, costing over 150,000 developer hours a year in one repo. Flakinator reruns failing tests in the same build with a configurable count (varies by test type), stopping at the first flip; also a Bayesian 0-1 score over a history window; quarantined tests still run off the main pipeline and return after a healthy period; owners get tickets with deadlines; 22,000+ builds recovered in a quarter, 7,000 unique flaky tests; 81% detection via retry for some products [read] — [Atlassian](https://www.atlassian.com/blog/atlassian-engineering/taming-test-flakiness-how-we-built-a-scalable-tool-to-detect-and-manage-flaky-tests)
- Meta (2020-12-10): treats flakiness as a degree, the Probabilistic Flakiness Score, rather than a yes/no label [snippet] — [Meta Engineering](https://engineering.fb.com/2020/12/10/developer-tools/probabilistic-flakiness/)
- DeFlaker (ICSE 2018): a newly failing test that executes none of the changed code is likely flaky. It caught 95.5% of confirmed flaky failures vs 23% for Maven's immediate same-JVM rerun (of 5,328 failures), with 1.5% false alarms. Rerun isolation matters (same JVM < fork < reboot) [snippet] — [paper](https://cs.cornell.edu/~legunsen/pubs/BellETAL18DeFlaker.pdf)
- One industrial case study (2024) put manual failed-build investigation at $5.67 vs $0.02 for an automatic rerun, and flaky overhead at at least 2.5% of productive developer time [snippet; source document not clearly identified in search output] — [TUM document](https://mediatum.ub.tum.de/doc/1730194/1730194.pdf)
- Vitest supports `--retry.count`, `--retry.delay`, and `--retry.condition` (regex on error message); default count 0 [read] — [Vitest CLI](https://vitest.dev/guide/cli)

### Inferences
- A practical policy: on red, rerun only failing tests 1-3 times in a fresh process; pass = record as flake and proceed; consistently fail = real. Also run them on base: failing there means pre-existing, not the agent's fault.
- For newly written tests use the inverse (TestGen-LLM): pass N=5 times before accepting.
- DeFlaker's rule is a free deterministic signal: failing test whose coverage does not intersect the diff suggests flake or environment.

### Gaps
- No published standard rerun count found; Atlassian does not state its numbers. No 2022-2026 update of Google's rates found.

## 4. Failure fingerprinting and retry-loop stopping

### Takeaway
Hashing a normalised failure to detect "same failure again" is established in error trackers and emerging in agent harnesses, but I found no controlled study showing how much it saves.

### Cited Findings
- Sentry groups events by fingerprint with priority custom rule > stack trace > exception > message; path noise such as revision hashes is normalised; message-only grouping is much less reliable; an embedding step can merge similar traces [snippet] — [Sentry grouping docs](https://docs.sentry.io/concepts/data-management/event-grouping/)
- Agent loop guards in open source and libraries: a per-tool streak keyed on an error hash, blocking after 5 identical errors and resetting on change or success — [rsclaw](https://docs.rs/crate/rsclaw/latest/source/src/agent/loop_detection.rs); Pydantic AI harness counts repeats in a sliding window (default 5 in 10) including alternating calls — [Pydantic](https://pydantic.dev/docs/ai/harness/detect-loops/index.md); warn first, stop on second detection — [koda](https://docs.rs/crate/koda-core/0.3.2/source/src/loop_guard.rs); count repeats only when output and status are also identical, so polling is not flagged — [atomcode](https://docs.rs/crate/atomcode-core/latest/source/src/turn/loop_guard.rs) [all snippet]

### Inferences
- Verification-loop fingerprint: hash of (gate name, failing test ids, exception type, top few in-repo frames), after stripping timestamps, addresses, UUIDs, temp paths, ports, durations and line numbers.
- Also hash the diff (or tree). Same tree + same gate = reuse the result. Same fingerprint after 2 fix attempts = stop retrying, escalate (different model, more context, or a human). A-B-A diff oscillation is detectable the same way.
- These thresholds are engineering judgement, not evidence-backed.

### Gaps
- No academic evaluation of fingerprint-based stopping in coding agents; no published precision/recall for Sentry grouping.

## 5. Risk-based and diff-scoped gating

### Takeaway
Running only affected tests is a safe, deterministic saving when backed by a periodic full run; learned selection and risk scoring at Meta give larger savings but need history a small project lacks.

### Cited Findings
- Meta Predictive Test Selection (2018): ML model halves infrastructure cost of testing changes while still reporting over 95% of individual test failures and over 99.9% of faulty changes; the blog says a third of tests are run [snippet; older than preferred] — [arXiv 1810.05286](https://arxiv.org/pdf/1810.05286.pdf), [Meta blog](https://engineering.fb.com/2018/11/21/developer-tools/predictive-test-selection/)
- Meta Diff Risk Score (blog 2025-08-06): fine-tuned Llama predicts likelihood a change causes an incident; during a 2024 partner event 10,000+ changes landed that a code freeze would have blocked, with minimal production impact. Note this is a model, not a deterministic rule [snippet] — [Meta Engineering](https://engineering.fb.com/2025/08/06/developer-tools/diff-risk-score-drs-ai-risk-aware-software-development-meta/), [paper](https://arxiv.org/html/2410.06351v1)
- A Meta follow-up (CORA) reports the code-oriented DRS discriminates poorly on config diffs; freeze gating thresholds of 5% / 10% / 50% for different zones [snippet] — [arXiv 2605.30208](https://arxiv.org/html/2605.30208)
- Turborepo `--affected` compares `main...HEAD` (override with `TURBO_SCM_BASE`/`HEAD`); package-level by default; a too-shallow clone makes every package count as changed [read] — [Turborepo run reference](https://turborepo.dev/docs/reference/run)
- `vitest related <files>` runs tests covering the listed sources but only follows static imports, not dynamic `import()`; `--changed [since]` runs tests affected by changed files; `--coverage.changed` restricts coverage to changed files [read] — [Vitest CLI](https://vitest.dev/guide/cli)
- Nx `affected -t test --base=...` rebuilds and retests only projects a change touches, with caching [snippet] — [Nx Vitest guide](https://nx.dev/docs/technologies/test-tools/vitest/guides)

### Inferences
- Deterministic risk tiers from the diff can decide whether an LLM review runs at all: docs/comment-only = no review; small diff, no sensitive paths, all gates green, diff coverage met = skip or cheap model; auth, migrations, CI config, dependencies, concurrency, public interfaces, test deletions, or large diffs = full review/human.
- Selection is unsound around dynamic imports, config, fixtures and lockfiles; force a full run on those paths and before merge.
- For a Rust workspace, crate-level reverse-dependency selection is the analogue (not researched).

### Gaps
- No published diff-size or path-rule thresholds with measured defect escape rates were found. Microsoft's data-driven test selection ([paper page](https://www.microsoft.com/en-us/research/publication/data-driven-test-selection-at-scale/)) surfaced but was not read.

## 6. Static and semantic checks

### Takeaway
Typecheck, lint, pattern rules and changed-line coverage are fast, reproducible and should run before any model call; they cover known classes, not intent or cross-file logic, and I found no measured overlap with LLM review findings.

### Cited Findings
- Semgrep diff-aware scanning reports only findings introduced since a baseline (`SEMGREP_BASELINE_REF`), scanning modified files; cross-file analysis is not supported in that mode; no scan-time figures published [read] — [Semgrep docs](https://docs.semgrep.dev/deployment/customize-ci-jobs)
- diff-cover with `--compare-branch` and `--fail-under=80` fails CI when changed-line coverage is below 80%; works on LCOV from Vitest and cargo llvm-cov (one project's write-up, not official docs) [snippet] — [write-up](https://instagit.com/tinyhumansai/openhuman/code-coverage-requirement-ci-enforcement.md)
- Benchmarks of static analyzers vs LLMs exist for vulnerability detection (SonarQube, CodeQL, Snyk vs three LLMs, 2025), and a 2026 project-scale study (222 real C/C++/Java vulnerabilities) finds LLM detectors have shallow interprocedural reasoning and source/sink errors; headline results not retrieved [snippet] — [arXiv 2508.04448](https://arxiv.org/pdf/2508.04448), [arXiv 2601.19239](https://arxiv.org/html/2601.19239v1)
- Vendor view (not peer reviewed): deterministic analyzers for known classes and style, LLM review for cross-file and intent issues [snippet] — [Qodo](https://www.qodo.ai/glossary/what-is-static-analysis-vs-ai-code-review/), [CodeRabbit](https://www.coderabbit.ai/guides/static-analysis-vs-ai-code-review)

### Inferences
- Every recurring LLM-review comment that can be expressed as a lint/Semgrep/AST rule (banned API, layering violation, raw colour, emoji) should be converted to one; it then costs nothing per run.
- Coverage proves lines executed, not that behaviour was asserted; pair it with mutation testing.

### Gaps
- No study quantifying what fraction of LLM review comments typecheck/lint/Semgrep would have caught. Worth measuring locally from past review output.

## 7. LLM-as-judge reliability and cost, and where deterministic checks are not enough

### Takeaway
LLM judges of code correctness are unstable and biased in both directions, and at about $15-25 per PR for a multi-agent review they are orders dearer than running a tool; use them as triage for what execution cannot check (intent, design, missing requirements), with claims confirmed by execution.

### Cited Findings
- Study of requirement-conformance judging (2026 preprint): false negative rates (rejecting correct code) for GPT-4o rose from 26.2% with a direct prompt to 73.2% with a full explain-and-fix prompt on HumanEval (35.9% to 87.9% on MBPP). Claude Sonnet 4.5 direct: FNR 26-59%, FPR 2.4-6.6% across three benchmarks; false positives (accepting buggy code) reached 22.5% for Gemini 2.0 Flash and 40% for Mistral Small on QuixBugs [read] — [arXiv 2603.00539](https://arxiv.org/html/2603.00539v1)
- Same paper: executing the judge's proposed fix against tests as a filter cut FNR sharply (e.g. Claude Sonnet 4.5 HumanEval 46.0% to 8.7%, MBPP 61.2% to 27.2%) with small FPR increases; works less well where tests are shallow [read; the paper has unexplained table inconsistencies] — [arXiv 2603.00539](https://arxiv.org/html/2603.00539v1)
- A study of 1,405 Java methods and 1,281 Python functions with eight LLMs found even the best judge frequently misjudges correctness (2025) [snippet] — [arXiv 2507.16587](https://arxiv.org/html/2507.16587v1)
- Judges show positive bias: true positive rate above 96% but true negative rate below 25% (not code-specific) [snippet] — [arXiv 2510.11822](https://arxiv.org/pdf/2510.11822)
- Pairwise code-judging verdicts can flip with small prompt edits and repeated runs (April 2026) [snippet] — [arXiv 2604.16790](https://arxiv.org/html/2604.16790)
- ESEM 2026 on patch correctness: LLM judge is a useful triage aid but insufficient as a standalone oracle; report false positive rates [snippet] — [LIPIcs ESEM 2026.21](https://drops.dagstuhl.de/storage/00lipics/lipics-vol394-esem2026/LIPIcs.ESEM.2026.21/LIPIcs.ESEM.2026.21.pdf)
- Anthropic's stated average for Claude Code Review is $15-25 per PR, token-billed and scaling with size; one user reported $107 per review (single anecdote) [snippet] — [The Register, 2026-03-09](https://www.theregister.com/2026/03/09/anthropic_debuts_code_review/), [docs](https://code.claude.com/docs/en/code-review-costs), [issue mirror](https://claudeissues.com/issue/34114-bug-code-review-costs-5-7x-stated-average-214-for-2-reviews)

### Inferences (synthesis: suggested gate order, cheapest first; not itself an evaluated pipeline)
1. Tamper and policy rules on the diff (test edits, skips, CI config, sensitive paths, size): milliseconds.
2. Format, typecheck, lint, Semgrep diff-aware.
3. Affected tests; rerun failures to separate flakes and pre-existing failures.
4. Fail-to-pass on base vs branch for the new tests; new tests pass 5 times.
5. Changed-line coverage threshold.
6. Diff-scoped mutation testing, time-boxed (only for non-trivial or risky changes).
7. LLM review only if all the above pass and the risk tier calls for it; ask it narrow questions deterministic gates cannot answer (does this meet the stated requirement, what is missing, design/security concerns), and prefer findings it can back with a failing test.
- Failures at any gate go back to the implementer with the fingerprint; identical repeats stop the loop.
- A terse judge prompt may be both cheaper and more accurate than an elaborate one for pass/fail (FNR finding above).

### When deterministic checks are not enough
- Weak or missing tests, under-specified requirements, and behaviour the tests never exercise (section 1); gamed tests; design, maintainability and security intent. All deterministic gates verify against what was written down, not what was meant (inference).

### Gaps
- No head-to-head study of "deterministic gates only" vs "gates plus LLM review" on defect escape rate or cost per accepted change.
- No independent measurement of average LLM review cost, and no human-agreement figures for agentic (tool-using) reviewers.
