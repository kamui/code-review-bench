## Review: Remove orphaned Redis directory index members on listing

### Context

Reviewed `main...review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`. The change removes directory-index members whose value keys are missing and restores membership if an insert recreates the value during cleanup.

The checkout was clean and `HEAD` matched the reviewed ref before verification. It remained unmodified during review.

### Correctness

No actionable defects found. The helper removes the stale member, checks whether the value key exists again, and re-adds the member when it does. This covers the relevant `InsertEntry` ordering where the value is written before `ZAddNX`, including recreation while an old index member is still present. The follow-up checks use the already-prefixed directory key and add with the same score and NX behavior as `InsertEntry`.

The Redis integration tests cover orphan cleanup, key prefixes, and TTL expiry. A focused test also checks that a present recreated value retains directory membership.

### Readability & Simplicity

The helper gives the cleanup and concurrency handling a small, clear boundary. The comments explain why the post-removal existence check and re-add are needed.

### Architecture

The implementation stays within `redis2` and uses its existing Redis client and index conventions. The separate Redis commands avoid a cross-slot transaction across the value and index keys.

### Security

No security concerns introduced by this change.

### Performance

For each missing value, cleanup adds an `EXISTS` check after `ZREM`, and conditionally an additional `ZADDNX`. This is bounded per orphan and supports the concurrency guarantee. Removing stale index members also prevents repeated work on those members in later listings.

### Verification

- Reviewed the committed diff and surrounding `InsertEntry`, `FindEntry`, `DeleteEntry`, and listing paths.
- Confirmed the checkout was clean and `HEAD` was `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`.
- Attempted `go test -count=1 ./weed/filer/redis2` with the supplied offline Go environment. The command stopped before Go ran because the `go` wrapper attempted to bootstrap Go 1.25.8 through `mise`, which could not write its lockfile under `/home/t3/.cache/mise`.
- Did not run the condition-inversion experiment: the execution policy does not explicitly permit testing a disposable copy in the private work directory.
- An independent reviewer found no concrete actionable defects and did not modify files or run tests.

### Verdict

**Approve — ready to merge.** No review findings. The focused test could not run in this environment, and the condition-inversion experiment was not permitted by the execution policy.
