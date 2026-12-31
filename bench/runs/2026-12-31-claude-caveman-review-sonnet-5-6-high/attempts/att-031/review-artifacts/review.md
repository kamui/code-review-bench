No findings.

Checked: `noteLengthLimit` (1024) matches `validation.NoteLengthLimit`; truncation logic unchanged; no direct import of `pkg/apis/core/validation` left under `pkg/scheduler`, so dropping the `.import-restrictions` rule is consistent. `./pkg/scheduler` and its tests compile; no tests were run.
