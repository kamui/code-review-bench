# Claude usage capture gap, 2026-12-11

Part of [#576](https://github.com/kamui/code-review-bench/issues/576).

In the running `2026-11-20-claude-review-code-fable-5-2` run, 12 of 27 valid attempts filed with an unknown usage total. Each one keeps its whole $40 reservation, which is $480 of the run's $800 cap. This note finds the cause from saved attempts. It made no model calls.

Each fact is marked **run** (a command was run on saved files), **read** (read from saved files or code) or **reported** (taken from an earlier record).

## Two causes

The incomplete attempts in the five recent Fable runs fall into two groups. No attempt is in both.

| Run | Valid attempts | Incomplete | Cause |
| --- | ---: | ---: | --- |
| `2026-11-20-claude-review-code-fable-5-2` (running) | 27 | 12 | context compaction |
| `2026-11-20-claude-ce-fable-5-2-high` | 1 | 1 | context compaction |
| `2026-11-20-claude-review-code-fable-5-1` | 48 | 3 | one unfinished request |
| `2026-11-20-claude-ce-fable-5-1-high` (`cef-rest` branch) | 19 | 4 | one unfinished request |
| `2026-11-20-thermo-nuclear-review-claude-fable-5-2` | 48 | 0 | none |

(read: `attempt.json` `usage.metering_status` and each `incomplete-usage-reconcile` deviation)

### Context compaction: no local record

Fable 5.2 runs in a 200,000-token context window and Fable 5.1 in a 1,000,000-token one, so long Fable 5.2 sessions compact. (read: `contextWindow` in the `result` event) The session totals are the `cost-state` record and the `result` event's `modelUsage`. Claude Code counts each compaction request in them and writes that request to no transcript.

- All 12 incomplete attempts in the review-code run hold at least one `compact_boundary` record in the root transcript. None of the 15 complete ones holds one. (run)
- The shortfall grows with the number of compactions. In the review-code run, with one compaction the session totals exceed the requests' sums by 155,236 to 161,218 cache-read tokens and 9,354 to 12,054 output tokens. With two, by 306,432 to 321,329 cache-read and 22,160 to 23,331 output tokens. (run: `bench-tools usage claude` on each saved workspace)
- The compaction request's usage is in no saved file. The root transcript, the subagent transcripts, `stdout.jsonl` and `home/.claude.json` hold no per-request count for it. In `stdout.jsonl`, the `status: compacting` events and the `compact_boundary` event carry no usage. (read, attempt `att-002`)
- Priced at the client's own list prices, the missing requests cost $0.45 to $1.13 per attempt, 3.6% to 8.0% of the client's total. Over all 13 compaction attempts in both Fable 5.2 runs, that is $9.30 of $182.19, or 5.1%. (run)

The meter reads only local files, and the counts for these requests are not in them. Its sums cannot reach the session totals, so these attempts stay incomplete. The [owner's ruling](../../evidence-storage.md#claude-compaction-estimate) allows new runs to charge a bounded estimate for these gaps.

### One unfinished request, recovered from the session totals

In each of the 7 Fable 5.1 attempts, one subagent request in the middle of a transcript has no line with a `stop_reason`. The client wrote a line for each content block as it streamed and never wrote the request's last line. The recorded output count is 2 to 7 tokens. (run) In `att-008` of the review-code run, `stdout.jsonl` repeats the same partial count. (read)

- In all 7 attempts, the session's input, cache-write and cache-read sums equal the transcripts' exactly. Only output differs. (run)
- Every line of a request repeats the same input counts, so they are final from its first line. (read, `att-008`) When the input sums match, no request is missing, and the extra output in the session totals belongs to the one unfinished request.
- The `cost-state` record and the `result` event's `modelUsage` agree on every count in all 7. (run)

| Attempt | Output recorded | Output from the session totals |
| --- | ---: | ---: |
| `review-code-fable-5-1/att-008` | 3 | 1,464 |
| `review-code-fable-5-1/att-017` | 6 | 1,756 |
| `review-code-fable-5-1/att-041` | 5 | 3,880 |
| `ce-fable-5-1-high/att-001` | 5 | 1,314 |
| `ce-fable-5-1-high/att-007` | 7 | 3,734 |
| `ce-fable-5-1-high/att-014` | 2 | 4,402 |
| `ce-fable-5-1-high/att-020` | 3 | 1,839 |

After the repair, every one of the 7 meters complete. At the client's list prices its cost equals the client's `costUSD` to six decimal places. (run)

The [2026-10-21 re-meter](../builtin-output-undercount-2026-10-21/README.md) found the same pattern in 12 older `ce` attempts on Claude Code 2.1.284. The meter now repairs them the same way, and every repaired output count equals the saved client exit total in that note's `remeter.tsv`. (run, against the archives in `artifacts/transcripts`) Their filed records do not change, and the usage lower-bound deviation still applies to them.

## What the meter now does

`bench-tools usage claude` repairs a model's last unfinished request from the session totals only when all of these hold:

- it is the only unfinished request on that model, after the receipt repair;
- the session records every count for that model, and its input, cache-write and cache-read sums equal the requests';
- the session records more output than the requests.

When the session totals add no output, they may repeat the partial count, as Claude Code 2.1.294's did for built-in `/code-review` ([#289](https://github.com/kamui/code-review-bench/issues/289)). Then nothing is repaired. Two or more unfinished requests on one model cannot be split, so they stay incomplete too.

Each repair is listed under `completeness.session_repairs`. Filing writes the new output count into `usage-requests.jsonl`, with `"repaired": {"session_totals": <model>, "output_from": <recorded>}`.

When the sums still fall short and a transcript holds a `compact_boundary` record, the meter lists where each one is under `completeness.compactions`. It also adds a problem line that names the compactions.

## Effect on the five runs

Re-metered with the new meter (run):

| Run | Incomplete before | Incomplete after |
| --- | ---: | ---: |
| review-code Fable 5.2 | 12 of 27 | 12 of 27 (compaction) |
| ce Fable 5.2 | 1 of 1 | 1 of 1 (compaction) |
| review-code Fable 5.1 | 3 of 48 | 0 of 48 |
| ce Fable 5.1 | 4 of 19 | 0 of 19 |
| thermo-nuclear-review Fable 5.2 | 0 of 48 | 0 of 48 |

Frozen runs keep the meter they were frozen with, so filed records stay as they are. New runs use the new meter.
