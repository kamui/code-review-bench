Behavior unchanged: `noteLengthLimit = 1024` matches `validation.NoteLengthLimit`. No `apis/core/validation` imports remain in `pkg/scheduler`.

`pkg/scheduler/schedule_one.go:L58-61: 🟡 risk: local `noteLengthLimit` copies core constant with no guard. Silent drift if core value changes. Add test in a package allowed to import `validation` asserting equality.`

`pkg/scheduler/schedule_one.go:L59-60: ❓ q: comment says core limit "will never become lower than an already released version". Real policy? If core lowers it, scheduler notes over new limit get rejected by API. Cite policy or soften comment.`
