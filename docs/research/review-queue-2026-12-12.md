# Review queue verification for [#571](https://github.com/kamui/code-review-bench/issues/571)

On 2026-12-12 UTC the local queue ran six synthetic cells per invocation. Each invocation used a fresh fixture with one run, `max_in_flight = 3`, and five seconds of simulated review time per cell. The timer covered the queue command from entry to return, including process launches, claims and filing. Worker counts rotated through 1/2/3, 2/3/1 and 3/1/2 on a shared host.

| Workers | Elapsed seconds by repetition | Median seconds | Speedup vs. serial |
| ---: | ---: | ---: | ---: |
| 1 | 30.536, 30.673, 30.615 | 30.615 | 1.00× |
| 2 | 15.579, 15.429, 15.658 | 15.579 | 1.97× |
| 3 | 10.500, 10.604, 10.392 | 10.500 | 2.92× |

All 54 synthetic attempts filed with zero within-run ID collisions or replacements. The fixture uses the queue controller with a shell runner, fake meters and a simulated clock. The elapsed times measure local scheduling with a fixed delay. Real provisioning costs, model latency, usage capture and provider limits remain unmeasured.

A second run of the same fixture filed all 54 attempts without collisions or replacements. Median times were 30.537 s with one worker, 15.415 s with two and 10.342 s with three. The three-worker speedup was 2.95×.

The 15 local queue pins referenced nine distinct frozen runs. Each manifest limits that run to one in-flight attempt, so none can exercise concurrent cells within a run. No live review was dispatched and no frozen manifest changed. The separately approved parallel run is still needed to measure end-to-end speedup.

## Safeguards

The 93 queue and meter tests passed. A single waiting queue held all launches through successive weekly and per-model stops and an expired sign-in, then resumed all four cells after simulated renewal. Other tests covered the five-hour reset, HTTP 429 backoff, renewal with no active reviews, reservation ceilings, incomplete usage reconciliation and worker caps.

The overlap test for [#606](https://github.com/kamui/code-review-bench/issues/606) passed 1,000 of 1,000 repetitions across four concurrent test processes. A separate fault injection held the gate closed. The watchdog released it after 30 seconds, all four cells filed, and the test reported a timeout.

## Worker exit checks, 2026-12-14

The original fixture slept for 5 ms regardless of the requested delay. It could measure overlap but hid the five-second wait for a finished worker. The revised fixture uses the production polling interval and sleeps for the requested duration. Each fake review takes one second to expose the time the controller spends waiting.

The same six cells and worker rotation ran on a shared host, first with the [original controller](https://github.com/kamui/code-review-bench/blob/8fca1cd132b3f446aa964f94de41841c48f6c3c3/rust/bench-tools/src/review_queue.rs) and then with child exit checks every 250 ms during queue waits.

| Workers | Original seconds | Revised seconds | Median seconds |
| ---: | ---: | ---: | ---: |
| 1 | 30.424, 30.172, 30.618 | 7.796, 8.394, 7.950 | 30.424 → 7.950 |
| 2 | 15.967, 15.808, 15.812 | 3.917, 3.997, 3.732 | 15.812 → 3.917 |
| 3 | 10.858, 10.776, 10.817 | 2.649, 2.963, 3.045 | 10.817 → 2.963 |

Both controllers filed all 54 synthetic attempts with unique IDs within each invocation. The short delay magnifies the benefit of faster exit checks. Measuring end-to-end speedup still requires owner approval for matched serial and parallel runs on a non-quota-bound client, including a spend cap and a new freeze permitting two or three workers.

## Reproduce

Run from the repository root with Cargo's target directory on persistent storage. For the December 14 comparison, use [`tests.rs` from `209735daf4`](https://github.com/kamui/code-review-bench/blob/209735daf4a2f80a60d21172c66b68e211c0cd4e/rust/bench-tools/src/review_queue/tests.rs) with both controllers. Run only the timing test with the original controller linked above. Later tests call `wait_for_worker`, which the original controller lacks.

For the December 12 measurements, follow the [instructions from that revision](https://github.com/kamui/code-review-bench/blob/686e1dc422340e10b05bc4391a3935377c755982/docs/research/review-queue-2026-12-12.md#reproduce).

```sh
cd rust/bench-tools
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_BUILD_JOBS=1
cargo test --locked --lib -- review_queue::tests subscription_meters::tests
cargo test --locked --lib measure_queue_throughput -- --ignored --nocapture
```
