# Terra grading validation, 2026-12-12

All 16 Terra batches passed no-charge preflight. **No grader ran and no money was reserved.** The weekly subscription meter was at 99%, above the 95% stop. The [original hold](../terra-builtin-2026-11-13/grading/coordination-hold.v1.json) recorded no prior dispatch or reservation. The checked regrading archives and local queue records showed no later Terra grading charge. Recheck outstanding reservations before starting.

## Inputs

The isolated checkout at `8034f25e3d` restored the two `2026-11-13-codex-builtin-terra61-high` runs, original and matched, to the selection. It had 194 current batches and 16 missing. All 50 [saved links](../terra-builtin-2026-11-13/grading/claim-links.v1.json) matched the staged claims, 32 equivalent and 18 related. The batches held 48 admitted reviews with 69 items and two excluded tRPC predecessors with one item each.

Claude Code 2.1.346 passed its local probe for `claude-opus-5-5`. Preflight used the [replacement archives](../terra-builtin-2026-11-13/cache-replacements.v1.json) except on Bokeh and ripgrep. Five pinned toolchain supplements were restored. The three sequential preflight commands took 286.88 s with a mix of existing and newly built bases. This includes all three empty batches that the controller can skip.

`grade prepare-empty` produced complete remedy inventories with no items, recommendations, disputes or candidates for the nine admitted reviews of `m-grpc-go-7390`, `q-soba-195` and `x-kubernetes-141463`. Each batch kept its input fingerprint and created no clone, cache or dispatch record. No grade was mapped.

## Offline timing for [#572](https://github.com/kamui/code-review-bench/issues/572)

The [measurements](timings.v1.json) cover four of the Terra batches. The 179 pending batches mentioned in the issue have no matching source plan in the checked registry or [#527](https://github.com/kamui/code-review-bench/issues/527). Reconstructing that selection would require decisions about configurations and task placement.

| Seconds across four batches | Before, `2517a29f58` | After, `8034f25e3d` |
| --- | ---: | ---: |
| Preflight | 24.00 | 60.21 |
| Preparation | 51.42 | 23.51 |
| Combined | 75.42 | 83.73 |

Each installed release ran once per batch against identical inputs, alternating which version went first. Both had local archives and mirrors. The current release had warm shared bases. Standalone commands verified them in full and used a fresh client probe per preflight. The current empty batch used only `prepare-empty`. The first attempt to use a direct build failed the runtime check, so both sides were measured again with installed runtimes.

Preparation took 54% less time. The combined measurement was 11% slower. Base UI preflight alone took 41.73 s on the current release and 4.67 s on the earlier one. The full controller can reuse base verification and probe receipts. Standalone preflight cannot pass filesystem watches to a later controller process. For early checks use `grade preflight-inputs` and let the controller run full preflight before payment. These timings establish neither a controller speedup nor the requested 50% reduction across grading and audit.

## Four-worker projection for [#580](https://github.com/kamui/code-review-bench/issues/580)

The projection uses the [rule-v6 regrade](../rule-v6-regrade-2026-11-06/README.md). Matching archived dispatch hashes to Opus High assessment receipts yielded 193 mapped sessions out of 194 attempts. For each nonempty Terra batch, take the three nonempty sessions on the same target closest in item count, including ties. Use their median elapsed seconds between dispatch and completion. Schedule longest first on the first available worker.

| Target prefix in planned order | i | v | n | u | r | o | s | j | p | k | l | y | w |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Projected seconds | 298 | 225 | 204 | 175 | 147 | 145 | 125 | 121 | 99 | 88 | 87 | 75 | 59 |

The four workers would spend 437, 437, 480 and 494 s in sessions. This gives **3.74× before overhead** from 1,848 session seconds divided by 494 s. To reach 3× overall, the controller must finish in 616 s, leaving 122 s for all overhead outside the sessions. Preflight, empty batches, preparation, mapping, retries and archiving all count toward measured wall time. Verify against the controller's `invocations[].wallSeconds` and check disk usage and archived grade integrity on the live run.

## Claim evidence for [#581](https://github.com/kamui/code-review-bench/issues/581)

Requests, Base UI and GraphQL JS 3457 cover 19 items in nine reviews. Their enriched preflights passed in 57.85 s. Preparing the three pairs with and without the [extracts](../../../bench/claims/evidence-extracts.selected-pr.v1.json) preserved the batch fingerprints, task packets, references, rubric, execution policy and validator inputs after matching blind tokens by review hash. The eight evidence files matched the independently generated packets byte for byte. The controls had no evidence files.

The owner approved a split of the same $50 ceiling with $38 for the 16 control batches and $12 for three enriched repeats, including retries. Use the same Opus High grader and pinned client. Keep enriched assessments in a separate copy of the staged records. Compare claim decomposition, recovery, fix sufficiency, unresolved findings, cost and session duration for each pair before considering a default change. No quality or cost comparison is available yet.
