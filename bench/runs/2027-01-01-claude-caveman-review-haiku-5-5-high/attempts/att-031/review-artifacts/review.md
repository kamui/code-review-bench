Looks good overall: `noteLengthLimit = 1024` matches `validation.NoteLengthLimit`, `truncateMessage` behavior unchanged, no remaining `pkg/scheduler` users of `pkg/apis/core/validation`.

pkg/scheduler/schedule_one.go:L61: ❓ q: no test ties `noteLengthLimit` to `validation.NoteLengthLimit`; the import restriction now blocks that import. Accept the comment's rationale, or add a cross-check test outside this package?
