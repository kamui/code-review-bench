# Repository payload relocation, 2026-12-11

On 2026-12-11 the repository owner answered "1. all" when asked which of the five releases in [PR #601](https://github.com/kamui/code-review-bench/pull/601) to publish. The approval covers public GitHub Releases in `kamui/code-review-bench` for the following tags and categories only. The [approved manifests](https://github.com/kamui/code-review-bench/tree/12a43884bba7efdcecc54fb99ac22dc73e418051/bench/evidence/pending) pin the assets and all 31,656 member paths, sizes, modes and hashes.

| Release tag | Evidence categories | Files |
| --- | --- | ---: |
| `evidence-cold-stdout-2026-12-v1` | Execution logs | 961 |
| `evidence-cold-regrade-2026-12-v1` | Grading archives | 1,163 |
| `evidence-cold-research-2026-12-v1` | Inputs, grading and integrity records from upstream snapshots, source plans and the retirement inventory | 6,208 |
| `evidence-cold-ce-artifacts-2026-12-v1` | Unique artifacts and execution records from CE reviews | 20,650 |
| `evidence-cold-audit-2026-12-v1` | Grading and execution records from historical audits and legacy grading sessions | 2,674 |

The 20 CE certificate and key files and two upstream files held back during screening stay in Git. Both audit grade snapshots stay in Git because calibration uses the round 4 snapshot to reconstruct the audit comparison. The 340 second-assessment and verdict files for `evaluator-audit-v2-2026-10-29` also stay in Git because the offline reconciliation tests rebuild the comparison from them.

For historical audit replay or a complete CE artifact tree, restore the corresponding package before running the consumer. For example, after publication run

```sh
bench/tools/bench-tools evidence fetch --manifest bench/evidence/manifests/cold-audit-2026-12-v1.json
bench/tools/bench-tools evidence fetch --manifest bench/evidence/manifests/cold-ce-artifacts-2026-12-v1.json
```
