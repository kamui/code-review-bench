# Code review: `main...review-head` (grpc/grpc-go#7390)

The change closes the race in the issue, and neither axis found a reason to block it. The five findings are about comments, a commit message and one pre-existing edge case.

## Standards

There are no hard violations in the code. One finding is a minor commit-message breach and two are judgement calls.

### 1. Commit subject names the wrong function

- **Location:** commit `6214c9dd` (not a file line)
- **Severity:** minor documented-standard breach
- **Standard:** `CONTRIBUTING.md`, Guidelines for Pull Requests: "Maintain **clean commit history** and use **meaningful commit messages**."
- **Quote:** `Make callers of resetBackoff() lock the mutex`

**Why it matters:** The commit changes the callers of `resetTransport()`. `resetBackoff` is an unrelated `chan struct{}` field on `addrConn`, so the message misleads anyone using blame or bisect. `main` subjects end in `(#NNNN)`, which suggests squash merging; if so, the message disappears at merge.

**Suggested fix:** Squash on merge using the PR title, which is accurate. Don't rebase mid-review, because the same guideline advises against it.

### 2. Locked mutex is handed to a new goroutine without a comment, and the nearby comment is now incomplete

- **Location:** `clientconn.go:996`, with the affected comment at `clientconn.go:983-984`
- **Severity:** judgement call
- **Basis:** local convention and comment accuracy. No documented standard or baseline smell covers this.

```go
-	ac.mu.Unlock()
-
 	// Since we were connecting/connected, we should start a new connection
 	// attempt.
-	go ac.resetTransport()
+	go ac.resetTransportAndUnlock()
```

**Why it matters:** `updateAddrs` now returns with `ac.mu` still locked, and another goroutine unlocks it. Go allows this, but it is easy to misread. The unchanged comment above ("We have to defer here because GracefulClose => onClose, which requires locking ac.mu") implies the lock is free by the time the deferred `GracefulClose` runs. That used to be true; now `onClose` may block until the new goroutine unlocks. This is not a deadlock today, because the goroutine makes no transport calls while holding `ac.mu` and `acbw.updateState` only schedules work. That safety is undocumented, so a later edit could break it.

**Suggested fix:** Keep the behaviour and add a comment at the `go` statement, for example: "ac.mu is intentionally still held; the new goroutine releases it, so no other connection attempt can start in between. The deferred GracefulClose may block until then." Adjust the comment at line 983 to match.

### 3. Doc comment is imprecise about what the function does and when it unlocks

- **Location:** `clientconn.go:1231-1233`
- **Severity:** judgement call
- **Smell:** closest is possible Mysterious Name, applied to the comment rather than the identifier. The name itself matches the existing `updateResolverStateAndUnlock` (`clientconn.go:728`).

```go
+// resetTransportAndUnlock unconditionally connects the addrConn.
+//
+// ac.mu must be held by the caller, and this function will guarantee it is released.
+func (ac *addrConn) resetTransportAndUnlock() {
```

**Why it matters:** "Unconditionally" is not accurate: the function returns without connecting if `ac.ctx` is cancelled. The likely meaning is that it does not check `ac.state`, which is the caller's job. The comment also doesn't say when the lock is released: that happens after the move to `Connecting` and before dialing, and the function then blocks through dialing and any backoff. A reader could assume the lock is held for the whole attempt.

**Suggested fix:** For example:

```go
// resetTransportAndUnlock starts a connection attempt regardless of ac's
// current state, and blocks until it succeeds or its backoff completes. It is
// a no-op if ac.ctx is done.
//
// ac.mu must be held by the caller. It is released once ac has moved to
// CONNECTING, before dialing, and is not held on return.
```

## Spec

The change does what the issue and PR ask for. No requirement is missing, there is no scope creep, and no new deadlock or missed unlock was found.

### 1. An empty address update leaves the SubConn stuck in CONNECTING (pre-existing)

- **Location:** `clientconn.go:990-996`, together with `clientconn.go:1261` and `tryAllAddrs`
- **Severity:** low; pre-existing, neither introduced nor worsened by this change
- **Category:** (c), adjacent to the spec
- **Spec line:** "Fix race condition that could lead to multiple transports being created in parallel." The spec does not ask for this case to be fixed.
- **Evidence:** With `len(addrs) == 0`, `updateAddrs` sets IDLE and then still starts `resetTransportAndUnlock()`. That sets CONNECTING, and `tryAllAddrs` over an empty list returns nil, which is treated as success. No transport exists and the state stays CONNECTING. A probe showed CONNECTING with 0 live dials 500ms after an empty update, on both head and `main`.

**Why it matters:** Later `connect()` calls are ignored as non-idle, so the SubConn stays stuck until a non-empty `UpdateAddresses` or a shutdown. `pickfirst` shuts the SubConn down on an empty resolver result, so in practice this affects balancers that pass an empty list straight through, such as `interop/orcalb.go:59`.

**Suggested fix:** As a follow-up, in the empty case set IDLE, unlock and return without starting an attempt.

### 2. "Unconditionally connects" is not accurate (introduced)

- **Location:** `clientconn.go:1231`
- **Severity:** nit
- **Category:** (c), documentation only
- **Spec line:** "This change ensures that caller of `resetTransport()` keep holding the mutex instead of releasing it and having `resetTransport()` re-acquire it."
- **Evidence:** The function returns without connecting if `ac.ctx` is already cancelled.

**Why it matters:** The comment misstates the function's contract. It also does not say that the mutex is released before dialing, or that the function blocks through dialing and backoff.

**Suggested fix:** For example: "starts a connection attempt regardless of the current state, unless ac.ctx is done. ac.mu must be held on entry; it is released before dialing."

### Requirements confirmed met

- **Callers hold the mutex into the function.** The only two callers, `connect()` (line 922) and `updateAddrs()` (line 996), both do.
- **The root cause is closed.** The IDLE check and the move to CONNECTING now happen in one critical section, so a second `connect()` sees a non-idle state.
- **The parallel-transport case in the release note is closed.** On `main`, two quick `updateAddrs` calls could start two goroutines that both read the newest `ac.ctx`, so both attempts stayed live. On head, the second update waits until the first goroutine has captured its context, then cancels it.
- **The mutex is released exactly once on every path**, and is not held during dialing or backoff.

### Tests run

Temporary probe tests were overlaid from outside the clone and run against both versions of `clientconn.go`:

| Probe | head | `main` |
|---|---|---|
| 8 concurrent `connect()` calls: iterations with more than 1 dial | 0/1500 | 3/1500 |
| Two back-to-back `updateAddrs`: iterations with more than 1 live dial | 0/1500 | 1497/1500 |
| State after an empty update (Spec finding 1) | CONNECTING | CONNECTING |

Both probe runs exit as FAIL. On head the only failing probe is the empty-update one, which asserts IDLE.

Focused existing tests passed on head with `-race`: `AuthorityRevive`, `AuthorityShare` and `AuthorityIdle` in `xds/internal/xdsclient/tests`, plus a connection-related subset of the root package. `AuthorityRevive` was run once; the PR's claim of 100000 clean runs was not reproduced. The full suite and `vet.sh` were not run.

The diff adds no regression test, and the spec does not ask for one. The back-to-back `updateAddrs` case fails almost every time on `main`, so it would make a cheap one.

## Summary

Standards: 3 findings, worst is the undocumented hand-off of a locked `ac.mu` to a new goroutine (`clientconn.go:996`). Spec: 2 findings, worst is the pre-existing empty-address update that leaves a SubConn stuck in CONNECTING (`clientconn.go:990`).
