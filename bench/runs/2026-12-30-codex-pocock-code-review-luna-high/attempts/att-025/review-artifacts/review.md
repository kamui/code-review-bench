## Standards

No hard documented-standard breaches found. `.golangci.yml` and the Makefile specify tooling-enforced formatting and lint rules, which this review excludes.

**Judgement call — Duplicated Code:** `internal/backup_test.go:661-662` repeats the two repository-prefix assertions at lines 678–679. Consider extracting a shared assertion helper.

## Spec

No spec available.

Standards: 1 finding (worst: low-impact Duplicated Code smell, a judgement call); Spec: 0 findings (no spec available).
