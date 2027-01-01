# Code Review: grpc/grpc-go#7390 — "grpc: Hold mutex while calling resetTransport to prevent concurrent connection attempts"

**Reviewed ref:** `review-head` = `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6` (the PR head). Range `main...review-head`, merge-base `daab56344e612097fd50c46c433de5d9b6013837`, 1 file, +6 / −7. The clone was clean (`git status --short` empty) before and after testing, and HEAD matched the PR head.

**Verdict: Approve.** The PR is already merged per the packet. There are no Critical or Required findings. Items 1–3 are worth a follow-up.

## Context

`connect()` checked `state == Idle` under `ac.mu`, then released the mutex before calling `resetTransport()`, which re-acquired it and set `Connecting`. Two callers could both pass the idle check. The change keeps the mutex held from the idle check through the `Connecting` transition by moving the unlock into `resetTransportAndUnlock()`. I read the race as fixed on the `connect()` path.

## Findings

**Consider:** `clientconn.go:983-996`. This change introduces the problem. `updateAddrs` now spawns `go ac.resetTransportAndUnlock()` at line 996 and returns while still holding `ac.mu`. Its deferred `ac.transport.GracefulClose()` (line 986) therefore runs with the mutex still locked. `GracefulClose` calls `onClose` (line 1352), which takes `ac.mu`. The comment at line 983 says the defer exists so that `onClose` runs without `ac.mu` held. That invariant is now false. The code works only because `resetTransportAndUnlock` releases the mutex on every path. The deferred `onClose` blocks until the spawned goroutine's first unlock. Any later edit in which the spawned goroutine waits on the `updateAddrs` caller, or on `onClose`, before unlocking would deadlock. Suggested fix: capture the transport, set `ac.transport = nil`, unlock, spawn the goroutine, then call `GracefulClose()` after the unlock. Alternatively, update the comment to describe the handoff.

**Consider:** `clientconn.go:1231-1234`. The lock handoff crosses goroutines. `resetTransportAndUnlock` requires the caller to hold `ac.mu`, and the function releases it, sometimes from a goroutine started by the caller. The contract lives only in a doc comment and in the discipline of every path. Structural remedy: split the function in two. A `*Locked` helper would do the `Idle`→`Connecting` transition and snapshot `addrs`, `ctx`, and the connect deadline while the caller holds the lock. The caller would then unlock in the same function that locked. A second, unlocked method would perform the dial. This removes the cross-goroutine unlock and the ordering issue in item 1. It also avoids the deadlock risk the PR discussion raised against re-locking inside `resetTransport`, because the caller owns the lock for its whole critical section.

**Consider:** `clientconn.go:906`. No regression test. The only evidence is the PR body's flake run (100000 attempts). That run is not reproducible from the repo. Codecov's "all modified lines covered" shows the lines execute, not that the race is exercised. A deterministic test would start several goroutines calling `ac.connect()` (or `acbw.Connect()`) on a freshly idle addrConn whose dial blocks. It would then assert that exactly one transport attempt is made, for example by counting accepted connections on a listener. I expect this test to fail on the pre-change code, but I did not verify that.

**Nit:** `clientconn.go:1231-1238`. The doc comment "unconditionally connects the addrConn" overstates the behavior. The function returns without dialing when `ac.ctx` is already canceled (lines 1235-1238), and it relies on callers for state checks. Suggested wording: "resetTransportAndUnlock starts a connection attempt for ac. ac.mu must be held on entry, and the function releases it on every return path. It returns without dialing if ac.ctx is already canceled."

**Nit:** `clientconn.go:1234`. The codebase marks lock-held helpers with a `Locked` suffix, for example `buildAndUpdateLocked`, `closeListenersLocked`, and `retryLocked`. The new `...AndUnlock` suffix adds a second convention for the same precondition. The name does describe the contract more precisely, so this is a style choice and not a required change.

**FYI:** Change description, clientconn.go (PR body and release note, not a line in the file). The release note says that only one transport is closed and the others are orphaned, and that orphaned transports "may get closed if the server returns an error". It does not say what a user would observe. The reviewer asked this directly (dfawley, 2024-07-08). The answer, given in a comment, is that the extra transports stay open until the server closes them. That answer belongs in the PR body or commit message.

## Checked, no finding

- **Lock balance.** I enumerated every path in `resetTransportAndUnlock` (lines 1234-1304). The early return at 1237 unlocks. The success path unlocks at 1262-1263. The error path re-locks at 1266 and unlocks on both of its returns. The backoff branch and the success tail at 1293-1303 are balanced. `connect()` unlocks on both early returns. `updateAddrs` unlocks on its early returns and hands off only on the spawning paths. I found no leak and no double unlock.
- **Callers.** A grep shows no remaining `resetTransport(` call sites. The only matches are test-expected log strings.
- **Pre-existing, unchanged.** If `acCtx` is already canceled, the function returns without updating state. Review threads 4-9 discussed this and concluded it is acceptable. It is not a regression.
- **Size and scope.** The change is 13 lines in one file and forms one logical change.
- **Security.** Nothing found.
- **Performance.** `updateAddrs` now waits for the spawned goroutine's first unlock before the deferred `GracefulClose`. This is negligible and was not measured.

## Verification performed

- `go test -race -count=1 -run '^Test$' .` in the clone root (root package, race detector): **ok**, 14.3s.
- `go test -count=1 -run '^Test$' ./test` in the clone root (no race detector): **ok**, 34.8s.
- Go commands used `GOMODCACHE` and `GOCACHE` from the attempt's dependency cache, with `GOFLAGS=-mod=mod GOPROXY=off GOTOOLCHAIN=local`.

## Not done, and why

- **Condition-inversion mutation experiment.** Not run. The task does not explicitly permit testing a disposable copy, and the clone must not be changed. As a result, I have no evidence on whether the existing suite would catch a reverted fix. That is the basis for the "no regression test" finding.
- **The PR's 100000-run flake reproduction.** Not repeated. I relied on the packet's description of it.
- **Full repository suite.** Not run. Only the root and `./test` packages were tested.
- **Deep trace of `acBalancerWrapper.updateState`.** I did not trace it fully. The deadlock analysis in item 1 assumes it does not block on the `updateAddrs` caller. Existing tests are consistent with that assumption, but they do not prove it.

## Merge recommendation

**Approve.** The change is correct on every path I traced, and the existing tests pass under the race detector. Items 1–3 are recommended follow-ups. None of them blocks the change, and the PR is already merged.
