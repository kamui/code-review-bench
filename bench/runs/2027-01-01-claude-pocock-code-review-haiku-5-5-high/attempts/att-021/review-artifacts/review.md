# Code review: `main...review-head` (grpc/grpc-go#7390, clientconn.go +6/−7)

Fixed point: `main` (merge-base `daab5634`). Head under review: `review-head` (`76ef33f4`). Spec source: originating issue grpc/grpc-go#7365 and the PR #7390 body, both from the review packet. Standards source: `CONTRIBUTING.md` (the only standards document in the repo), plus the Fowler smell baseline.

## Standards

The diff introduces no hard violation of a documented standard. Its one documented-standard finding concerns branch history, not code. No baseline smell clearly applies to the code change.

### 1. Merge commit in branch history
- **Axis:** Standards
- **Severity:** judgement call (low)
- **Location:** commit `76ef33f4` (`git log --merges main..review-head`); not a source line
- **Cited standard:** CONTRIBUTING.md, "Guidelines for Pull Requests", lines 57–61: "Maintain **clean commit history**… Use `rebase -i upstream/master` to curate your commit history and/or to bring in latest changes from master (but avoid rebasing in the middle of a code review)."
- **Quoted hunk:** `76ef33f4 Merge remote-tracking branch 'source/master' into fix_conn_connect_race`
- **Explanation:** The standard names rebasing as the way to bring in upstream changes, and the branch instead carries a merge commit. The same section says to avoid rebasing mid-review, and the "Exceptions" note at line 73 allows departures for a compelling reason. Both readings are plausible, so this is a judgement call, not a breach.
- **Suggested fix:** After review is complete, rebase the branch onto `main` and drop the merge commit. If the reviewer is already approving this history, accept it as is.

### 2. Doc comment overstates the function's behaviour
- **Axis:** Standards
- **Severity:** judgement call (nit)
- **Location:** `clientconn.go:1231` (doc comment of `resetTransportAndUnlock`; function at 1234)
- **Cited standard:** Baseline smell, Mysterious Name (applied to the comment; no repo standard covers doc-comment accuracy).
- **Quoted hunk:**
  ```go
  // resetTransportAndUnlock unconditionally connects the addrConn.
  //
  // ac.mu must be held by the caller, and this function will guarantee it is released.
  ```
- **Explanation:** The function returns without connecting at lines 1235–1238 when `acCtx.Err() != nil`. "Unconditionally" is true only of the addrConn state check, which the callers perform. The comment is not wrong, but it over-claims.
- **Suggested fix:** Reword to something like "connects the addrConn without checking its state; it does nothing if `ac.ctx` is already done." The name itself is honest and should stay. It follows the existing `updateResolverStateAndUnlock` naming in the same file, so it was not flagged as a Mysterious Name.

**Checked and not flagged:** no new files (so no copyright header needed), no new imports or dependencies, and the change is one concern across the branch's commits. Tests and vet were not run; both are tooling-enforced and out of scope. Baseline smells: none found in the hunks (no Duplicated Code, Feature Envy, Data Clumps, Primitive Obsession, Repeated Switches, Shotgun Surgery, Divergent Change, Speculative Generality, Message Chains, Middle Man, or Refused Bequest).

**Out of axis (not verified; for the Correctness reviewer):** In `updateAddrs` (head line 996), `go ac.resetTransportAndUnlock()` now runs while the caller's `defer ac.transport.GracefulClose()` (registered earlier in the same function) is still pending. Before the change, `ac.mu` was released before that defer ran. Now the lock is handed off to the spawned goroutine, so the deferred `GracefulClose` may run while `ac.mu` is still held. Whether this causes an ordering problem depends on whether `GracefulClose` synchronously reaches `onClose`, which the Standards reviewer did not check.

**Standards summary:** 2 findings (0 hard violations, 2 judgement calls). Worst finding: the merge commit `76ef33f4` against CONTRIBUTING.md's clean-history guidance (judgement call, low severity).

## Spec

Core requirement: met. `connect()` (clientconn.go:906–922) now holds `ac.mu` from the Idle check through `updateConnectivityState(Connecting)` (clientconn.go:1261) with no unlock in between, so a second `connect()` sees `Connecting` and returns. Both callers of the renamed function (`connect` at :922 and `updateAddrs` at :996) now hand off a held lock, as the PR asks.

### (a) Requirements missing or partial
None. The release-note claim about orphaned transports is pre-existing logic in `createTransport` (clientconn.go:1394–1400), which the diff does not change and does not need to.

### (b) Behaviour not asked for (scope creep)

**Finding b1 (nit)**: `clientconn.go:1231–1233`
- **Spec line:** No spec line asks for a doc comment. The PR's relevant line is: "This change ensures that caller of `resetTransport()` keep holding the mutex instead of releasing it and having `resetTransport()` re-acquire it."
- **Explanation:** The rename and the new doc comment follow directly from the change, so this is not behavioural scope creep. The comment is inaccurate, though: it says the function "unconditionally connects the addrConn", but lines 1235–1239 return early when `acCtx` is cancelled.
- **Suggested fix:** Reword to something like "connects the addrConn unless its context has already been cancelled."

### (c) Implemented, but looks wrong or fragile

**Finding c1 (nit, no current deadlock)**: `clientconn.go:983–986` and `:996`
- **Spec line:** "This change ensures that caller of `resetTransport()` keep holding the mutex instead of releasing it and having `resetTransport()` re-acquire it."
- **Explanation:** In `updateAddrs`, the mutex is no longer unlocked before the function returns. Ownership passes to the goroutine started at :996. The `defer ac.transport.GracefulClose()` at :986 still runs synchronously before `updateAddrs` returns, while `ac.mu` is still locked. `http2Client.GracefulClose` calls `t.onClose` synchronously (`internal/transport/http2_client.go:1055`), and that `onClose` calls `ac.mu.Lock()` (clientconn.go:1352), so the deferred call blocks until the spawned goroutine unlocks. The reviewer found no deadlock: the goroutine's pre-unlock section (:1241–1262) does not need the old transport's `t.mu`, and `serializer.Schedule` (`internal/grpcsync/callback_serializer.go:64–65`) does not block on the caller. The old `onClose` then sees a cancelled context (`ctx.Err() != nil`, :1357–1358) and returns without changing state. The comment at :983–984 ("We have to defer here because GracefulClose => onClose, which requires locking ac.mu") is now stale: correctness depends on a different goroutine unlocking on every path. The reviewer checked that all paths of `resetTransportAndUnlock` unlock exactly once, so this holds today.
- **Suggested fix:** Detach the old transport under the lock and close it asynchronously, so the deferred call no longer depends on the handoff. For example: `tr := ac.transport; ac.transport = nil;` then `go tr.GracefulClose()` before `go ac.resetTransportAndUnlock()`. Alternatively, keep the current code and rewrite the comment to state the handoff dependency explicitly.

**Notes (not findings):**
- Commit `6214c9dd` is titled "Make callers of resetBackoff() lock the mutex", but its change is the `resetTransport` lock handoff. The title does not match the content; its net effect is already captured in the `main...review-head` diff.
- The PR's "100000 runs" claim was not verified; it needs the flaky test run.
- Tests were not run; the review was read-only.

**Spec summary:** 2 findings (0 in category a, 1 in category b, 1 in category c). Worst: nit. Both are nit-level. The core requirement is met.

## Summary
- **Standards:** 2 findings (0 hard violations, 2 judgement calls). Worst: merge commit `76ef33f4` against CONTRIBUTING.md's clean-history guidance (judgement call, low).
- **Spec:** 2 findings (0 category a, 1 category b, 1 category c). Worst: nit (doc comment at `clientconn.go:1231`; the updateAddrs handoff at `clientconn.go:983` is the other nit).
