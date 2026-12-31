No findings.

Checked: `noteLengthLimit` (1024) matches `validation.NoteLengthLimit`; `truncateMessage` behavior unchanged; no other `pkg/apis/core/validation` import found under `pkg/scheduler`, so dropping the `.import-restrictions` rule is consistent. `pkg/scheduler` and its tests compile (`go test -run '^$'`); no tests executed, import checker not run.
