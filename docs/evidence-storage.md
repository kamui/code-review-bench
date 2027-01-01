# Shared benchmark evidence

Keep the evidence needed to inspect a published observation for as long as the repository publishes or relies on that observation. There is no age-based deletion of evidence. Local execution storage has a different lifetime: it can be retired after complete capture, shared publication, cold restoration and investigation closure. A superseded or failed observation still belongs to the record.

## Evidence contract v1

Small records stay in Git. Larger payloads live as immutable, content-addressed assets on this repository's GitHub Releases; their manifests stay in `bench/evidence/manifests/`. A clone discovers every package there, including its canonical repository. Forks use that repository, not their own releases. Historical tracked archives continue to work; the [repository payload migration](research/repository-storage-2026-10-08/README.md) moves their current copies to release storage.

| Category | Preserve |
| --- | --- |
| Inputs | Frozen runs, arms, targets, task packets, actual prompts, source revisions/diffs, exact skill and runner runtime, client versions, model/effort, explicit configuration, execution policy and deviations. Capture source bytes when the pinned revision cannot be retrieved independently. |
| Execution | Original reviews, normalized findings, complete parent/child transcripts, timing/dispatch records, context/isolation/audit receipts and source-tree identity checks. |
| Accounting and lineage | Requests, usage, rates, billing declarations, charges, reservations/resolutions, dispositions, failed predecessors and replacement links. Unknown usage stays unknown. |
| Grading | Inputs, rubrics, references, identity mappings, grader transcripts, verdicts, validation receipts, claims, rulings, mapping versions and supporting probes. |
| Unique artifacts | Diagnostics, reports, scripts, patches and changed/new source that explain the observation. Keep native-artifact indexes, archives and permissions. Classify unindexed scratch explicitly. |
| Integrity | Logical paths, ownership, byte sizes, hashes, original limitations, manifests and publication/restoration/retirement receipts. |

Use `bench-tools file-attempt`, `bench-tools regrade archive-attempt`, `bench-tools native-artifacts` and `bench-tools evidence collect` first. Package their existing archives without recompressing or editing the archive bytes. The outer storage package preserves each inner file's SHA-256. Keep relevant `home` sessions and explicit configuration, including `home/.codex/config.toml`, and unique `clone-work` contents. Exclude credentials and unrelated account state. The packer rejects the known `auth.json` and `.credentials.json` filenames, but selection review must also check custom credential locations and archive contents.

Do not change frozen `attempt.json` paths, hashes or dispositions to migrate storage. Add mappings instead. Historical missing evidence stays missing; a mismatch retains both expected and available hashes. A replacement run cannot supply the original observation's missing evidence.

A record can name its transcript archive by a home-relative or absolute path, which only the originating checkout resolves. `bench/tools/bench-tools evidence collect --run bench/runs/<run>` maps each attempt and probe record of a run in `bench/runs/<run>/transcripts.json`: the record, the archive's repository path, the frozen hash and `verified`. The repository path is the one the record holds, or the one it names under `artifacts/transcripts/` in its originating checkout. When neither the checkout nor release storage has that path and release storage holds exactly one archive with the frozen hash, the collector maps the record to the stored path. A record that names any other path gets `artifacts/transcripts/<run>/`, and the collector copies the archive there. The collector reads the archive from this checkout or from release storage and refuses a missing one or a changed hash. `bench-tools file-attempt` records an archive filed inside the checkout that holds the record by its repository path, so a new record resolves in any checkout. The [2026-10-10 inventory](research/portable-evidence-2026-10-10/README.md) lists the references mapped this way.

When no copy holds a record's archive, `--missing <record>` writes its entry with the frozen hash and status `missing`. Later collections keep that entry until the archive verifies. The collector refuses every other archive it cannot verify, and consumers read `verified` entries only.

`bench/schema/evidence-storage.schema.json` defines the storage manifest. The tool validates it before publication or retrieval, then checks additional constraints: unique paths/identities, safe relative paths, ordinary files, permission bits and package limits. `subjects` names the covered attempts/batches; each package indexes its members and pins release/asset IDs, size and SHA-256. `publication.verified_at` records a successful remote download and restoration, not merely an upload response.

## Claude compaction estimate

On 2026-12-11 the [owner approved an exception](https://github.com/kamui/code-review-bench/issues/576#issuecomment-7635467682)
to the [full reservation rule](../bench/runs/2026-10-10-last-push-claude-ce-opus/deviations/incomplete-usage-cleanup.v1.json).
It applies only to a valid completed Claude review whose only usage gap is context compaction.
The transcripts must identify one session and contain a `compact_boundary`. Every metered request
must have a nonempty ID and a final response. For each model, the session must report
input, cache writes, cache reads and output. Each count must equal or exceed the sum of
the metered requests, and at least one must exceed it.

The filer keeps `metering_status` at `incomplete` and `priced_total_usd` null.
It records `claude-compaction` in `cost_bounds_usd.estimate`. The meter prices each model's metered
requests and token shortfall at the frozen rates. It charges the one-hour rate for the
missing cache writes. The run and queue count the resulting `cost_bounds_usd.high` against their caps.
All other incomplete attempts keep their reservations. Cleanup rules and frozen records stay unchanged.

## Inventory before migration

Run from outside the storage being inspected, with a new output file:

```sh
bench/tools/bench-tools evidence inventory \
  --root "$HOME/.t3/bench-runs" --root "$HOME/.t3/bench-cache" \
  --out /tmp/bench-storage-inventory.json
bench/tools/bench-tools evidence inventory \
  --root /absolute/path/to/a/worktree --out /tmp/worktree-inventory.json
```

Inventory each worktree separately so its index can distinguish tracked copies from development changes. Every non-directory entry is listed, including ignored files, special files and symlinks. Nothing follows symlinks. Classifications are advisory: tracked-identical, local-evidence, reproducibility, rebuildable, development, account-state or unknown. A rebuildable label does not authorize removal. Allocated sizes include repeated copies and hard links; they are not unique evidence sizes or reclaim estimates. The scan is read-only, not an atomic snapshot of a running host. Quiesce a retirement candidate and repeat with `--hash-all` before its closure.

Inspect records for active attempts, unresolved accounting, missing/mismatched exports and ongoing investigations. Save that assessment alongside the inventory. Inventory covers only the supplied roots; enumerate every controlling queue, including ignored `.local` queues in other worktrees. The [initial host census](research/evidence-storage-2026-10-08.md) records rollout gaps.

## Publish a finished run

Publish every benchmark run's raw logs and transcripts before its pull request merges, without asking. Git refuses `stdout.jsonl` and `artifacts/transcripts/`, so until then those files exist only in the checkout that filed them. From that checkout, on the machine that ran the reviews:

```sh
bench/tools/bench-tools evidence publish-run --run bench/runs/<run> --dry-run
bench/tools/bench-tools evidence publish-run --run bench/runs/<run>
```

Repeat `--run` to publish several runs in one release, and name it with `--name`. The command:

1. maps the archives in `transcripts.json`, as `evidence collect` does, when a record is not mapped yet;
2. selects each transcript archive and `stdout.jsonl` that no published manifest holds, and each dependency cache archive the runs used that neither a manifest holds nor `unpublished.json` lists, from `--cache-root` (`~/.t3/bench-cache` by default);
3. refuses an unfinished run, a missing file, an archive whose hash is not the recorded one, a log that does not name its record's session, and any file, caches included, that the [redaction check](#redaction) would change or cannot rewrite. It needs the redaction values file;
4. packs under `.cache/evidence/publish/`, creates the release `evidence-<name>-v<N>` if it is absent, then publishes and verifies as [below](#package-publish-and-verify);
5. writes `bench/evidence/manifests/<name>-v<N>.json` and `bench/evidence/receipts/<name>-v<N>-restoration.json`, and prints the files to commit.

`--dry-run` makes the same checks and uploads and writes nothing. After an interruption, run the command again: it resumes under the same release. A record filed after a publication goes out alone under the next version. Git keeps no hash of a `stdout.jsonl`, so the command can tell another session's log from the right one, but not a shortened one.

`bench-tools evidence check-runs` fails for a finished run that has a transcript archive or `stdout.jsonl` in no published manifest. CI runs it as `bun run verify:runs`. It reads tracked records only: the archive hash in `transcripts.json`, else in `attempt.json`, and the log's path. Each record of a skill arm needs a log. A `claude-builtin` or `review-code` record needs one when it has a `stderr.txt`, since a `file-attempt` that files that arm's log files both. Runs pinned to a `bench-tools` from before 2026-12-24 have neither, and their logs stay in the attempt workspaces. A `codex` record needs none, since its `stdout.txt` is in Git.

A run is finished when every cell in its manifest's `planned_cells` has a valid review, when it has a `transcripts.json`, or when `bench/scoreboard.current.json` cites it. Any other run is open, such as one that is frozen or partly filed. An open run can be committed, and the check only names it. The records cannot show that an open run has stopped for good, so close such a run with `evidence collect --run`, then publish it. When you resume a closed run, publish what it has filed before each merge.

`runs` in `bench/evidence/unpublished.json` lists the exceptions. Each names the run, a reason, and in `records` how many of its records lack published evidence. The check fails when that number is no longer right, so remove the entry when you publish the run. `publish-run` refuses a listed run. To withhold only some of a run's files, publish the rest [by hand](#package-publish-and-verify), then list the run with the number of records that lack evidence.

### Standing authorization

The owner on 2026-12-24, about publishing the raw logs and transcripts of the [#640](https://github.com/kamui/code-review-bench/issues/640) runs:

> Also, can we codify this into the benchmarking process going forward? This is something that should be enforced and done automatically without requiring a me to remember to ask for it or to store the worktree evidence.

This authorizes `publish-run` for each benchmark run, with no further request:

- **Destination and visibility:** public GitHub releases of `kamui/code-review-bench`.
- **Contents:** reviewer logs, reviewer transcripts and rebuilt dependency caches.
- **Condition:** the redaction check passes.

Grading material, whole workspaces, any other destination and anything the redaction check cannot clear still need their own approval, recorded as [below](#package-publish-and-verify).

An issue that rules out a transcript release still wins for its run. List that run in `unpublished.json` with the issue as the reason. Do not put a transcript release under "Out of scope" in a benchmark issue by default; do so only when the owner wants that run kept private.

### Remove the checkout

Once the manifest, the receipt, `transcripts.json` and the run's records are on `main` and `check-runs` passes there, the checkout is not needed for the reviewer logs and transcripts: `evidence fetch --manifest` restores them. Remove it when it also holds no unpushed commit, no uncommitted work, and no other evidence in untracked or ignored files, such as a `.local` queue or grading archives.

This does not cover the attempt workspaces under `~/.t3/bench-runs`. `prune-workspace` removes their rebuildable parts, and removing a whole one still requires [retirement](#retire-a-closed-workspace).

## Package, publish and verify

`evidence publish-run` does these steps for a finished run. Follow them by hand for other evidence.

The pre-commit hook and CI reject new `stdout.jsonl` files under `bench/runs/`, `evidence.tar.gz` under `bench/regrading/`, files in `docs/research/**/upstream/` and files in `bench/runs/**/ce-review-artifacts/**/scratch*/`. Unstage these files and publish the local copies with `evidence publish-run`, or in an `evidence pack` selection when they are not a run's logs. Keep attempt records, reviews and archive indexes in Git.

While a migration awaits approval, copy the packer's manifest to `bench/evidence/pending/` with each package's `publication` set to `null`. Keep the assets outside Git. Run `bench/tools/bench-tools evidence check-package DIRECTORY` on the original package directory to check local restoration. Fetch reads published manifests in `bench/evidence/manifests/` and skips the pending directory. Keep every source file tracked until `evidence verify` restores it from the release and writes a receipt.

The [standing authorization](#standing-authorization) covers a run's logs, transcripts and caches. Before publishing anything else, write four facts in the batch's record: the exact destination (repository and release tag, or site), its visibility, the categories of the table above that the selection covers, and the owner's authorization with its date. An earlier authorization still applies when it names the same destination, visibility and categories. Sending evidence to an external service and publishing it on public GitHub are separate scopes, and authorization for one does not cover the other.

Create a selection outside frozen runs. `source` is a local regular file; `path` is the portable destination under `bench/`, `artifacts/` or `docs/`. Select evidence by subject rather than uploading an entire home or worktree.

```json
{
  "repository": "kamui/code-review-bench",
  "tag": "evidence-example-v1",
  "subjects": ["example/att-001"],
  "files": [
    {
      "source": "/absolute/export/att-001.tar.gz",
      "path": "artifacts/transcripts/example/att-001.tar.gz",
      "kind": "evidence"
    }
  ]
}
```

```sh
bench/tools/bench-tools evidence pack \
  --selection /tmp/selection.json --out /tmp/evidence-package-v1
# Create a published evidence release once, before uploading to it.
gh release create evidence-example-v1 --repo kamui/code-review-bench \
  --title 'Benchmark evidence example v1' --notes 'Immutable benchmark evidence payloads.'
bench/tools/bench-tools evidence publish \
  --manifest /tmp/evidence-package-v1/manifest.json --out bench/evidence/manifests/example-v1.json
bench/tools/bench-tools evidence verify \
  --manifest bench/evidence/manifests/example-v1.json \
  --receipt bench/evidence/receipts/example-v1-restoration.json
```

`publish` uploads without clobbering. It downloads each asset into an empty temporary directory, verifies its identity/hash and restores all indexed members before writing the published manifest. A retry verifies existing bytes instead of replacing them. An ambiguous upload triggers a read of the release, not another blind upload. A failed run may leave an uploaded asset, but never a successful publication receipt for unverified bytes. `pack` and `publish` write each package and manifest to a synced temporary file and link it to its name without replacing one, so an interrupted run leaves only whole packages and no manifest.

Packages default to at most 1 GiB of uncompressed member bytes. `pack --part-bytes N` can raise that limit below 2 GiB; the compressed asset must also remain below 2 GiB. A single input larger than the selected part size is refused, not silently split or rewritten. Such inputs need an explicit versioned export/chunking design before migration. GitHub permits at most 1,000 assets per release; use another versioned release when full. See [GitHub release limits](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases#storage-and-bandwidth-quotas).

Commit and push the manifest, restoration receipt, mappings and small records. Only then can local retirement be considered. Publication does not settle accounting, close an investigation or establish scientific completeness: the maintainer must review the evidence contract for each subject.

## Retrieve from another checkout

Install GitHub CLI and rustup, authenticate `gh`, then [install the Rust runtime](python-migration/runtime.md#install). Development, build and verification commands fetch their own inputs. To prepare a checkout for offline work, run the commands you need while connected.

| Command | What it restores |
| --- | --- |
| `bun run evidence:fetch:explorer` | `--scope explorer` restores files pinned by current grading and verified transcripts for selected attempts. The export checks current grading first, so it needs the upstream snapshots those records pin. |
| `bun run evidence:fetch` | `--scope verify` restores current grading pins, import manifest inputs and calibration evidence from impact cards and candidate dossiers, including preserved copies. The verification scripts and `test:bench` use this scope. |
| `bun run evidence:fetch:all` | `--all` restores the entire repository payload manifest, including stdout logs and historical grading archives. |
| `bench/tools/bench-tools evidence fetch --scope replay` | Restores grading archives under `bench/regrading/` for replay tests. |

A scope searches all published manifests unless you supply `--manifest`. Use `--all` or `--scope all` without a manifest only if you need every published package. With a single manifest, omit the scope to restore everything in it or repeat `--path` to select files.

```sh
(cd rust/bench-tools && rustup show && cargo fetch --locked)
bench/tools/bench-tools runtime install --select
bench/tools/bench-tools evidence fetch \
  --manifest bench/evidence/manifests/example-v1.json \
  --path artifacts/transcripts/example/att-001.tar.gz
bench/tools/bench-tools import-benchmark --check
bench/tools/bench-tools export-explorer
```

By default, worktrees share `$HOME/.cache/code-review-bench/evidence`. Set `BENCH_EVIDENCE_CACHE` to an absolute directory to use another cache, or to `local` for the checkout's `.cache/evidence`. The tool also uses the local cache when `HOME` is unset. A lock prevents two worktrees from downloading the same asset at once. The tool checks every member of a downloaded package and writes only the files you requested. Worktrees share only the downloaded archives. Fetch checks the archive hash before reuse and replaces a corrupt shared archive only after verifying a fresh download. It restores each requested file from a private temporary file in the checkout, so editing it cannot change the cache or another checkout.

The tool verifies archive and member hashes, rejects unsafe members/symlinks, restores permissions and materializes the original layout. Each file is synced before it is linked into place, so an interrupted fetch leaves either no file or a complete one. Changed files are never overwritten: before restoring anything, the fetch lists every requested file that differs from the manifest, with its expected and found size, hash and mode, and prints the commands that move each one aside under `.cache/evidence/moved-aside/<found sha256>/`. `--offline` uses already verified local files/cache; a missing or corrupt item fails with a reason. `bench-tools evidence resolve [--sha256 HASH] [--offline] PATH` restores one logical path, refusing a path no manifest names or one whose frozen hash differs. `verify` always reads the remote assets into empty temporary directories, independently of this cache. Missing/deleted/replaced assets fail identity/hash checks.

The collector, import verifier, explorer evidence exporter and review cleanup resolver fetch missing mapped files through these manifests, which needs an authenticated `gh`. Pages fetches the explorer and verification scopes with a token. The last-push export repeats those checks in its isolated grading directory with access to the same public release assets. Explorer publishes its existing evidence links after materialization. For native artifacts, fetch the indexed archive first, then use `bench-tools native-artifacts verify` and `restore` as usual. Grading archives retain their existing `evidence.json` hashes. The cold-consumer test exercises successful, failed/replacement and grading fixtures after removing their originating storage, including executable native scratch restoration.

After a verified migration, remove large tracked payloads through an ordinary reviewed commit and add precise ignore entries for their materialized paths. Keep their mappings/manifests. This reduces future checkout size, not old Git history; no history rewrite or LFS migration is part of this workflow. The repository payload migration follows this procedure for the current archives, run stdout logs and upstream research snapshots.

`evidence fetch --prune-cache` removes downloaded archives for the selected packages after successful restoration. Use `bench/tools/bench-tools evidence cache-prune --manifest MANIFEST` to remove verified downloads separately, as Pages does after checking packages. Both commands leave restored files in place. Without the archive, a missing file needs another download. Keep a separate backup of published packages for disaster recovery.

## Frozen definition commits

Packet selection reads a run's manifest at its `freeze_commit`, so that commit must stay retrievable from a ref the canonical repository keeps: a branch, a tag or a pull request head. A squash merge leaves the commit off `main`. GitHub then keeps it under `refs/pull/<number>/head` after the branch is deleted, and a default clone does not fetch that ref:

```sh
git fetch origin pull/<number>/head
```

A shallow clone lacks the commit even when a fetched ref keeps it. `bench-tools fetch-freeze-commits` fetches by hash the freeze commit of every run that pins re-cut packets, and the Pages workflow runs it before the jobs that read a selection.

One retained ref is enough, so a commit that a merge commit or a pull request head keeps needs no tag. Keep the head branch until [`freeze_commits.py`](research/portable-evidence-2026-10-10/freeze_commits.py) lists another ref for the commit. A pre-rewrite commit that must not return to the forge is kept in a [recovery bundle](research/repository-storage-2026-10-08/README.md) instead. The [saved record](research/portable-evidence-2026-10-10/freeze-commits.v1.json) names the forge ref or bundle ref that keeps each run's freeze commit.

## Dependency archives

Treat original dependency archives as `kind: "reproducibility"`, one shared content identity per original archive. Restore them under, for example, `artifacts/reproducibility/archives/`, retaining the filenames and hashes that the preparation receipts pin. Pass `artifacts/reproducibility` as the existing `--cache-root` where applicable. Confirm the target's required layout before deleting the old cache; restored dependencies do not supply missing source mirrors.

A rebuilt archive is not automatically equivalent to the original. Use the [versioned cache-replacement protocol](grading-readiness.md) when an original cannot be preserved. Do not change frozen receipts or promise that cache deletion costs only download time.

Publish a large input before anything pins its hash. A `target.json` cache archive, a `sha256` in a cache-replacement manifest and a `dependency_supplement` in `bench/policies/grading-commands.v*.json` each pin one, and a hash that exists on one host is lost with it. `bench-tools evidence pinned` compares every such hash with the members of `bench/evidence/manifests/*.json` and exits 1 for each one that no manifest holds. `bench/evidence/unpublished.json`, which `bench/schema/evidence-unpublished.schema.json` defines, lists the known exceptions, each with its pinning file, hash and reason. The command also fails on an exception whose hash is now published or no longer pinned there, so remove the entry when you publish. CI runs it as `bun run verify:pinned`.

Git mirrors go the same way as one `git bundle` per target, published as `artifacts/reproducibility/mirrors/<id>.bundle` with its `<id>.json` receipt. Do not publish credentials, account state or client binaries.

Restore a target's archive and mirror into a cache root with the manifests of a checkout:

```sh
bench/tools/bench-tools provision fetch --target bench/targets/<id> \
  [--cache-replacements <manifest>] --cache-root /absolute/cache-root
```

It chooses the archive hash `provision prepare` would, with the replacement manifest applied, and takes the manifest member with that hash: `artifacts/reproducibility/archives/<id>.<sha256>.tar.gz`, else `<id>.tar.gz`. The verified file is hard-linked, or copied across filesystems, to `<cache-root>/archives/<id>.<sha256>.tar.gz`. When a manifest holds `<id>.bundle`, the command clones it with `git clone --mirror` to `<cache-root>/mirrors/<id>.git`, removes the `origin` remote and copies the receipt to `<cache-root>/mirrors/<id>.json`; a target with no published bundle keeps whatever mirror the cache root has. A file that already differs is reported and left in place. `prepare`, `grade prepare` and preflight do not call it yet, so run it first.

The [completion inventory](research/evidence-completion-2026-10-08/README.md) records the 15 existing versioned replacements, their frozen target hashes and build-receipt manifests. Its publication status and restoration receipts distinguish prepared packages from shared assets.

## Retire a closed workspace

`bench-tools prune-workspace` keeps its existing valid-only rule and removes only verified unchanged clones/caches. Prefer it before inventory/capture. The separate `bench-tools retire-workspace` can retire an entire closed workspace, including a failed attempt, under a stricter capture contract. It never treats archive presence as investigation closure.

Schedule an exclusive operator maintenance window: stop dispatchers, graders, editors and other writers that can access the candidate. The tool checks same-user processes through Linux `/proc`, serializes retirement operations, and repeats snapshot/activity checks after remote verification and immediately before removal. These checks do not lock out a new unrelated writer. The maintenance window is a required operational precondition, not a claim that process scans eliminate races. Retirement currently refuses hosts without `/proc`; packaging and retrieval also work on macOS.

For each candidate:

1. Export and review all required evidence. Preserve failed diagnostics, disposition, usage and replacement lineage, with a saved investigation closure. Re-run its full inventory with `--hash-all`, saving the single root record from the output's `roots` array under `bench/evidence/inventories/`.
2. Capture **every remaining regular file** under a unique prefix such as `artifacts/workspaces/<id>/`, preserving bytes/modes. The only exclusions are exact known credential locations (`home/.codex/auth.json`, `home/.claude/.credentials.json`, `home/.pi/agent/auth.json`) and, for linked worktrees, tracked-identical files plus their `.git` pointer. Symlinks/special files block retirement. Rebuildable files still present must be captured too; this conservative operation does not add a blanket cache-deletion rule for failed attempts.
3. For unknown files, record a hash-pinned classification as evidence/reproducibility with a reason. Unclassified files block retirement. Modified development trees remain protected even if their bytes were captured.
4. Publish and cold-verify the manifest. Save a closure plan conforming to `bench/schema/evidence-retirement.schema.json`. Its evidence references must name small Git-published records establishing inputs, execution, accounting, diagnostics, disposition and lineage; grading also requires the grading category. Each category needs at least one `{ "path": "bench/...", "sha256": "..." }` reference. Large payloads are reached through those records/manifests.
5. Commit and push the plan, full inventory, manifest, restoration receipt and closure evidence. Run from a different checkout against that exact shared commit and branch.

Plan fields:

| Field | Meaning |
| --- | --- |
| `schema_version`, `kind` | `1`; `review`, `grading` or `worktree` |
| `workspace` | Canonical absolute candidate path on the originating host, without aliases or `..` |
| `manifest`, `inventory`, `restoration_receipt` | Repository-relative published records |
| `capture_prefix` | Logical member prefix for the workspace's captured files |
| `investigation`, `closure_reason`, `closed_by` | `closed`, the saved reason and responsible maintainer |
| `maintenance_window` | `true`, only while exclusive maintenance actually holds |
| `accounting_roots` | Nonempty list of every controlling queue root on this host |
| `evidence` | Required category-to-reference arrays described above |
| `classifications` | Optional map from unknown relative path to `{class, reason, sha256}` |

```sh
bench/tools/bench-tools retire-workspace --plan bench/evidence/retirements/example-v1.json \
  --shared-commit <pushed-sha> --shared-branch <branch> --receipt /tmp/example-dry-run.json
bench/tools/bench-tools retire-workspace --plan bench/evidence/retirements/example-v1.json \
  --shared-commit <pushed-sha> --shared-branch <branch> --receipt /tmp/example-removal.json --apply
```

Retirement independently checks remote Git identities/reachability and downloads/restores the release payloads again. It refuses missing diagnostics/categories, changed or uncaptured files, open investigations, active processes, unpublished records, unpushed worktree commits and uncommitted work. Ignored worktree files must be captured. It supports linked worktrees, never the current checkout or the primary clone holding shared Git metadata.

Any controlling reservation that references the workspace blocks removal. This includes priced attempts: `regrade.ledger` still rereads their local dispatch receipts, and removing one would lose the settled charge and reopen its reservation. Resolved zero-charge proofs may also depend on the workspace's existence. The check includes reservation and resolution files, dispatch receipts, workspace/home state and absolute evidence references in zero-charge proofs, including symlink targets. A relative proof reference is refused because its meaning depends on the original controller checkout, which a different checkout cannot infer safely. These workspaces remain until a separate portable accounting change removes and verifies those dependencies. Archiving a receipt or proof JSON alone is insufficient.

Dry runs write a receipt without deleting files. Apply writes a removal-started receipt first and a separate `.completed.json` receipt after success, including verified packages, inventoried allocated bytes, free space before/after and their measured delta. Other activity and hard links can affect that delta; it is not a guaranteed physical-host reclaim measure. A failed removal retains its started receipt and remaining files for inspection. Refusals print their blocking reason; save that output with the migration records and leave the candidate in place. Use a new receipt path for each invocation, then commit the resulting receipts.

## Retention and recovery ownership

Repository maintainers own the release assets and recovery copies. Do not expire or delete assets while a published observation references them. Periodically run `verify` and retain a second copy of the exact packages outside the execution machine. GitHub IDs and hashes detect loss/replacement; they cannot recover deleted bytes.

If an asset is lost, recover its exact bytes from the retained copy, publish under a new versioned release/manifest and record the incident and replacement mapping. Keep the old manifest and failure history. If no copy exists, report evidence unavailable; do not substitute a rerun. No automatic retention job, release deletion, production migration or host retirement is performed by this tooling change. Those are reviewable rollout operations, with a successful review, failed/replacement pair and grading batch verified from a real fresh checkout before bulk migration.

The original local capture, pilot and Git fallback packages have exact copies in the separate `evidence-recovery-2026-10-08-v1` release. The small [recovery index](../bench/evidence/recovery/2026-10-08-v1.json) pins their new asset identities and reuses the original manifests, including every member hash and permission. To recover one source package set, use:

```sh
bench/tools/bench-tools evidence recover --source local-capture-2026-10-08-v1
```

Use `--path <logical-member>` for selective retrieval and `--offline` for a verified local cache. The other source names are `local-pilot-2026-10-08-v1` and `local-git-fallbacks-2026-10-08-v1`. This recovery release shares the repository and GitHub account with the originals. It covers individual asset or release loss; an independently administered copy is still needed to cover repository, account or provider loss. The [recovery exercise](research/evidence-completion-2026-10-08/recovery-verification.json) downloaded and checked every member while deliberately refusing the original releases.

The [2026-10-08 local publication](research/evidence-migration-2026-10-08/README.md) records the first production release, original-path restoration, cold-consumer checks and remaining migration blockers.

## Redaction

Claude Code records the signed-in account's email address and organization id in every session, and Codex records its account ids and plan type. Transcripts and saved client configuration also name the machine that ran a review. `bench-tools` replaces these when it writes evidence, so the first hash any record pins is of clean bytes, and its checks refuse evidence that still holds one.

### Rules

Three groups of rules apply.

The field rules need no private value and always apply:

| Field | Replacement |
| --- | --- |
| The value of `organizationUuid` (36 hex digits and dashes) | `[redacted-organization]` |
| The address in the sentence Claude Code writes, `The user's email address is` and the address | `[redacted-email]` |
| The values of the Codex `creator_user_id` and `creator_account_id` fields | `[redacted-account]` |
| The value of the Codex `plan_type` field | `[redacted-plan]` |

They match plain JSON and JSON nested inside JSON strings, where each quote is escaped by any number of backslashes. A value that is already a placeholder is left alone, so a second pass changes nothing.

The address rule also covers two lines of the Antigravity log, `applyAuthResult: email=` and `OAuth: authenticated successfully as `, each followed by the address. Before the `@`, an address may hold ASCII letters and digits, any of ``.!#$%&'*+-/=?^_`{|}~`` and any non-ASCII character. Each may also be written as its `\u` escape, as in a JSON string, such as `\u0027` for an apostrophe. A quoted name, as in `"first last"@example.com`, does not match; list such an address in the values file.

The structure rules need no private value either. They match only plain JSON strings (newlines escaped once) and text, and leave a value that is already a placeholder alone:

| Where | Replacement |
| --- | --- |
| The owner's personal agent instructions, from their heading and first sentence to the end of the string, the closing `</system-reminder>` or `</INSTRUCTIONS>`, or the project-doc divider | `[redacted-instructions]` |
| The list a Codex session gives under `### Available skills`, to the next heading, the closing `</skills_instructions>` or the end of the string | `[redacted-skill-list]` |
| The account in `/mnt/<drive>/Users/<account>`, and the skill folder name under that account's `iCloudDrive/<machine>/.agents/skills/` | `[redacted-user]`, `[redacted-skill]` |
| The skill folder name under `/.t3/agents/.agents_skills/` and `/.t3/agents/.codex/skills/` (a name that starts with a dot, such as Codex's own `.system`, stays) | `[redacted-skill]` |

The literal rules come from a private values file outside the repository: `BENCH_REDACTION_VALUES` when it is set, else `~/.config/code-review-bench/redaction.json`. Its shape:

```json
{
  "schema_version": 1,
  "email": ["<address>"],
  "organization": ["<organization id>"],
  "account": ["<account id>"],
  "hosts": {"<machine name>": "host-01"}
}
```

Every key except `schema_version` is optional. Each listed address, organization id and account id becomes its placeholder wherever it occurs, and each machine name becomes its stand-in wherever it occurs. A value matches in any ASCII letter case, and with any ASCII character written as its `\u00` escape, as in a JSON string. Each byte that is not a letter or digit may also be written after any number of backslashes, as in a regular expression or an escaped string, or percent-encoded, as in a URL. So `person@example\.com`, `person%40example.com` and `Person@Example.com` all match `person@example.com`, and the whole form is replaced, backslashes included. The tool refuses a file with an unknown key, a value shorter than 4 bytes, a stand-in whose length differs from its machine name, or a value that occurs inside a placeholder or stand-in. Plan names are not listed: they are common words, and the field rule already replaces the plan type wherever Codex records it. A missing file is not an error; only the field rules apply. Messages never quote a value. Keep the file out of every repository, and never write its values or the machine names in a commit, pull request, issue or document.

### Formats

- Text, JSON and anything else not listed below: each match is replaced.
- SQLite databases and write-ahead logs: never rewritten. A file that would change is reported as one the tool cannot redact. Without SQLite the tool cannot keep a database valid: an index, a constraint or a full-text index may hold a value in another form, a write-ahead log beside the database may hold pages that index it, and each log frame's checksum covers the frames before it. Redact such a database with SQLite itself, then check it again.
- gzip: the stream is decompressed, redacted and compressed again only when its content changed.
- tar: each regular member is redacted, and the archive is rebuilt only when a member changed, keeping every name, mode and order.
- zip: never rewritten. A member that would change is reported as one the tool cannot redact.
- xz: not opened. The tool has no xz reader, so an identifier inside an xz stream is neither replaced nor found.

The rules find only the fields above and the values the file lists. An identifier written in another form, or a value nobody listed, passes.

### At write time

- `file-attempt` and `evidence archive-transcripts` pack each transcript as redaction leaves it. The archive's member list and its restoration check compare with that form, and the transcripts in the attempt directory are not changed, so an archive written this way differs from the live files only in the replaced values. An existing archive whose members match the transcripts as they are, written before this change, is accepted as before.
- `file-attempt` files redacted copies of the attempt's records, logs, `stdout.jsonl`, `codex-config.toml` and native payload, and `native_payload.sha256` in `attempt.json` is the hash of the filed copy. When anything was replaced, `attempt.json` says so in `notes`. When an archived transcript or a filed copy holds an identifier the tool cannot rewrite, a note says how many transcripts and which copies; the command still succeeds, and the hooks and `evidence publish` refuse such a file.
- `regrade archive-attempt` packs each member as redaction leaves it, and `evidence.json` lists the hash of that member. When a member changed, or holds an identifier the tool cannot rewrite, `evidence.json` has a `redaction` entry.
- `evidence pack` refuses an `evidence` input that redaction would change or cannot rewrite, and `evidence publish` refuses a package with such an `evidence` member before it uploads anything. `reproducibility` inputs, such as dependency caches and toolchains, are not read. To capture a workspace for retirement, redact it first, then take its inventory.

When nothing matches, every output is byte for byte what it was before redaction existed.

### Commands

```sh
bench/tools/bench-tools redaction check PATH...           # files or directories
bench/tools/bench-tools redaction check --staged          # the staged content in the index
bench/tools/bench-tools redaction check --message FILE    # a commit message
bench/tools/bench-tools redaction check --changed BASE    # files that differ from the merge base with BASE
bench/tools/bench-tools redaction apply PATH...           # rewrite in place, printing each path changed
bench/tools/bench-tools redaction repin PATH --receipt RULING  # redact an evidence file a claim or decision pins
```

`check` exits 0 when nothing would change, 1 listing each file, or `file!member` inside an archive, that would change or cannot be redacted, and 2 on an error. `--require-values` makes it fail when the values file is absent. Fix a `would change` line with `redaction apply` before any record pins the file's hash. A `cannot redact` line names a file the tool does not rewrite, such as a SQLite database or a zip member: redact it by other means or leave it out, and do not commit or publish it.

The committed hooks in `.githooks/` run `check --staged --require-values` before each commit and `check --message --require-values` on each commit message. When a commit adds an entry to `bench/grading/current/redacted-evidence.json`, `check --staged` also runs the [exact re-check](#re-checks) on it. `bun install` installs the hooks through the `hooks:install` script, which sets `core.hooksPath`.

The hooks do not use the runtime store. The launcher runs only the runtime selected for the crate at `HEAD`, so a hook that went through it would need a new selection after every Rust change. `bun run hooks:tool` builds the check once and keeps it under `~/.cache/code-review-bench/redaction-check/`, named by the Git blob of `rust/bench-tools/src/redaction.rs` at `HEAD`. Every checkout on the machine with the same rules shares that build, and a change to the rules asks for a new one. A hook refuses the commit when the check cannot run: when that build is absent, or when the values file is missing.

CI runs `check --changed` on every pull request and push with the field rules only, since it holds no values.

### Redact a pinned evidence file

Use `redaction apply` on a file nothing pins yet. A claim's `evidence[].source` and an eligibility decision's `evidence[]` name an evidence file by its hash, and that hash is part of the input fingerprint of each batch the claim or decision applies to. Changing such a pin by hand makes those grades stale. When no grader read the file, only its hash string entered the fingerprint. For such a file, use `repin` with the owner's saved approval:

```sh
bench/tools/bench-tools redaction repin PATH --receipt bench/grading/rulings/<approval>.md
```

The owner's ruling approves the exact bytes. It must hold one line that names the file's path, its current SHA-256 and the SHA-256 of its redacted bytes, as separate words, each optionally in backticks. `repin` prints that line when the ruling lacks it:

```text
Redaction approved for `<path>` from sha256 `<before.sha256>` to sha256 `<after.sha256>`
```

So the use takes two steps. Run `repin`; it computes the redacted bytes, refuses, writes nothing, and prints the line, which names only the path and two hashes. Add the line to the owner's saved ruling, then run `repin` again. A ruling may hold several such lines, for several entries or several redactions of one file, and history lines as well; a history line names the blob instead of the redacted hash, so one line cannot serve as the other. An entry pins its ruling by hash, though, so a ruling an entry already pins cannot change; save the line for a later redaction in a new ruling.

`repin` needs the values file. It refuses the file unless:

- its bytes are the ones committed at `HEAD`, so its earlier bytes stay in the history;
- the current record passes the load checks below;
- the receipt is a file under `bench/grading/rulings/`, and holds the approval line for this redaction;
- the rules change it, and can rewrite it;
- the re-check without values, below, accepts the redacted bytes;
- no saved assessment receipt lists it, at any hash, as a source of the evidence prepared for its batch's grader;
- every tracked JSON file that pins it at its current hash pins it only as a claim's `evidence[].source` in `bench/grading/current/claims.json` or an eligibility decision's `evidence[]` in `bench/grading/current/adjudications.json`, and at least one does;
- each of those claim and decision pins names its current hash.

The scan reads every tracked JSON file in the working tree, found with `git grep` and `git ls-files`, including records under `docs/research/` and tracked evidence extract manifests such as `bench/claims/evidence-extracts.v1.json`. It recognises two shapes of pin. The file's path counts as written from the repository's top or, in a JSON file in a directory above the file, from that directory.

- An object with a string member equal to the path and a string member equal to the file's current SHA-256, under any keys. This covers `{path, sha256}` pins, the import manifest's and the evidence manifests' file and member entries, extract manifest sources, and `expected_sha256` and similar fields.
- A member whose key is the path and whose value is the current SHA-256, as in the `artifact-hashes.json` maps under `docs/research/`.

A pin of an earlier hash of the file does not block it: that record names bytes the file no longer holds. The scan does not recognise a hash in a nested object beside the path, a path escaped in the JSON text, a manifest that is not JSON, or a file that is not tracked, such as a receipt that exists only inside an evidence archive or an extract manifest passed to `--claim-evidence` from outside the repository.

It checks and builds everything in memory, then writes the redacted file, the record and the documents with the new hash, in that order. The documents differ only in those hash strings. It prints what it replaced, each document it changed and the record, never a value. Run `current-grading check`, then commit the file, the record and the documents together. If `repin` is interrupted, the file already differs from `HEAD`: `current-grading check` reports `source hash changed`, and the next `repin` refuses the file. Restore the file and `bench/grading/current/` from `HEAD`, then run `repin` again.

The path covers evidence files of claims and decisions that no grader read. A batch prepared with `--claim-evidence` gives its grader text extracted from the evidence files of its claims, and its assessment receipt lists those files under `claim_snapshot.evidence.packets[].sources`; such a file is refused. A review, an attempt record, an assessment receipt, `grades.json`, an audit record, an imported or frozen file, and any file pinned another way are refused too: those bytes are what a grader, an audit or a frozen run read. A file that is not pinned is refused; use `redaction apply`. An extract manifest that is not tracked and pins the earlier bytes refuses the next `--claim-evidence` grading until it pins the redacted file.

`bench/grading/current/redacted-evidence.json` ([schema](../bench/schema/current-redacted-evidence.schema.json)) has one entry for each redaction:

| Field | Holds |
| --- | --- |
| `path` | The evidence file, relative to the repository |
| `before` | `sha256` of the bytes the pins named, and `blob`, the Git object id of those bytes |
| `after` | `sha256` of the redacted bytes |
| `placeholders` | Each placeholder or machine stand-in that now stands where a value stood, and how many values it replaced |
| `receipt` | A pin of the owner's ruling under `bench/grading/rulings/` that holds the approval line for this entry's `path`, `before.sha256` and `after.sha256` |
| `history` | Optional: a pin of the owner's receipt for a history rewrite that removed the `before` blob; see below |

A missing record means no entries. With an entry, a batch's input fingerprint hashes a claim evidence source or an eligibility decision evidence pin that names the file at a redacted hash with the `before` hash of the file's first entry. The pins in the documents still name the redacted bytes, and `current-grading check` verifies them. Nothing else is substituted: a review pin, an attempt record, a family's evidence and the validation policy keep their hashes. A file redacted twice has two entries, and the second starts from the first one's `after`.

`blob` lets a check read the earlier bytes without knowing a commit. A squash merge keeps only the last state of a branch, so commit the file on the main branch before you redact it.

Every load of the current record checks the record's shape, its receipt and history pins, that each receipt holds the approval line for its entry, that each `history` pin qualifies (see below), that each file exists and hashes to the `after` of its last entry, that no two entries of a file share an `after`, and that each later entry of a file starts from the `after` before it.

An entry stays as long as its file. To correct or delete a recorded file on purpose, remove the file's entries from the record and grade the affected batches again: without the entries, their fingerprints no longer match.

#### Re-checks

Two checks confirm that an entry replaced values and nothing else.

`current-grading check`, and so CI's `verify:current`, needs no values. For each entry, it reads the `before` blob from the object store and confirms its hash. Then it splits the redacted bytes at every placeholder and at every stand-in the entry records. The literal pieces must occur in the earlier bytes in the same order, from the first byte to the last. Each gap between them in the earlier bytes must be the same placeholder or a value its rule can replace:

| Placeholder | Gap in the earlier bytes |
| --- | --- |
| `[redacted-email]` | An address the field rule matches: 1 to 128 bytes of ASCII letters, digits, ``.!#$%&'*+-/=?^_`{\|}~`` and non-ASCII characters, none of them escaped, an `@`, then 1 to 254 letters, digits, `.` and `-` ending in a letter or digit |
| `[redacted-organization]` | 4 to 64 letters, digits and `-` |
| `[redacted-account]` | 1 to 256 letters, digits, `.`, `_` and `-` |
| `[redacted-plan]` | 2 to 20 letters, digits, `_` and `-` |
| `[redacted-user]` | Right after `/mnt/<drive>/Users/`, the whole account up to the next `/`, quote, backslash or whitespace, at most 255 bytes, not starting with `[` |
| `[redacted-skill]` | Right after `/.agents/skills/`, `/.agents_skills/` or `/.codex/skills/`, the whole folder name: 1 to 255 letters, digits, `.`, `_` and `-`, starting with a letter, a digit or `_` |
| `[redacted-instructions]` | The personal instructions, from their heading to where the rule ends them |
| `[redacted-skill-list]` | The skill list after its heading, to where the rule ends it |
| A machine stand-in | A name as long as the stand-in, of letters, digits, `.`, `_` and `-`, that no longer occurs in the redacted bytes; each stand-in replaces one name, and is itself at least 4 such bytes |

Apart from the two blocks the structure rules replace, no gap holds whitespace, a line break, a quote or a backslash, so a gap is never a sentence, a line or a paragraph. Only an address and a Windows account may hold other punctuation, as their rules allow. The longest values are the field rules' own bounds. The instruction and skill-list gaps are found by running those rules on the earlier bytes. The recorded counts must match what the check finds. When the piece after one placeholder could align at more than 4096 places, the check refuses the entry rather than search them all; an honest redaction aligns at one.

The check can refuse an honest redaction. The address rule also takes `\u` escapes before the `@`, and a gap never holds a backslash. The `creator_*` field rule takes any characters but a quote and a backslash, and the values file may list an address, an account or a machine name with characters outside the classes above, such as a space, a comma or a colon. `repin` then refuses the file, writes nothing, and prints `the redaction-only re-check would refuse this redaction of <path> (… they part at byte <N> of the redacted bytes); repin cannot record it`. Such a file cannot use this path. The check has two limits that no rule without the values can close, because the values are what it lacks:

- The entry's author chooses the stand-ins the check splits at. A stand-in may replace an ordinary word of its length that occurs nowhere else.
- A gap may take neighbouring characters of its own class with it, such as `-suffix` joined to an account id or `.example` joined to an address, because those are characters the values themselves can hold.

Neither limit lets an entry through on its own: the entry's receipt must approve its exact `before` and `after` hashes, so a change these limits miss needs a ruling that names it. That falls under what remains, below.

The exact re-check closes both. The commit hook's `check --staged --require-values` holds the values. When a commit changes the record, it refuses a change to an entry already at `HEAD` in anything but its `history` pin, since that entry decides which hash a batch's fingerprint takes. It also refuses moving an entry already at `HEAD`, or removing one while a later entry of its file stays, since that would change the file's earliest hash. Removing a file's last entries, or all of them, makes its batches stale, which is safe. For each entry the staged record adds to the one at `HEAD`, it requires `before.blob` to be the file's blob at `HEAD` and to hash to `before.sha256`, applies the rules to that blob, and requires the staged file to equal the result byte for byte and to hash to `after`. A commit with an entry the rules do not make is refused. A commit made without the hook, such as one made with `--no-verify`, in a checkout whose `core.hooksPath` is not `.githooks`, or on the forge's web editor, gets no exact re-check: only the check without values, in CI, covers it.

When a history rewrite removes a `before` blob, `current-grading check` cannot read it and fails. The owner's receipt for that rewrite is what lets the check skip the entry. Save it under `bench/grading/rulings/`, write in it one line that holds the entry's `path`, `before.blob` and `before.sha256` as separate words, and pin it as the entry's `history`. A word may be wrapped in backticks; other punctuation joined to it does not count. For example:

```text
History rewrite removed `<path>` blob `<before.blob>` sha256 `<before.sha256>`
```

With such a pin the check skips that entry and prints a line that says so. With the blob gone, that line is the only thing that ties the entry's `before.sha256` to the bytes the batches were graded from. A `history` pin whose resolved path is not a file below `bench/grading/rulings/`, or whose text has no such line, fails every load and every `repin`. Nothing else skips the re-check.

What remains: every entry CI accepts traces to a line in a file under `bench/grading/rulings/` that names its exact bytes, the approval line and, when its blob is gone, the history line. Getting a substantive change past CI therefore takes a commit made without the hook that also adds or edits such a ruling: one approving a change of a word by an author-chosen stand-in, or of a word of a value's shape by a placeholder, or naming a made-up blob in a history line. CI cannot tell such a ruling from the owner's; the rulings directory is the repository's ordinary trust boundary.

### Pushes

`.githooks/pre-push` allows a push only when each pushed commit descends from one of the two commits the 2026-11-13 re-creation began with, because every earlier history holds unredacted evidence. A push from a shallow clone that lacks those commits is refused too, and so is a push of one of the few commits older than them; a push to a remote whose URL contains `code-review-bench-archive` goes through. It cannot guard a worktree checked out at an earlier commit: `core.hooksPath` is `.githooks`, so that worktree has no hooks, and the safe course is a fresh, full clone.

## Account redaction of 2026-11-13

The owner authorised one exception to this contract. [The record](research/account-redaction-2026-11-13/README.md) replaced account identifiers in every session transcript, rewrote the Git history and published every manifest again from a new repository.

- Packages that held an identifier were repacked. They replace the earlier ones under the same manifest names and release tags, and the record maps each earlier package and member to its replacement.
- `attempt.json` keeps the hash of each archive as it was first saved. For a redacted archive that hash differs from `transcripts.json`, from `bench/import-manifest.json` and from the published bytes, so `evidence collect` and `prune-workspace` refuse those runs.
- The three `history-recovery-*` manifests, `local-capture-2026-10-08-v1`, `local-git-fallbacks-2026-10-08-v1` and `withheld-2026-10-08-v1` name the private archive repository. Their packages are not public.
- The `evidence-recovery-2026-10-08-v1` release and its index stay in the archive, so `evidence recover` does not work from this repository.
- Commits from before the rewrite, and the recovery bundles that keep them, are in the archive.
