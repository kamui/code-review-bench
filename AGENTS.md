# Benchmark runs

Before preparing, dispatching, resuming orchestration, or grading a benchmark, read [the clean-context policy](docs/clean-context.md). Spawn benchmark orchestration and review subagents with `fork_turns="none"`; provide a task brief instead of inherited conversation history.

Reviewer sessions use an empty harness: only the selected skill, pinned task, and common execution policy supplement the native client. Exclude ambient repository instructions and personal configuration from those sessions; this file governs orchestration only.

Keep frozen runs and raw evidence immutable. Record runner changes as versioned deviations; preserve invalid attempts and include replacement usage. Ask for additional approval when a required action is blocked rather than cancelling the run.

Before pushing benchmark or grading work, run `bun run verify:import`. It fails when an imported file changed, for example a client registry that a run pinned to a new client version. To keep an intended edit, run the `--preserve` command the failure prints and commit the files it writes with the edit.

The roster, [`bench/roster.json`](bench/roster.json), records the models that benchmarks currently run against by default, by client, each with its efforts. Run `bun run roster` before planning a benchmark and fix any violation it reports. A new benchmark covers every roster model whose client can run the method. When asked to fill in missing benchmarks, plan the lines the command marks `missing`. Copy model identifiers and efforts from its output. The roster is only a default. Benchmark other models or clients when the user asks, and change the roster only when the user asks.

Plan only combinations that can run, and settle that before freezing a run. A model runs only on the client the roster lists it under; never plan it on another client. A method runs on a client only where a runner can load it there. `bun run roster` prints an existing method only for the clients it has already been benchmarked on. For a method with no benchmark yet, confirm an adapter exists for the client (the arm kinds in `bench/schema/arm.schema.json`) before planning it there. Skip every other combination; it is not a gap. List each skipped combination with its reason in the plan, so the user can correct it before any spend. Build an adapter, or substitute a client or model, only when the user asks. If a setup probe or first attempt shows a client rejecting a model or method, stop that arm, keep the failed attempt, and report it.

A built-in review command is one such method: Claude Code's `/code-review` runs only Claude models and `codex review` only OpenAI models. To compare models across vendors, load the same frozen skill in each client.

Before freezing a new skill arm, capture release provenance with `bench/tools/bench-tools skill-provenance collect` and pin its run-relative path and SHA-256 in the manifest arm's `skill_provenance`. Record the declared skill version when available; omit it when no version is established. Use the published release date for the exact runtime files, or the last commit affecting runtime files when no release date is established. Include referenced Markdown and scripts; exclude design, changelog, history, and test-only files. See [release provenance](docs/review-editions.md#release-provenance). Never substitute the benchmark date or filesystem mtime.

Use the [shared claim adjudication workflow](docs/claim-adjudication.md) for new grading batches: inventory saved reviews and link repeated claims in the current claims before grading. `bench-tools grade prepare` reads those claims and their saved decisions from `bench/grading/current/`. Pending or proposed eligibility decisions remain unresolved; approved disputed decisions require the user's saved ruling. Reconcile every equivalent item, including past rejections, through new mapping versions. Keep claim records out of reviewer sessions. Before asking the user to decide a candidate, a credit question, a grouping, a label, a control or an audit reconciliation, write the decision's record as [the adjudication record](docs/adjudication-record.md) describes.

After verified evidence capture, remove each completed valid attempt's rebuildable `clone` and `clone-cache`, and the `bench-tools` copy in its frozen forge, through `bench-tools prune-workspace`. The runner enforces this after filing; external controllers using older frozen runners must invoke the same cleanup. Preserve raw reviews, usage, grades, reports, `home`, and `clone-work`. Never prune active, failed, modified, or unverified attempts. Retain the cleanup receipt, and resolve cleanup failures before launching more reviews. Grading workspaces follow the same rules through `bench-tools grade map` and `bench-tools prune-workspace --grading-work`. Grade one target at a time unless `bench-tools regrade run --workers` bounds the concurrent batches, and leave the `BENCH_DISK_RESERVE_GIB` free-space refusal in place; see [disk space](docs/grading-readiness.md#disk-space).

Before a benchmark run's pull request merges, publish the run's raw logs and transcripts with `bench-tools evidence publish-run --run bench/runs/<run>` and commit the manifest, receipt and `transcripts.json` files it names. The owner's standing authorization covers this, so do not ask first and do not leave the files in a worktree. `bun run verify:runs` fails in CI for a finished run that is not published. An issue that rules out a transcript release wins for its run; do not add that line to a benchmark issue by default. See [publish a finished run](docs/evidence-storage.md#publish-a-finished-run).

Keep required evidence shared through the [evidence storage contract](docs/evidence-storage.md). Whole-workspace retirement is separate from valid-only clone pruning: use `bench-tools retire-workspace` during an exclusive maintenance window, only after its complete inventory, investigation closure, manifest and restoration receipt are pushed to the canonical repository. This permits a closed failed attempt only when diagnostics, disposition, accounting and replacement lineage are preserved. Active, modified, unverified, unclassified and investigation-open work remains protected. Preserve workspaces referenced by controlling reservations, including priced receipts and resolved zero-charge proofs, while the ledger still depends on their local bytes.

New transcripts and saved client files hold account identifiers and machine names. `bench-tools` redacts transcript and grading archives and filed copies when it writes them, and the commit hooks, CI and `evidence pack` refuse what is left. Fix a `would change` refusal with `bench-tools redaction apply` before any record pins the file's hash; redact a `cannot redact` file by other means or leave it out. Never write the real values or machine names in a commit, pull request, issue or doc. See [redaction](docs/evidence-storage.md#redaction).

The explorer and `bun run scorecard` show the current v1 scorecard only. Every rate, average and recommendation comes from `src/lib/scoring.ts`; display code formats kernel results and never computes or substitutes one. Keep an unavailable value unavailable with its reason, keep the dimensions separate, and add no blended score, ranking or winner rule. A list may start sorted by one stated measure; that order is a sort, not a score. Check display changes with `bun run dev:fixture`; its fixture is never benchmark evidence. See the [explorer scorecard](docs/current-grading.md#explorer-scorecard).

After publishing a new benchmark in the current scoreboard registry, regenerate the explorer data and verify the hero's task, known-problem, skill, and model counts. Follow the counting rules in [Future benchmark runs](docs/maintaining.md#future-benchmark-runs); totals cover the full published dataset, not the active chart filters.

Write commits and PRs as the user's work, without model attribution or co-author trailers. Never bypass commit hooks.

## Agent skills

### Issue tracker

Issues and specs live in GitHub Issues for `kamui/code-review-bench`. Before issue work, read `docs/agents/issue-tracker.md`.

### Triage labels

Use the five default triage labels. Before triage, read the role mapping in `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout: root `GLOSSARY.md` and `docs/adr/`. Before exploring the codebase, read `docs/agents/domain.md`.
