# Second grader test with Claude Opus 5.6

This private test repeats the second pass of December's evaluator audit with Claude Opus 5.6 at high effort. Claude Sonnet 5.5 was the second grader in December. It disputed 34 of the 111 claims of round 3b that the first grader had refuted, and the owner sided with it on one. The test asks whether Opus 5.6 raises fewer false alarms and still catches the errors the owner confirmed.

The owner [approved it](approval.md) on 2026-12-25. Nothing from it is a grade, an audit round or a claim, and no saved record changes.

## The two stages

| Stage | Round | Batches | Confirmed first-grader errors |
| --- | --- | ---: | ---: |
| 1 | `evaluator-audit-dec19-2026-main-round-3b` | 46 of 46 | 1 |
| 2 | `evaluator-audit-dec19-2026-last` | 9 of 92 | 21 |
| 2 | `issue-527-last-push-368ea5c1c816dcd4` | 2 of 35 | 3 |
| 2 | `evaluator-audit-dec19-2026-main` | 8 of 267 | 16 |
| 2 | `evaluator-audit-dec19-2026-main-round-2` | 9 of 262 | 15 |

Stage 2 takes the batches that hold a decision `first-error` in the round's `reconciliation.json`.

## Scoring, fixed before any result

`rust/bench-tools/examples/second_grader_score.rs` applies the rule of `bench-tools evaluator-audit compare`: a unit is disputed when the second grader's claim outcome, credit result, control result or pre-existing result differs from the first grader's.

- A false alarm is a disputed unit where the owner found the first grader correct.
- A caught error is a disputed unit where the owner found the first grader wrong.
  Any other answer counts, even a wrong one: in several of the 56 the owner found both graders wrong.
- A dispute December's second grader did not raise has no owner answer. It is listed and counts as neither.

Opus 5.6 passes with at most 16 false alarms among the 111 claims of stage 1 and at least 51 of the 56 confirmed errors caught over both stages. Stage 2 runs only if stage 1 has at most 16 false alarms.

```sh
cd rust/bench-tools && cargo build --locked --example second_grader_score && cd ../..
rust/bench-tools/target/debug/examples/second_grader_score
```

Without arguments the program scores the saved December verdicts. It fails unless every unit's result equals the round's saved comparison, stage 1 gives 34 disagreements with 33 false alarms, and all 56 errors are flagged.

## What the test cannot show

The owner reconciled only the units where Sonnet 5.5 disagreed with the first grader. The 56 errors are therefore known only because Sonnet disagreed, and Sonnet scores 56 of 56 by construction. The test cannot show whether a model finds errors that Sonnet missed. The records name no exception among the 56.

## Run it

`enter.sh` gives every command the environment of December's passes: a copy of the round's record bound over `bench/grading/current`, December's command profiles, and the same `node`, `zsh`, Go and Bun. The copies, roots, client and runtime store are under `.local`, which is not committed.

```sh
pass=docs/research/second-grader-opus56-2026-12-25/pass.sh
$pass authorize r3b   # writes the authorization once, with what is left of the $130 cap
$pass launch r3b
$pass status r3b
$pass stop r3b
```

## Stage 1 inputs against December's

Checked on 2026-12-26, before any session, on the 46 workspaces the tool's own preflight prepared:

- The plan regenerates byte for byte (SHA-256 `422125431ce4`), and all 46 input fingerprints equal December's.
- With each random review token replaced by the token December gave the same review, all 542 prepared files hold the same lines: packet, prompt, rubric, claim list, references, execution policy, command policy, reviews and validator inputs.
- The order of lines differs in 38 prompts, two `claims.md` files and two `validator/inputs.json` files. The tool sorts those lists by the random token, and all 92 preparations are in token order.
- The first grader's claim lists handed to `prepare` are byte-identical. They hold no outcome.
- The private keys, which no session sees, differ in the version of `bench-tools`.

What differs from December by design: the model, Claude Code 2.1.358 in place of 2.1.348, `bench-tools` from commit `65d80df35`, the price file, which now lists Opus 5.6, and the $6 session limit.

## Limits

| Limit | How it is enforced | What can overshoot it |
| --- | --- | --- |
| $130 over both stages | The driver starts a session only when settled charges, open reservations, the next $6 and $1 of headroom for each fit. `authorize` gives each part what the others left. | A session whose last response crosses its own $6 limit. The $1 of headroom is for that. |
| $6 a session | The client's `--max-budget-usd` | One response |
| No retries | `maxRetries` and `maxRetriesPerBatch` are 0, so the first failure stops the pass. A session the watchdog stopped cannot run again under this approval, and its $6 reservation stays in the total. | Nothing |
| 95% of the week | The driver reads the meters before a launch, from a reading at most five minutes old, and starts nothing from a rounded 95%, which is 94.5%. Stage 1 uses a rounded 94%, or 93.5%, so that running sessions can finish. The watchdog reads them every two minutes and stops running sessions at an unrounded 95%. | About two minutes of up to four sessions, and any other use of the same plan |
| Five-hour window | The driver starts nothing from a rounded 95%, and the launcher waits for the reset. | Sessions already running go on. If the window fills, a session fails and the pass stops, because there are no retries. |

The session limit is $6, not December's $3. Opus 5.6 costs twice Sonnet 5.5 for every kind of token, and the largest December session among these batches cost $2.32. At equal token use it costs $4.64 on Opus 5.6. A $3 limit would end several sessions early, and the first one would stop the pass.

## After a stop at the week's limit

The launcher does nothing more until its state is cleared. When the new week has begun:

```sh
state=.local/roots/main/.local/second-dec21-main-r3b-v1/launcher.json
jq 'del(.stopped) | .baseline = null | .phase = (if (.decisions | length) > 0 then "full" else "trial" end)' "$state" >"$state.new" && mv "$state.new" "$state"
```

Then launch again. The launcher also stops itself this way when the week resets during a pass. If the watchdog stopped sessions, the driver refuses to go on until each stopped attempt has a `disposition.json`. Writing one is a retry, so it needs the owner's approval.
