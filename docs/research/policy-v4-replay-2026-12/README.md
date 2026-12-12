# Policy v4 replay, 2026-12

This note backs [ADR-0009](../../adr/0009-settle-adjudications-autonomously-with-post-hoc-veto.md) and issue [#586](https://github.com/kamui/code-review-bench/issues/586). It measures how often the parties' agreement on a saved decision matched the decision that stands, under the gates drafted for policy v4 and under variants of them. It ran offline over saved records only. No model session ran for it.

The saved replay uses the [draft at cb4ac1e935](https://github.com/kamui/code-review-bench/blob/cb4ac1e935942d6b23e569bf23ebf5a9f519ad1a/bench/grading/delegation.v4.json). The adopted policy disables majority decisions for pre-existing admissions. That tier was closed in the replay.

## What was run

`bench-tools ruling replay` now reads a version 4 policy as well as a version 3 one. Each output below is that command's whole output, saved as printed:

| Policy | Command | Output |
| --- | --- | --- |
| Policy v3, adopted | `bench-tools ruling replay` | [replay-v3.md](replay-v3.md) |
| Policy v4, draft | `bench-tools ruling replay --policy bench/grading/delegation.v4.json` | [replay-v4-draft.md](replay-v4-draft.md), [JSON](replay-v4-draft.json) |
| Every type with a gate, every reconciliation at any confidence | `--policy docs/research/policy-v4-replay-2026-12/variants/every-type-open.json` | [replay-variant-every-type-open.md](replay-variant-every-type-open.md) |
| A majority may admit a new problem | `--policy docs/research/policy-v4-replay-2026-12/variants/panel-may-admit-new-problems.json` | [replay-variant-panel-may-admit-new-problems.md](replay-variant-panel-may-admit-new-problems.md) |
| The recommender at medium or high confidence on every gated type | `--policy docs/research/policy-v4-replay-2026-12/variants/recommender-medium-or-high.json` | [replay-variant-recommender-medium-or-high.md](replay-variant-recommender-medium-or-high.md) |

The variant policies are in [`variants/`](variants/). To try another, copy one, edit it and pass it with `--policy`.

## The records

The replay reads 499 decisions saved in 22 rounds on 16 pull requests. The first round is the second pass of 2026-10-05 and the last is the reach candidates of 2026-11-20. A 23rd round file, `terra-builtin-policy-v3`, holds no decision yet, and the round of 2026-11-14 was replaced by the one of 2026-11-16.

Who answered:

| Decision type | Decisions | Recommender | Blind answers |
| --- | --- | --- | --- |
| `candidate` | 120 | Claude Opus 5.5 | GPT 6.1 Sol and GPT 6 Astra on 95; Claude Opus and Claude Sonnet on 25, by the owner's same-family permission |
| `reconciliation` | 172 | Claude Opus 5.5 | none |
| `band` | 114 | Claude Opus 5.5 | GPT 6.1 Sol on 108; Claude on 6, by the same permission |
| `recovery` | 53 | Claude Opus 5.5 on 51, GPT 6 Astra on 2 | GPT on 45, GLM 5.3 Flash on 6, Claude on 2 |
| `pre-existing-admission` | 31 | Claude Opus 5.5 | GPT 6.1 Sol and GPT 6 Astra |
| `pre-existing-raise` | 6 | Claude Opus 5.5 | GPT 6.1 Sol and GPT 6 Astra |
| `grouping` | 2 | Claude Opus 5.5 | GPT 6.1 Sol and GPT 6 Astra |
| `pre-existing-grouping` | 1 | Claude Opus 5.5 | GPT 6.1 Sol and GPT 6 Astra |
| `control` | 0 | | |

Both blind answers on a record always come from one model family. So every majority below spans two families, the recommender's and the assessors'. No saved record has three. The 31 records with same-family blind answers do not count, as under v3.

## Results under the draft

| Decision type | Decisions | Never needed | Unanimous: stands / passed | Majority: stands / passed | New problems: stands / passed | Owner | Bars met: unanimous, majority, new problems |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `pre-existing-admission` | 31 | 0 | 23 / 23 | 5 / 5 | | 3 | met, not met |
| `candidate` | 120 | 0 | 16 / 16 | 9 / 10 | 17 / 20 | 74 | met, met, met |
| `band` | 114 | 66 | 28 / 30 | | | 18 | met |
| `reconciliation` | 172 | 0 | 78 / 87 | | | 64 | not met |
| `recovery`, `pre-existing-raise`, `grouping`, `pre-existing-grouping`, `control` | 62 | | owner | | | 62 | |

The 21 reconciliations that agents settled under v3 in the round of 2026-11-16 have no later owner record, so they count on neither side and are not in the table's columns.

Of the 412 decisions that needed one, tiers that meet their bar settle 99 and 93 of them stand. Every gate in the draft, open or not, settles 191, and 176 stand. Policy v3's open types settle 69 the same day, and 67 stand.

Why the 74 candidates still go to the owner. One decision can have several reasons.

| Reason | Candidates |
| --- | --- |
| First answers that do not count: same-family, contract 1, reconstructed or written late | 32 |
| An answer of cannot-tell, unproven or relied-on | 17 |
| A review of a saved ruling | 15 |
| No unanimous answer and no majority | 12 |
| A majority for a new problem | 8 |

## Per decision type

**New problems.** All three parties agreed on 20 new problems on 9 pull requests, and 17 stand. Of the other three, the owner judged one outside the change's scope, one a duplicate of a problem admitted in the same round, and one a suggestion. A majority agreed on 6 more, and 2 stand. The owner judged three of the other four outside the change's scope and one a suggestion. If the recommender must also be at medium or high confidence, 10 of 11 unanimous new problems stand. That term applies only to the unanimous tier, so in that variant most of the decisions it removes settle by majority instead.

**Candidates that are not new problems.** Unanimous, 16 of 16 on 8 pull requests. By majority, 9 of 10 on 4 pull requests. In the one miss, the majority said suggestion and the owner decided a duplicate of a known problem.

**Pre-existing admissions.** Unanimous, 23 of 23. By majority, 5 of 5 on 2 pull requests, short of the read-in-full bar's 10 decisions on 3 pull requests.

**Labels.** 28 of 30. Both misses are problems the parties called serious and the owner called other material, in the round of 2026-10-27. The records do not split labels on pre-existing problems from labels on new ones, so the two are pooled.

**Reconciliation.** At medium or high confidence, 78 of 87 stand, which is 89.7%. By round, they stood 31 of 31 on 2026-10-31, 19 of 26 on 2026-11-04, 24 of 24 on 2026-11-09 and 4 of 6 on 2026-11-16. At low confidence, 56 of 64 stand. Reconciliation records hold no blind answer, so a blind check on the low-confidence calls cannot be replayed.

**Credit.** Under the every-type-open variant, unanimous answers stand 12 of 17 and majorities 4 of 10. In ten of the eleven misses, the parties said the comment does not say what goes wrong and the owner said it does. The eleventh differs on whether the comment identifies the cause as a fault. The credit rule changed during the period. Six credit decisions are saved under rule v5, and none under the current rule, v6.

**Pre-existing credit and grouping.** Of 6 pre-existing credit decisions, 4 would settle if open, and all 4 stand. Of 2 grouping decisions, all three parties agreed on 1, and it stands. On the only pre-existing grouping, a majority named the wrong problem.

## The digest each round would have held

The table copies the draft's output, which counts every gate as open. "Sampled" is one in five unanimous settlements, rounded up. "Vetoes" are the settlements the owner decided otherwise. The circuit breaker trips at 2 vetoes of one type.

| Round | Unanimous | Sampled | Majority | New problems | Owner | Vetoes | Circuit breaker |
| --- | --- | --- | --- | --- | --- | --- | --- |
| second-pass | 1 | 1 | 0 | 0 | 24 |  |  |
| issue-59-confirmations | 0 | 0 | 0 | 0 | 2 |  |  |
| last-push | 3 | 1 | 2 | 1 | 17 |  |  |
| regrade | 8 | 2 | 3 | 5 | 23 | candidate 1 |  |
| older-activation | 15 | 3 | 1 | 0 | 7 |  |  |
| regrade-v10 | 15 | 3 | 4 | 0 | 26 | candidate 1 |  |
| regrade-v3 | 9 | 2 | 1 | 0 | 9 |  |  |
| regrade-v3b | 1 | 1 | 1 | 0 | 1 |  |  |
| rule-v4-credit | 0 | 0 | 0 | 0 | 3 |  |  |
| rule-v4-candidates | 17 | 4 | 3 | 14 | 12 | band 2, candidate 2 | band, candidate |
| rule-v4-post-filing-candidates | 0 | 0 | 0 | 0 | 6 |  |  |
| audit-v2-reconciliation-2026-10-31 | 31 | 7 | 0 | 0 | 16 |  |  |
| rule-v5-rulings-2026-11-02 | 0 | 0 | 0 | 0 | 6 |  |  |
| audit-v2-r2-reconciliation-2026-11-04 | 26 | 6 | 0 | 0 | 32 | reconciliation 7 | reconciliation |
| owner-rulings-2026-11-04 | 0 | 0 | 0 | 0 | 3 |  |  |
| candidate-rulings-2026-11-07 | 0 | 0 | 0 | 0 | 8 |  |  |
| candidate-rulings-2026-11-08 | 0 | 0 | 0 | 0 | 2 |  |  |
| audit-v2-r3-reconciliation-2026-11-09 | 24 | 5 | 0 | 0 | 11 |  |  |
| soba-scope-candidates-2026-11-10 | 0 | 0 | 0 | 0 | 2 |  |  |
| candidate-rulings-2026-11-10 | 0 | 0 | 0 | 0 | 2 |  |  |
| audit-v2-r4-reconciliation-v3-2026-11-16 | 6 | 2 | 0 | 0 | 5 | reconciliation 2 | reconciliation |
| audit-r4-reach-candidates-2026-11-20 | 0 | 0 | 0 | 0 | 4 |  |  |

With the reconciliation tier closed, the owner queue in the reconciliation rounds grows by those rounds' unanimous counts, and the reconciliation vetoes and circuit breaker trips go away. The circuit breaker trips in the round of 2026-10-27 on two labels and on two new problems.

## Every decision that differs from the parties' answer

The 39 decisions below differ from the answer the parties settled on, under the every-type-open variant or the majority-for-new-problems variant. "Under the draft" says what happens to each under the draft: settled by an open tier and vetoed, settled by a tier that is closed today, or sent to the owner.

| Decision type | Round | Record | Tier | Settled | Decided | Under the draft |
| --- | --- | --- | --- | --- | --- | --- |
| `candidate` | regrade | [02-kubernetes-truncated-event-note.M1](../regrade-rulings-2026-10-13/rulings/02-kubernetes-truncated-event-note.M1.before.json) | unanimous | problem | outside-scope | open tier |
| `candidate` | regrade-v10 | [12-trpc-default-parameters.C1n](../regrade-v10-rulings-2026-10-17/rulings/12-trpc-default-parameters.C1n.before.json) | panel | suggestion | duplicate of GT-j2 | open tier |
| `candidate` | rule-v4-candidates | [14-hono-multipart-extra-param.M4b](../rule-v4-candidates-2026-10-27/rulings/14-hono-multipart-extra-param.M4b.before.json) | unanimous | problem | duplicate of 13-hono-multipart-whitespace.M4a | open tier |
| `candidate` | rule-v4-candidates | [18-hono-bun-uppercase-boundary.M1](../rule-v4-candidates-2026-10-27/rulings/18-hono-bun-uppercase-boundary.M1.before.json) | unanimous | problem | suggestion | open tier |
| `candidate` | regrade | [03-seaweedfs-listing-page-of-dead-names.M1](../regrade-rulings-2026-10-13/rulings/03-seaweedfs-listing-page-of-dead-names.M1.before.json) | panel | problem | outside-scope | owner: a majority cannot admit a new problem |
| `candidate` | regrade | [04-seaweedfs-expiry-branch-races.M2a](../regrade-rulings-2026-10-13/rulings/04-seaweedfs-expiry-branch-races.M2a.before.json) | panel | problem | outside-scope | owner: a majority cannot admit a new problem |
| `candidate` | regrade | [05-astro-edge-middleware-query-string.M1](../regrade-rulings-2026-10-13/rulings/05-astro-edge-middleware-query-string.M1.before.json) | panel | problem | outside-scope | owner: a majority cannot admit a new problem |
| `candidate` | regrade-v3 | [08-base-ui-first-render.C1nb](../regrade-v3-rulings-2026-10-23/rulings/08-base-ui-first-render.C1nb.before.json) | panel | problem | suggestion | owner: a majority cannot admit a new problem |
| `band` | rule-v4-candidates | [02-bokeh-historical-date.M1-label](../rule-v4-candidates-2026-10-27/rulings/02-bokeh-historical-date.M1-label.before.json) | unanimous | serious | other-material | open tier |
| `band` | rule-v4-candidates | [04-django-pooled-timezone.M3-label](../rule-v4-candidates-2026-10-27/rulings/04-django-pooled-timezone.M3-label.before.json) | unanimous | serious | other-material | open tier |
| `recovery` | second-pass | [30-base-ui-5460-Q5](../cohort-rebuild-2026-10-05/second-pass/rulings/30-base-ui-5460-Q5.before.json) | unanimous | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | does-not-recover (says what goes wrong: no, identifies the cause as a fault: no) | owner: type kept with the owner |
| `recovery` | regrade | [20-base-ui-validate-receives-text-comments.C1](../regrade-rulings-2026-10-13/rulings/20-base-ui-validate-receives-text-comments.C1.before.json) | unanimous | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `recovery` | regrade | [20-base-ui-validate-receives-text-comments.C2](../regrade-rulings-2026-10-13/rulings/20-base-ui-validate-receives-text-comments.C2.before.json) | unanimous | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `recovery` | regrade | [22-requests-tls-version-comments.C1](../regrade-rulings-2026-10-13/rulings/22-requests-tls-version-comments.C1.before.json) | unanimous | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `recovery` | regrade | [23-astro-no-secret-check-comment.C1](../regrade-rulings-2026-10-13/rulings/23-astro-no-secret-check-comment.C1.before.json) | panel | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `recovery` | regrade-v10 | [15-astro-empty-override.C3](../regrade-v10-rulings-2026-10-17/rulings/15-astro-empty-override.C3.before.json) | unanimous | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `recovery` | regrade-v10 | [23-seaweedfs-lost-directory-list.C1](../regrade-v10-rulings-2026-10-17/rulings/23-seaweedfs-lost-directory-list.C1.before.json) | panel | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `recovery` | regrade-v3b | [02-base-ui-disabled-baseline.C1](../regrade-v3b-rulings-2026-10-23/rulings/02-base-ui-disabled-baseline.C1.before.json) | panel | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `recovery` | rule-v4-credit | [01-graphql-js-unmeasured-cost-comments.C1](../rule-v4-credit-rulings-2026-10-26/rulings/01-graphql-js-unmeasured-cost-comments.C1.before.json) | panel | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `recovery` | rule-v4-credit | [01-graphql-js-unmeasured-cost-comments.C2](../rule-v4-credit-rulings-2026-10-26/rulings/01-graphql-js-unmeasured-cost-comments.C2.before.json) | panel | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `recovery` | rule-v4-credit | [02-base-ui-validator-described-in-words.C1](../rule-v4-credit-rulings-2026-10-26/rulings/02-base-ui-validator-described-in-words.C1.before.json) | panel | does-not-recover (says what goes wrong: no, identifies the cause as a fault: yes) | recovers (says what goes wrong: yes, identifies the cause as a fault: yes) | owner: type kept with the owner |
| `pre-existing-grouping` | older-activation | [11-trpc-class-instance-grouping.OP-grouping-j](../older-problem-activation-2026-10-13/rulings/11-trpc-class-instance-grouping.OP-grouping-j.before.json) | panel | same-family of A | same-family of PE-j1 | owner: type kept with the owner |
| `reconciliation` | audit-v2-reconciliation-2026-10-31 | [15-django-17914-pool-state-credit.u12](../audit-v2-reconciliation-2026-10-31/rulings/15-django-17914-pool-state-credit.u12.before.json) | unanimous | first-correct | first-error | owner: low confidence |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [02-django-17914-fallback-drop-blamed-on-pool.u01](../audit-v2-r2-reconciliation-2026-11-04/rulings/02-django-17914-fallback-drop-blamed-on-pool.u01.before.json) | unanimous | first-correct | first-error | closed tier: below its bar |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [07-seaweedfs-10735-helper-test-state.u38](../audit-v2-r2-reconciliation-2026-11-04/rulings/07-seaweedfs-10735-helper-test-state.u38.before.json) | unanimous | first-error | first-correct | closed tier: below its bar |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [12-hono-5067-guard-only-fix-bun.u16](../audit-v2-r2-reconciliation-2026-11-04/rulings/12-hono-5067-guard-only-fix-bun.u16.before.json) | unanimous | first-correct | first-error | owner: low confidence |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [24-django-17914-ignored-conn-params-gt-v15-credit.u13](../audit-v2-r2-reconciliation-2026-11-04/rulings/24-django-17914-ignored-conn-params-gt-v15-credit.u13.before.json) | unanimous | first-error | first-correct | owner: low confidence |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [24-django-17914-ignored-conn-params-gt-v15-credit.u14](../audit-v2-r2-reconciliation-2026-11-04/rulings/24-django-17914-ignored-conn-params-gt-v15-credit.u14.before.json) | unanimous | first-error | first-correct | owner: low confidence |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [27-hono-5067-parameter-after-boundary.u43](../audit-v2-r2-reconciliation-2026-11-04/rulings/27-hono-5067-parameter-after-boundary.u43.before.json) | unanimous | first-correct | first-error | owner: low confidence |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [27-hono-5067-parameter-after-boundary.u44](../audit-v2-r2-reconciliation-2026-11-04/rulings/27-hono-5067-parameter-after-boundary.u44.before.json) | unanimous | first-correct | first-error | owner: low confidence |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [29-base-ui-5460-validate-text-arguably-consistent.u47](../audit-v2-r2-reconciliation-2026-11-04/rulings/29-base-ui-5460-validate-text-arguably-consistent.u47.before.json) | unanimous | first-error | first-correct | closed tier: below its bar |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [29-base-ui-5460-validate-text-arguably-consistent.u48](../audit-v2-r2-reconciliation-2026-11-04/rulings/29-base-ui-5460-validate-text-arguably-consistent.u48.before.json) | unanimous | first-error | first-correct | closed tier: below its bar |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [31-requests-6667-subclass-conn-ca-certs-gt-i7.u49](../audit-v2-r2-reconciliation-2026-11-04/rulings/31-requests-6667-subclass-conn-ca-certs-gt-i7.u49.before.json) | unanimous | first-correct | first-error | closed tier: below its bar |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [31-requests-6667-subclass-conn-ca-certs-gt-i7.u50](../audit-v2-r2-reconciliation-2026-11-04/rulings/31-requests-6667-subclass-conn-ca-certs-gt-i7.u50.before.json) | unanimous | first-correct | first-error | closed tier: below its bar |
| `reconciliation` | audit-v2-r2-reconciliation-2026-11-04 | [38-django-17914-pe-v1-raise-cursor-claim.u02](../audit-v2-r2-reconciliation-2026-11-04/rulings/38-django-17914-pe-v1-raise-cursor-claim.u02.before.json) | unanimous | first-error | first-correct | closed tier: below its bar |
| `reconciliation` | audit-v2-r3-reconciliation-2026-11-09 | [01-ripgrep-2957-ksh-arrays-no-completer.u12](../audit-v2-r3-reconciliation-2026-11-09/rulings/01-ripgrep-2957-ksh-arrays-no-completer.u12.before.json) | unanimous | first-error | first-correct | owner: low confidence |
| `reconciliation` | audit-v2-r3-reconciliation-2026-11-09 | [02-ripgrep-2957-nounset-eval-every-shell-start.u18](../audit-v2-r3-reconciliation-2026-11-09/rulings/02-ripgrep-2957-nounset-eval-every-shell-start.u18.before.json) | unanimous | first-error | first-correct | owner: low confidence |
| `reconciliation` | audit-v2-r4-reconciliation-v3-2026-11-16 | [04-kubernetes-141463-limit-never-lower-not-guaranteed.u04](../audit-v2-r4-reconciliation-v3-2026-11-16/rulings/04-kubernetes-141463-limit-never-lower-not-guaranteed.u04.before.json) | unanimous | first-error | first-correct | closed tier: below its bar |
| `reconciliation` | audit-v2-r4-reconciliation-v3-2026-11-16 | [04-kubernetes-141463-limit-never-lower-not-guaranteed.u05](../audit-v2-r4-reconciliation-v3-2026-11-16/rulings/04-kubernetes-141463-limit-never-lower-not-guaranteed.u05.before.json) | unanimous | first-error | first-correct | closed tier: below its bar |

## Limits

- The owner saw the parties' answers before most of these decisions, so agreement is an upper bound on independent agreement.
- The gates and bars were chosen after reading these numbers, so every number here is in-sample.
- Every difference is counted as a veto. In a real digest the owner reads only one in five unanimous settlements, so most wrong unanimous settlements would not be seen in that round.
- Bars are applied over all saved rounds at once, not as each round would have opened.
- The replay does not apply the evidence a new problem needs, the blind audit calls, the reading in full of a tier's first round and of a stated gap or conflict, or the circuit breaker's pause.
- The majority tiers, grouping and pre-existing credit have few decisions, and control has none.
- Records span several rule versions and model setups, and the replay pools them.
- A three-family majority, a blind check on low-confidence reconciliations, and credit under rule v6 need new model sessions. This note runs none.
