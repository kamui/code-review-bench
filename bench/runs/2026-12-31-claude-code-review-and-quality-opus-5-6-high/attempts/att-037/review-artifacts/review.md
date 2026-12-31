# Review: grpc/grpc-go#7390 — Hold mutex while calling resetTransport to prevent concurrent connection attempts

**Verdict: Approve.** The change fixes the race at its source, and I found no regressions. None of the comments below blocks the merge.

**Reviewed ref:** `review-head` at `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6`, against `main` at `daab56344e612097fd50c46c433de5d9b6013837`. The checkout was clean before and after testing.

## What the change does

`connect()` used to check for IDLE, release `ac.mu`, and then call `resetTransport()`, which took the lock again before setting CONNECTING. A second `connect()` could pass the IDLE check in that gap, and both would dial. The lock is now held from the check until CONNECTING is set. `updateAddrs()` had a similar gap, and it now hands the held lock to the goroutine it starts.

## Findings

1. **Optional:** `clientconn.go:922` and `clientconn.go:996` — Add a regression test for the race this PR fixes.

   The PR changes no tests. The only existing guard is `Test/AuthorityRevive`, an xDS client test in another package. By the author's own numbers it failed 399 times in 100,000 runs with the bug present, so a revert of this change would almost always pass CI. I also found no existing test for the second path fixed here, two different `UpdateAddresses` calls in quick succession. In the base, both queued `resetTransport` goroutines could read the same new `ac.ctx`, so both could dial.

   A direct test is cheap. From an LB policy, call `sc.Connect()` many times on one idle SubConn and assert that the listener accepts exactly one connection. Then, on a READY SubConn, call `UpdateAddresses(B)` followed by `UpdateAddresses(C)` and assert that C gets exactly one connection and that A and B end up closed. I ran both shapes against this head from a scratch module and they passed. I did not run them against the base, so confirm that they fail there before relying on them.

2. **Nit:** `clientconn.go:994-996` — Say in the comment that the lock is handed to the new goroutine.

   `updateAddrs` now returns without unlocking `ac.mu`; the spawned goroutine unlocks it. That is legal in Go and correct here, but the comment above the `go` statement still only explains why a new attempt starts. Someone who later adds a line after the `go` statement could assume `ac.mu` is still theirs, or "fix" the apparently missing unlock. Suggested addition: `// Ownership of ac.mu passes to the new goroutine, so ac must not be accessed below.`

3. **Nit:** `clientconn.go:1231` — "unconditionally connects the addrConn" is not quite accurate.

   The function returns without connecting when `ac.ctx` is already cancelled (lines 1236-1239). What it skips is the connectivity state check, which is the caller's job. Suggested wording: `// resetTransportAndUnlock starts a connection attempt without checking ac.state. It does nothing but release the lock if ac.ctx is already done.`

4. **FYI (pre-existing, not a regression):** `clientconn.go:990-996` — A SubConn updated to an empty address list ends up in CONNECTING, not IDLE.

   `updateAddrs` sets IDLE when `len(addrs) == 0`, then starts a connection attempt anyway. That attempt sets CONNECTING, `tryAllAddrs` loops over nothing and returns nil, and the attempt is treated as a success. The SubConn then stays in CONNECTING until its addresses change or it is shut down. The base does the same. The in-tree `pick_first` and `grpclb` policies shut the SubConn down instead of passing an empty list, so this mainly affects custom policies. I established this by reading the code, not with a test. No action is needed in this PR.

## Five axes

- **Correctness:** Every path through `resetTransportAndUnlock` releases the lock, including the early return for a cancelled context, and both call sites hold it on entry. I looked for a deadlock in `updateAddrs`, where the deferred `GracefulClose()` needs `ac.mu` while the new goroutine holds it. There is none: the goroutine releases the lock before dialling and waits on nothing that `updateAddrs` or the transport holds. State updates made under the lock are only queued to the balancer's serializer.
- **Readability:** The new name states the locking contract. The two nits cover the remaining gaps.
- **Architecture:** This is a small fix in the right place. It removes an unlock/relock pair and adds no new state. `clientconn.go` was already large, and this change makes it one line shorter.
- **Security:** No new inputs, dependencies or trust boundaries. The fix also stops orphaned connections from building up.
- **Performance:** `ac.mu` is on the RPC path, but the work done under it is essentially unchanged. Dialling and backoff still happen without the lock.

## Verification

All runs were offline on Go 1.26.5, and all test runs used `-race`.

| Check | Result |
| --- | --- |
| `go build ./...`, and `go vet` on the root package | Pass |
| Root package tests | Pass |
| `Test/AuthorityRevive`, 40 runs | Pass. Too few to demonstrate the fix, given the 0.4% failure rate |
| `./test`, limited to SubConn, GOAWAY, pick_first, backoff and idle tests | 35 passed |
| `./balancer/grpclb`, `./internal/balancer/gracefulswitch` | Pass |
| Scratch probe: 50 `Connect()` calls on one SubConn, 500 iterations | Exactly one connection every time |
| Scratch probe: two `UpdateAddresses` calls in a row, 300 iterations | One connection to the final address and none left open to the others, every time |

**Limitations**

- I did not run the skill's condition inversion experiment, because the task does not explicitly permit testing a modified disposable copy. The claim that existing tests would rarely catch a revert rests on the author's reported failure rate.
- The probes ran only on the head, so they show correct behaviour there but not a before/after difference.
- I did not run the full grpc-go suite, and I did not reproduce the author's 100,000-run result.

## Merge recommendation

- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed
