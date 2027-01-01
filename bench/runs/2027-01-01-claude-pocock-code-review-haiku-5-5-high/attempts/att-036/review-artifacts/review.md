# Code review: `main...review-head` (bokeh/bokeh#9232)

Fixed point: `main` (merge-base `ccb4bcb4c2b841d89b0e88303a97bf4604a5795f`). Head: `review-head` (`36549bca3`). 2 files, 5 commits. Spec source: originating issue bokeh/bokeh#9129 (body supplied in the review packet).

## Standards

**1. `bokehjs/src/lib/models/widgets/date_picker.ts:79`: new comment lines break the file's comment style**
- Severity: hard (documented rule, trivial impact)
- Standard: `.github/CONTRIBUTING.md`, "DO match the existing coding style." Neighbouring comments in this file use `// ` with a space (lines 28, 32, 91). tslint/eslint do not check comment spacing, so this is not tooling-enforced.
- Hunk: `+    //Get the UTC offset (in minutes) of date ...`, `//Then multiply...`, `//This way...`
- Why: inconsistent style in the same file.
- Fix: use `// Get ...`. Also fix "local systems's" to "local system's".

**2. `date_picker.ts:82-83`: `_unlocal_date` mutates its argument**
- Severity: judgement. Hidden side effect; this is not on the baseline list.
- Hunk: `date.setTime(date.getTime() - timeOffsetInMS)`
- Why: the caller's `Date` is changed in place. Today every caller passes a fresh `new Date(...)`, so nothing breaks yet, but the next caller that reuses a `Date` will be surprised.
- Fix: `const shifted = new Date(date.getTime() - timeOffsetInMS)` and use `shifted.toISOString()`.

**3. `date_picker.ts:78`: `_unlocal_date` is a pure helper on the view, and its name doesn't say what it returns**
- Severity: judgement (Mysterious Name / Feature Envy). The name predates this change, but the body is what changed.
- Why: the method never reads `this`. It converts a `Date` into the local-calendar midnight for its Y-M-D. The name "unlocal" does not say that.
- Fix: move it to a module-level function and give it a name that states the result, e.g. `toLocalCalendarDate`.

**4. `date_picker.ts:79-81`: the rewritten comment drops the rationale that the deleted comment carried**
- Severity: judgement.
- Removed: `// this sucks but the date comes in as a UTC timestamp and pikaday uses Date's local timezone-converted representation. We want the date to be as given by the user`
- Why: the new comment explains the arithmetic ("multiply to get the offset in ms") but not why the shift is needed. A maintainer cannot tell the intent from the code.
- Fix: keep one sentence of the "why" alongside the mechanics.

**5. `tests/integration/widgets/test_datepicker.py:1`: file name breaks the sibling convention**
- Severity: judgement (convention observed across files, not documented).
- Why: siblings are `test_color_picker.py`, `test_radio_button_group.py`, and so on, which map module name to snake_case. The widget is `date_picker.ts` / `DatePicker`, so the expected name is `test_date_picker.py`. The file is `test_datepicker.py`.
- Fix: rename to `test_date_picker.py`.

**6. `tests/integration/widgets/test_datepicker.py:43, 53, 78`: the regression tests cannot catch the bug they are meant to cover**
- Severity: hard.
- Standard: `.github/CONTRIBUTING.md`, "DO include regression tests when fixing bugs." Also `testing.rst`, "Writing Tests": PRs touching code should normally be accompanied by relevant tests.
- Why: the fix targets the UTC+ case (commit 472e4770d). None of the three tests sets a timezone, and a grep of `bokeh/_testing` and `tests/integration` for `TZ` and `timezone` found nothing. The tests therefore run in whatever zone the CI browser uses. Under a UTC CI the test would pass with or without the fix, so it is not a regression test.
- Fix: pin a non-UTC zone for the browser in the test (for example, via the driver's environment or an emulation call), then assert the displayed day for a UTC+ case.

**7. `bokehjs/src/lib/models/widgets/date_picker.ts:78-88`: no BokehJS unit test covers the changed function**
- Severity: judgement.
- Standard: `testing.rst`, "JavaScript Unit Tests": BokehJS tests live in `bokehjs/test`. The changed logic lives in BokehJS, but the only coverage added is a Selenium test (finding 6).
- Fix: add a `bokehjs/test` case that exercises `_unlocal_date` under a fixed offset, or accept the integration test as the only coverage and say so in the PR.

**8. Branch and commits: no issue reference**
- Severity: hard at PR stage. The branch cannot be checked against this rule, so it is unverified here.
- Standard: `.github/CONTRIBUTING.md`, PR step 1 ("Make sure that there is a corresponding issue"); `.github/PULL_REQUEST_TEMPLATE.md`, "issues: fixes #xxxx".
- Why: none of the five commit messages references an issue number.
- Fix: open or link the issue, add "fixes #N" to the PR body, and ideally to the fix commit's message.
- File and line: `tests/integration/widgets/test_datepicker.py:1` (branch-level; no matching line in the diff).

**9. Commit `472e4770d` adds `.idea/vcs.xml`; commit `e92066d59` removes it**
- Severity: judgement.
- Why: the fix commit carries an IDE file, and the history has an add/remove pair. The commit "update tests" is not descriptive. `.gitignore` on `main` does not ignore `.idea`.
- Fix: squash or reword before pushing. `.github/CONTRIBUTING.md` says not to rewrite commits once published, so this has to happen before the branch is shared.
- File and line: `.idea/vcs.xml:1`.

**10. `tests/integration/widgets/test_datepicker.py:43, 53, 78`: the same `DatePicker(...)` constructor repeated three times**
- Severity: judgement (Duplicated Code / Data Clumps). The radio-button test repeats its constructor too, but that is not a reason to add a third copy here.
- Repeated: `DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])`
- Also repeated: the `button[data-pika-day="16"]` click sequence at lines 61 and 89.
- Fix: a module-level constant or factory, as the radio test does with `LABELS`.

**11. `tests/integration/widgets/test_datepicker.py:95-98`: `d0` and `d1` are mysterious names**
- Severity: judgement.
- Fix: `initial_date` and `selected_date`.

**12. `tests/integration/widgets/test_datepicker.py:72-98`: the server round-trip test makes no console-error assertion and gives no reason**
- Severity: judgement. Nit.
- Why: the two other tests end with `assert page.has_no_console_errors()`. The sibling radio test comments its assertion out with an XXX explaining why. This test does neither.
- Fix: add the assertion, or add a comment stating why it is omitted.

*Outside the Standards axis (not counted above; correctness observation from the Standards worker, unexecuted):* For a numeric value from Python, the `Date` property serialises `datetime(2019, 9, 20)` as UTC-midnight milliseconds. In a UTC-5 browser, `new Date(ms)` is 2019-09-19 19:00 local. The new code subtracts the offset, giving 2019-09-19T19:00Z, and `toISOString()` then yields "2019-09-19". The original code gave "2019-09-20" for this input. See Spec finding 1.

**Standards summary:** 12 findings (hard: 1, 6, 8; judgement: 2, 3, 4, 5, 7, 9, 10, 11, 12). Worst within this axis: finding 6 (regression tests cannot detect the bug they target).

## Spec

Spec source: originating issue bokeh/bokeh#9129 ("[BUG]Datepicker displayed value is not updating correctly"), body supplied in the review packet; the PR states "fixes #9129".

**1. `bokehjs/src/lib/models/widgets/date_picker.ts` lines 82-85 · important**
*Fixed conversion shifts Python-supplied dates back one day in UTC-negative zones.*
- Spec: "the displayed value corresponds to the selected day - 1 day" and "I just checked with 1.2.0 and we don't seem to have this issue"; the reporter's example is `DatePicker(value=datetime.date.today())`.
- Failure scenario: Python sends `value` and `min_date` as UTC-midnight ms timestamps (`bokeh/util/serialization.py:184`). The new code subtracts `getTimezoneOffset()` from that instant and then reads UTC fields, so in a UTC- zone the UTC-midnight instant falls on the previous local day. Re-run under node with the old and new functions verbatim:

  | Input | Zone | main shows | review-head shows |
  |---|---|---|---|
  | value 2019-09-20 | America/New_York | Fri Sep 20 | **Thu Sep 19** |
  | min_date 2019-09-01 | America/New_York | Sun Sep 01 | **Sat Aug 31** |

  For UTC, Europe/Paris and Asia/Tokyo the Python-supplied values are unchanged. The selected-day path (the reported bug) is correct in all four zones after the fix; main showed Sun Sep 15 in Paris and Tokyo.
- Suggested fix: the two inputs need different conversions. Selected values arrive as local-midnight strings (`toDateString()`), so read local fields. Python values arrive as UTC-midnight numbers, so read UTC fields. Branch on the type of `this.model.value` / `min_date` / `max_date` before calling the helper, or pass the input type into `_unlocal_date`.

**2. `tests/integration/widgets/test_datepicker.py` lines 42-68 · important**
*The regression test can pass on the buggy code and never checks the initial displayed value.*
- Spec: "Its commits add a fix in … and an integration test file."
- Failure scenario: the test does not pin a timezone. On main, the "click 16 → `.bk-input` == 'Mon Sep 16 2019'" assertion already passes under UTC and America/New_York, so a UTC CI runner cannot catch the bug. Only UTC+ reproduces it. Neither `test_basic` nor `test_js_on_change_executes` asserts the displayed value before clicking, so finding 1 would pass this suite.
- Suggested fix: run the page under a pinned UTC+ zone (for example `TZ=Asia/Tokyo` in the browser environment) and also a UTC- zone. Add an assertion that the initial `.bk-input` value equals `'Fri Sep 20 2019'` for `value=datetime(2019, 9, 20)`.

**3. `bokehjs/src/lib/models/widgets/date_picker.ts` line 83 · nit**
*`_unlocal_date` now mutates its argument.*
- Not asked for in the spec. `date.setTime(...)` changes the caller's Date. Current callers pass fresh `new Date(...)` objects, so nothing breaks today.
- Suggested fix: `const shifted = new Date(date.getTime() - timeOffsetInMS)` and use `shifted` below, leaving the argument untouched.

**4. `bokehjs/src/lib/models/widgets/date_picker.ts` lines 79-81 · nit**
*The new comment has a typo, inconsistent comment style, and does not explain the two input forms.*
- "systems's" is a typo, and `//Get` lacks the space used elsewhere in the file. The comment also does not say why the offset is subtracted, which is exactly the ambiguity behind finding 1.
- Suggested fix: rewrite it to state both input forms, e.g. "selected values are local-midnight strings; Python values are UTC-midnight timestamps".

**Requirement coverage**
- (a) Missing or partial: the selected-day display in UTC+ is fixed (verified). Partial: the 1.2.0 behaviour is not preserved for Python-supplied values in UTC- zones (finding 1).
- (b) Scope creep: none in the net diff. `.idea/vcs.xml` was added in 472e4770d and removed in e92066d59, so it does not appear in `main...review-head`. The extra test cases go beyond the reproduction but are test coverage, not scope creep.
- (c) Implemented but wrong: the selected-day conversion is right; the Python-value path is wrong (finding 1).

**Spec summary:** 4 findings (important: 1, 2; nit: 3, 4). Worst within this axis: finding 1 (Python-supplied dates shift back one day in UTC- zones).

## Summary

- Standards: 12 findings. Worst within axis: Standards #6.
- Spec: 4 findings. Worst within axis: Spec #1.
