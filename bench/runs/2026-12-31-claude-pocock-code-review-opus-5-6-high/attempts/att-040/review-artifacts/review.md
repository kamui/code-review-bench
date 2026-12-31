# Code review: `main...review-head` (grpc/grpc-go#7390)

One file changed: `clientconn.go`, +6/-7. The spec is issue #7365 plus the PR description.

## Standards

There are no hard violations in the code. There is one low-severity documented-standard breach in the commit history, and two judgement calls on comments. `vet.sh` was not run.

### Documented standards

**1. Commit history: commits 6214c9dd and c3a3d1c4 (no file:line). Documented-standard breach, low severity.**
- **Rule:** CONTRIBUTING.md, "Guidelines for Pull Requests": "Maintain **clean commit history** and use **meaningful commit messages**."
- **Evidence:**
  - 6214c9dd is titled "Make callers of resetBackoff() lock the mutex". There is no `resetBackoff()` function on `addrConn`; `ac.resetBackoff` is a channel field. The commit actually renames `resetTransport` to `resetTransportAndUnlock` and moves locking to its callers.
  - The same commit reverts the approach added in c3a3d1c4, an early `updateConnectivityState(Connecting)` in `connect()`. The history therefore contains an abandoned first attempt, and its message doesn't say so.
- **Why it matters:** anyone using `git log` or `git blame` on this race fix is pointed at the wrong symbol.
- **Fix:** squash to one commit, titled like the PR. If the PR is squash-merged with its own title, this has no lasting effect. The same section advises against rebasing in the middle of a review, so fix it at merge time. For the same reason merge commit 76ef33f4 is not flagged.

The other applicable CONTRIBUTING.md rules are met: the PR is small and covers a single concern, the description says what and why and links the issue, and there are no new dependencies or files. The PR adds no tests, but CONTRIBUTING.md only requires that existing tests pass.

### Judgement calls

**2. `clientconn.go:1231-1233`: doc comment is imprecise. Judgement call; not a documented rule or a baseline smell.**
```go
// resetTransportAndUnlock unconditionally connects the addrConn.
//
// ac.mu must be held by the caller, and this function will guarantee it is released.
```
- **Why it matters:**
  - "Unconditionally" is inaccurate. The function returns without connecting if `ac.ctx` is cancelled. The intended meaning seems to be that it doesn't check `ac.state`.
  - The lock contract is the point of this change, but the comment doesn't say when the lock is released. It is released after the move to `Connecting` and before dialing, and that ordering is what closes the race.
- **Suggested wording:**
```go
// resetTransportAndUnlock starts a connection attempt without checking the
// current connectivity state. It is a no-op if ac.ctx is already done.
//
// ac.mu must be held by the caller. It is released before dialing, after the
// state has been set to Connecting.
```

**3. `clientconn.go:994-996`: lock handoff to a goroutine is not explained at the call site. Judgement call; not a documented rule or a baseline smell.**
```go
	// Since we were connecting/connected, we should start a new connection
	// attempt.
	go ac.resetTransportAndUnlock()
```
- **Why it matters:**
  - `updateAddrs` now returns without unlocking `ac.mu`; the new goroutine unlocks it. This is legal in Go, but it is easy to misread as a missing `Unlock`.
  - The comment at lines 983-984 explains that `GracefulClose` is deferred because `onClose` needs `ac.mu`. That used to mean "runs after our `Unlock`". Now the deferred call may briefly wait for the new goroutine to release the lock.
  - No deadlock was found. The goroutine doesn't wait on `updateAddrs` before it unlocks.
- **Fix:** add a line such as "ac.mu is handed off to, and released by, the new goroutine."

### Baseline smells

None found. The `AndUnlock` suffix states the side effect and follows the existing `updateResolverStateAndUnlock` (`clientconn.go:728`).

## Spec

The change faithfully implements issue #7365 and the PR description. There are no findings in any of the three categories.

### (a) Missing or partial requirements

None.

- **"A simple fix it to set the state to connecting while addrConn.connect has the mutex locked."** Met. `connect()` checks for `Idle` and calls `resetTransportAndUnlock()` (`clientconn.go:922`) without releasing `ac.mu`. The state becomes `Connecting` before the first unlock, so a second `connect()` sees `Connecting` and returns.
- **"This change ensures that caller of `resetTransport()` keep holding the mutex…"** Met for both callers, `connect()` (922) and `updateAddrs()` (996). There are no others.
- **Regression test:** the diff adds none. The spec only claims manual verification, so this is an observation, not a gap. The existing `Test/AuthorityRevive` covers the race probabilistically.

### (b) Scope creep

None. The `updateAddrs()` change goes beyond the issue's `connect()` root cause, but the PR description asks for it and it fixes the same kind of race. Previously, two quick `updateAddrs()` calls could each start a goroutine before either read `ac.ctx`, and both would then dial with the newest, uncancelled context.

### (c) Looks implemented but wrong

None. These paths were checked:

| Concern | Result |
|---|---|
| Lock released on every path | Yes, on both the cancelled-context return and the normal path. |
| Deferred `GracefulClose()` in `updateAddrs()` calls `onClose`, which locks `ac.mu` | No deadlock. The new goroutine doesn't need the transport's `t.mu` before it unlocks, so `onClose` only waits briefly. |
| Unlocking from a different goroutine | Legal for `sync.Mutex`. |
| Calls made while holding `ac.mu` | `Backoff`, `minConnectTimeout` and `updateConnectivityState` already ran under the lock before the change. |
| `tearDown()` racing with either caller | It runs either before the state check or after `Connecting` is set. The old gap is closed. |

### Observations outside the spec (not blocking)

**1. Pre-existing: `updateAddrs()` with an empty list ends in `CONNECTING`** (`clientconn.go:990-996`).
- The code sets `Idle` and then starts a connection attempt anyway. That attempt sets `Connecting`, and `tryAllAddrs` over zero addresses returns nil, so nothing moves the state on. Later `connect()` calls are ignored.
- This reproduced identically on `main` and head, so the change neither causes nor worsens it.
- **Fix, if wanted:** unlock and return after setting `Idle`, as a separate change.

**2. Doc wording nit** (`clientconn.go:1231`): "unconditionally connects the addrConn" is slightly inaccurate, because the function returns without connecting if `ac.ctx` is cancelled. "Without checking `ac.state`" would be more precise.

### Tests run

These ran offline on scratch copies; the clone is unchanged.

| Scratch scenario (1000 iterations per race test) | `main` | head | head with `-race` |
|---|---|---|---|
| 8 concurrent `connect()` calls giving more than one parallel dial | 8/1000 | 0/1000 | 0/1000 |
| 4 rapid `updateAddrs()` calls giving more than one live dial | 995/1000 | 0/1000 | 0/1000 |
| State after `updateAddrs(nil)` | CONNECTING | CONNECTING | CONNECTING |

The `connect()` scenario resets the `addrConn` to `Idle` by setting its internal fields directly.

Existing tests, head only, with `-race`:
- `./xds/internal/xdsclient/tests -run Test/AuthorityRevive -count=300`: pass. The PR's 100000-attempt claim was not reproduced at that scale.
- `./test`, filtered to names containing UpdateAddresses, GoAway, SubConn or Idle: pass.

**Summary:** Standards has 3 findings, the worst being the misleading commit message on 6214c9dd (low severity). Spec has 0 findings, plus 2 non-blocking observations outside the spec.
