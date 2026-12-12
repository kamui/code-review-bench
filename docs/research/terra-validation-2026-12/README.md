# Terra grading validation, 2026-12-12

All 16 Terra batches passed no-charge preflight. **No grader ran and no money was reserved.** The weekly subscription meter was at 99%, above the 95% stop. The [original hold](../terra-builtin-2026-11-13/grading/coordination-hold.v1.json) recorded no prior dispatch or reservation. The checked regrading archives and local queue records showed no later Terra grading charge. Recheck outstanding reservations before starting.

## Inputs

The isolated checkout at `8034f25e3d` restored the two `2026-11-13-codex-builtin-terra61-high` runs, original and matched, to the selection. It had 194 current batches and 16 missing. All 50 [saved links](../terra-builtin-2026-11-13/grading/claim-links.v1.json) matched the staged claims, 32 equivalent and 18 related. The batches held 48 admitted reviews with 69 items and two excluded tRPC predecessors with one item each.

Claude Code 2.1.346 passed its local probe for `claude-opus-5-5`. Preflight used the [replacement archives](../terra-builtin-2026-11-13/cache-replacements.v1.json) except on Bokeh and ripgrep. Five pinned toolchain supplements were restored. The three sequential preflight commands took 286.88 s with a mix of existing and newly built bases. This includes all three empty batches that the controller can skip.

`grade prepare-empty` produced complete remedy inventories with no items, recommendations, disputes or candidates for the nine admitted reviews of `m-grpc-go-7390`, `q-soba-195` and `x-kubernetes-141463`. Each batch kept its input fingerprint and created no clone, cache or dispatch record. No grade was mapped.

## Offline timing for [#572](https://github.com/kamui/code-review-bench/issues/572)

### Four-batch pilot

The [first measurements](timings.v1.json) cover four of the Terra batches.

| Seconds across four batches | Before, `2517a29f58` | After, `8034f25e3d` |
| --- | ---: | ---: |
| Preflight | 24.00 | 60.21 |
| Preparation | 51.42 | 23.51 |
| Combined | 75.42 | 83.73 |

Each installed release ran once per batch against identical inputs, alternating which version went first. Both had local archives and mirrors. The current release had warm shared bases. Standalone commands verified them in full and used a fresh client probe per preflight. The current empty batch used only `prepare-empty`. The first attempt to use a direct build failed the runtime check, so both sides were measured again with installed runtimes.

Preparation took 54% less time. The combined measurement was 11% slower. Base UI preflight alone took 41.73 s on the current release and 4.67 s on the earlier one. The full controller can reuse base verification and probe receipts. Standalone preflight cannot pass filesystem watches to a later controller process. For early checks use `grade preflight-inputs` and let the controller run full preflight before payment. These timings establish neither a controller speedup nor the requested 50% reduction across grading and audit.

### All 16 Terra batches

The [second comparison](standalone.v1.json) used the installed releases below. The newer release went first. Both prepared the same 16 inputs, with matching fingerprints, saved review hashes, packets, references, rubrics and execution policies. Each ran three grouped preflights with a local client probe. The newer release skipped preflight for the three empty batches and used `prepare-empty` for them.

| Seconds across 16 batches | Before, `2517a29f58` | After, `1ab9770690` |
| --- | ---: | ---: |
| Preflight | 28.457 | 219.793 |
| Preparation | 263.985 | 220.964 |
| Combined | 292.442 | 440.757 |

Preparation took 16.3% less time. **Standalone preflight and preparation together took 50.7% longer.** Rechecking shared bases in separate processes outweighed the preparation savings. The controller uses a different read-only base layout and can reuse verification while filesystem watches remain active. This was a single pass on a shared host with concurrent build and test activity. Live controller timing remains open.

### Reconstructing the 179 pending batches

Neither the registry nor [#527](https://github.com/kamui/code-review-bench/issues/527) supplied a frozen selection for the wider comparison. The [offline inventory](offline-selection.v1.json) records the following reconstruction at `be3323d165`.

1. Keep the 194 published run and target pairs. Check remaining manifests dated 2026-10-28 through 2026-12-07 inclusive. Require the effective packet and diff manifest hashes to match the published task revision, including any frozen packet replacement.
2. Require trials 1, 2 and 3 on one arm. Follow each replacement chain to an admitted attempt or a documented stop. The 537 trials yielded 536 admitted attempts and [one reviewer stop](../../../bench/runs/2026-10-28-claude-review-code-v4-haiku-r2/deviations/reviewer-stop.att-038.v1.json). Including predecessors gives 563 attempts.
3. Reuse the two staged Terra sources and their saved claim links. Give each additional run its own experimental configuration in an isolated registry. Inventory the reviews and generate the methodology plan there.

The plan added 179 batches from 20 runs, including 26 eligible for deterministic empty grading. All 16 Terra fingerprints matched the separate control plan. These counts describe coverage only. The published registry is unchanged and the Terra approval does not extend to the other 163 batches.

### Standalone timings across the reconstructed selection

**Preflight and preparation together took 12.4% longer** on the 178 pairs that both original releases could prepare. Preparation saved 919.932 s (34.8%), but preflight added 1,286.836 s. The [timings by run and target](paired-179.v1.json) include one additional pair measured separately below.

| Seconds across 178 pairs | Before, `2517a29f58` | After, `1ab9770690` |
| --- | ---: | ---: |
| Grouped preflight | 325.973 | 1,612.809 |
| Preparation for 152 nonempty batches | 2,342.528 | 1,613.891 |
| Preparation for 26 empty batches | 300.048 | 108.753 |
| Combined | 2,968.549 | 3,335.453 |

Each release ran 34 grouped preflights, split by run and cache requirements. The release going first alternated by group. Preparation ran one batch at a time. The newer release shared a client probe cache and used `prepare-empty` without preflight for the 26 eligible batches. Both sides used the same saved review hashes, input fingerprints, task packets, references, rubrics and execution policies. Totals sum successful command times and exclude cleanup, the refused preflight and a repeated preparation after a scratch cache cleanup error.

All 152 nonempty batches logged full base verification in both preflight and preparation on the newer release. These standalone processes cannot share the [controller's filesystem watches](../../grading-readiness.md#disk-space). The measurements include one pass with local caches and concurrent build and test activity. The 50% end-to-end grading and audit target remains unverified.

#### Separate ripgrep pair

The earlier release refused `n-ripgrep-2957` in `2026-11-21-claude-review-code-opus-1` because a path in backticks exposed the run and attempt names. Applying the [same blinding change](https://github.com/kamui/code-review-bench/pull/611) to both releases removed only the private directory prefix in one of 1,216 rendered reviews. The saved review stayed unchanged. The rerun preserved the relative script path and passed the identity check on both sides.

| Seconds for the patched pair | Earlier release with fix | Newer release with fix |
| --- | ---: | ---: |
| Preflight | 4.522 | 5.541 |
| Preparation | 7.836 | 4.657 |
| Combined | 12.358 | 10.198 |

## Four-worker projection for [#580](https://github.com/kamui/code-review-bench/issues/580)

The projection uses the [rule-v6 regrade](../rule-v6-regrade-2026-11-06/README.md). Matching archived dispatch hashes to Opus High assessment receipts yielded 193 mapped sessions out of 194 attempts. For each nonempty Terra batch, take the three nonempty sessions on the same target closest in item count, including ties. Use their median elapsed seconds between dispatch and completion. Schedule longest first on the first available worker.

| Target prefix in planned order | i | v | n | u | r | o | s | j | p | k | l | y | w |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Projected seconds | 298 | 225 | 204 | 175 | 147 | 145 | 125 | 121 | 99 | 88 | 87 | 75 | 59 |

The four workers would spend 437, 437, 480 and 494 s in sessions. This gives **3.74× before overhead** from 1,848 session seconds divided by 494 s. To reach 3× overall, the controller must finish in 616 s, leaving 122 s for all overhead outside the sessions. Preflight, empty batches, preparation, mapping, retries and archiving all count toward measured wall time. Verify against the controller's `invocations[].wallSeconds` and check disk usage and archived grade integrity on the live run.

If preflight takes the measured 219.793 s before the first launch, the projection falls to **2.59×** (1,848 ÷ 713.793) even before preparation, mapping and archiving. That scenario misses the 3× target. Measure the controller's own preflight before attributing this cost to live grading.

## Claim evidence for [#581](https://github.com/kamui/code-review-bench/issues/581)

Requests, Base UI and GraphQL JS 3457 cover 19 items in nine reviews. Their enriched preflights passed in 57.85 s. Preparing the three pairs with and without the [extracts](../../../bench/claims/evidence-extracts.selected-pr.v1.json) preserved the batch fingerprints, task packets, references, rubric, execution policy and validator inputs after matching blind tokens by review hash. The eight evidence files matched the independently generated packets byte for byte. The controls had no evidence files.

The owner approved a split of the same $50 ceiling with $38 for the 16 control batches and $12 for three enriched repeats, including retries. Use the same Opus High grader and pinned client. Keep enriched assessments in a separate copy of the staged records. Compare claim decomposition, recovery, fix sufficiency, unresolved findings, cost and session duration for each pair before considering a default change. No quality or cost comparison is available yet.
