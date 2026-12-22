# Neutral evidence for one decision

Return a `decision_evidence` object alongside the neutral `case`. Use exactly one of these fields for every decision.

- `comparisons` is a nonempty array with one entry per pair. Name the review's finding in `finding` and the other finding in `other_finding`. Use the exact known problem ID when a party names one in `same_fault_as`. Explain what both findings say in the case. For credit, use the failure the review actually describes. For reconciliation, compare the underlying findings. For credit pairs in the filed unit, use the claim ID as `finding` and the family or pre-existing problem ID as `other_finding`, and explain both in the case. Include each claim ID either grader credited and each family either grader compared with a claim.
- `no_pair` is a case-specific explanation of why there is only one finding. A single impact label can qualify. A disagreement between graders alone supplies no second finding. Missing evidence about an existing pair calls for a comparison that states the uncertainty.

Always compare for grouping, pre-existing grouping, recovery, pre-existing raise, and any candidate that a party calls a duplicate. Include every distinct pair any first answer identifies. Compare for any other decision when it weighs two findings.

Each pair holds three objects.

| Field | Question |
| --- | --- |
| `causal_identity` | Do both findings originate from the same specific implementation mistake? |
| `invariant_identity` | Do both findings identify a violation of the same correctness requirement? |
| `independent_fixability` | Can the underlying cause of one finding be corrected without correcting the underlying cause of the other, without introducing special cases or workarounds? |

For each, give an `answer` of `yes`, `no` or `partial`, what you `checked`, the `fact` that established and its verifiable `source` (source location, saved run or ruling). For `partial`, give a `partial_reason` explaining the overlap or uncertainty. Where possible run both failures against each minimal correction alone, then against both together.

## Refutation

What checked fact rules out this exact claim in the situation the reviewer describes?

When refutation is proposed or disputed, also supply a `refutation` object. Include it whenever a party calls a candidate refuted or either grader calls a reconciled claim refuted. This applies with either a comparison or a single finding. Preserve the exact assertion or necessary `premise`, what you `checked`, the established `fact` and its verifiable `source`. Give exactly one of the following.

- For a proposed refutation, give the `contradiction` that completes “The claim requires ___, but we verified ___, so ___ cannot be true.” Explain why the facts cannot both hold.
- If no fact rules it out, give the remaining `unknown`. A failed reproduction alone cannot disprove a possible failure. Apply the [existing truth test](../bench/rubric/scoring.safety-first.v6.md#2-answer-four-questions-in-order) for supported, unproven and unresolved claims.

Keep the reviewer's conditions and examples. A mistaken detail may leave the same point intact. A different true point cannot rescue a contradicted assertion. A shell error can occur even when registration succeeded, which rules out a claim that nothing registered. A passing check today cannot prove an author ran it earlier. For opinions, check the factual basis.

Keep picks, recommendation reasoning and `turns_on` out of these facts and out of the neutral case. If a first answer introduces an unexamined pair or proposes refutation without evidence, prepare the missing facts before presenting the decision. Keep the original first answers and distinguish what each party saw.

A candidate dossier proposing refutation or a reconciliation affirming a refuted first grade needs the checked contradiction. When a first answer introduces missing evidence, the pipeline names the missing check and the case directory. Save `supplement.json` there with `written_by`, the complete neutral `case` text and complete `decision_evidence`, then resume. The parties retain their original answers. The final case pin records `first_answers_read`, the original neutral file, and links the supplemented case for the owner. Manual preparers use the same pins.
