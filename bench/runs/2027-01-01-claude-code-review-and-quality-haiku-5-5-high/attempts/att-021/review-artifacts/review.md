# Code Review: grpc/grpc-go#7390 — "grpc: Hold mutex while calling resetTransport to prevent concurrent connection attempts"

**Reviewed ref:** `review-head` = `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6` (matches the PR head SHA). Checkout was clean (`git status --short` empty) before and after the review.
**Range:** `main...review-head`, merge-base `daab56344e612097fd50c46c433de5d9b6013837`. One file changed (`clientconn.go`, +6 / −7), four commits.

## Context

`addrConn.connect()` checked `state == Idle` under `ac.mu`, released the lock, and then called `resetTransport()`, which re-acquired the lock and set the state to `Connecting`. Two `connect()` calls could both observe `Idle` in the gap and dial in parallel. The change keeps `ac.mu` held from the Idle check through the `Connecting` transition: `resetTransport` becomes `resetTransportAndUnlock`, which is entered with the lock held and releases it. The root cause and the reproduction rate (~0.4%) are documented in the linked issue #7365.

## Five-Axis Review

### 1. Correctness — no blocking issues

- The fix is sound. `connect()` performs the Idle check and calls `resetTransportAndUnlock()` in one critical section, and the state is set to `Connecting` before the unlock (`clientconn.go:1234`–`1266`). A second `connect()` now sees `Connecting` and returns.
- Lock accounting: I traced every path through `connect()` (Shutdown, non-Idle, and the dial path), `updateAddrs()` (equal-addresses early return, Ready-and-matching early return, and the `go` path), and the `acCtx.Err() != nil` early return in `resetTransportAndUnlock`. Each path releases `ac.mu` exactly once.
- Callers: `resetTransport` had exactly two callers (`clientconn.go:922` in `connect`, `clientconn.go:996` in `updateAddrs`), both of which now hold the lock. `balancer_wrapper.go:276` calls `connect()`, not the changed function. No other references exist outside the log-message strings that the end2end tests match (`test/end2end_test.go:3597`, `test/goaway_test.go:271`). Those strings are unchanged.
- Early-return semantics when `acCtx` is cancelled: the state is left as-is (Idle) rather than set to `Connecting`. This was discussed in the PR thread and is the same as before the change.

### 2. Readability & Simplicity

- **Nit:** the commit message `6214c9dd` ("Make callers of resetBackoff() lock the mutex") names the wrong function; that commit changes `resetTransport`. See finding 4.
- The lock-handoff pattern (caller locks, spawned goroutine unlocks) is unusual in Go. It is documented by the new doc comment, which is adequate. See finding 1 for the one place where the surrounding comment no longer matches the code.

### 3. Architecture

- The change keeps the existing structure and adds no new abstraction. The lock-ownership contract is enforced by convention plus the `Locked`/`AndUnlock` naming rather than by the type system. Consistent with the rest of `clientconn.go` (the PR thread also explains why `TryLock` was rejected). No change requested.

### 4. Security

- No issues. No input handling, secrets, or external data flow is affected.

### 5. Performance

- No regression. The lock is held for the same sections as before in `connect()`. In `updateAddrs()` the lock is now held across the `go` statement (a few instructions longer), which is negligible.

## Verification

- Checked the reviewed ref: `HEAD` matches the PR head; the tree was clean.
- `go vet .` (root package, offline, `GOFLAGS=-mod=mod GOPROXY=off GOTOOLCHAIN=local`) passed with no output.
- Focused race-enabled tests on the unmodified checkout:
  `go test -count=1 -race -v -run 'Test/(Dial|Reset|Backoff|CloseConn|ClientConn|UpdateAddresses|ConnectParams|WithBackoff|ClientUpdatesParams|Idle|Connectivity)' .`
  Result: 72 subtests PASS, no `DATA RACE` reports, `ok google.golang.org/grpc`.
- **Not run:** the `Test/AuthorityRevive` test from the originating issue (it lives in `xds/internal/xdsclient/tests`, outside the allowance for this review). The PR's own evidence (100,000 attempts without failure) is reported by the author and was not independently reproduced here. The full grpc-go suite was not run (unavailable per the execution policy).
- **Condition-inversion experiment: not performed.** The task did not explicitly permit testing a disposable copy of the code, so I did not mutate anything. Limitation: whether the suite would catch a reintroduced unlock-before-`resetTransport` gap was not verified by experiment. By reading, a regression of this kind is caught only by a timing-dependent test (the flake in #7365), so the suite has no deterministic guard for it. See finding 2.

## Findings

**Consider:** `clientconn.go:983` — the comment "We have to defer here because GracefulClose => onClose, which requires locking ac.mu" is no longer accurate after this change. `updateAddrs` still holds `ac.mu` when it spawns `go ac.resetTransportAndUnlock()`, so the deferred `ac.transport.GracefulClose()` (`clientconn.go:986`) runs while the lock is still held. Its `onClose` blocks until the spawned goroutine unlocks. I traced this and it does not deadlock: `resetTransportAndUnlock` takes no other locks before unlocking, and the old attempt's `onClose` returns early on the cancelled context. Behavior is correct, but the ordering now depends on the goroutine's unlock, which the comment does not say. Either restructure so `GracefulClose` runs after an explicit unlock, or update the comment to describe the handoff.
*Introduced by this change (previously the defer ran after `Unlock`).*

**Consider:** No regression test accompanies the fix. The PR adds no test; the verification is a 100,000-iteration flake measurement of a test in another package. The race is timing-dependent, so a deterministic test may need a hook. Even so, a test that calls `connect()` concurrently on an Idle `addrConn` and counts transports created would pin the behavior and would catch a reintroduction. The race itself predates this change (pre-existing in the base); the gap is in this PR's test coverage.

**Nit:** commit `6214c9dd` ("Make callers of resetBackoff() lock the mutex") describes `resetBackoff` but the commit changes `resetTransport`. Irrelevant if the PR is squash-merged; otherwise the message should name `resetTransport`.

**Nit:** the doc comment on `resetTransportAndUnlock` (`clientconn.go:1231`) says it "unconditionally connects the addrConn". It does not check `ac.state`, but it does return early when `ac.ctx` is cancelled. Consider "without checking the addrConn state" so the contract is precise for callers.

**Pre-existing vs. regression:** no regressions were found. The concurrent-dial race is pre-existing and is what this change fixes. No other pre-existing defects were identified in the touched code.

## Merge Recommendation

**Approve.** The change correctly closes the check-then-act window in `connect()`, every lock path releases exactly once, both callers hold the lock, and the focused race-enabled tests pass with no races. Findings 1 and 2 are worth considering but are not merge blockers; the nits are optional.
