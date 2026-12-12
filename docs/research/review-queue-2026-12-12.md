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

## Reproduce

Run from the repository root with Cargo's target directory on persistent storage. The timing test is opt-in and takes about three minutes.

```sh
cd rust/bench-tools
export CARGO_PROFILE_TEST_DEBUG=0
cargo test --locked --lib -- review_queue::tests subscription_meters::tests
cargo test --locked --lib measure_queue_throughput -- --ignored --nocapture
```
