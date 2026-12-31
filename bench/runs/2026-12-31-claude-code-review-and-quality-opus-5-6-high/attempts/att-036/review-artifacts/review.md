# Review: bokeh/bokeh#9232 — DatePicker shows the wrong date in UTC+ time zones

**Verdict: Request changes.** The PR fixes the reported bug for picked dates in UTC+ zones. It also breaks the initial date and the min/max limits for everyone west of UTC, where they were correct before.

**Reviewed ref:** `review-head` at `36549bca3a63d581f7b68d08054a7813c1e6a499`, against merge-base `ccb4bcb4c2b841d89b0e88303a97bf4604a5795f`. The checkout was clean.

## Findings

### 1. Python dates shift back a day west of UTC

**Critical:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-83` (regression): dates set from Python now show one day early for every user west of UTC.

`_unlocal_date` receives two kinds of value, and the new offset shift is only right for one of them:

- **Strings from a pick.** `_on_select` stores `toDateString()`, which `new Date(...)` parses as *local* midnight. The shift is correct here, and this is the case #9129 reports.
- **Numbers from Python.** `convert_datetime_type` serializes `date`/`datetime` as milliseconds at *UTC* midnight. The old `toISOString()` code already read these correctly. Subtracting the offset now moves them to the previous day wherever `getTimezoneOffset()` is positive.

I ran both versions of the function in Node for each day of 2019 and counted wrong results:

| Time zone | Python number: base | Python number: head | Picked string: base | Picked string: head |
| --- | --- | --- | --- | --- |
| America/Los_Angeles | 0/365 | **365/365** | 0/365 | 0/365 |
| America/Sao_Paulo | 0/365 | **365/365** | 0/365 | 0/365 |
| Europe/Paris | 0/365 | 0/365 | 365/365 | 0/365 |
| UTC | 0/365 | 0/365 | 0/365 | 0/365 |

What users see:

- In Los Angeles, `DatePicker(value=date(2019, 9, 20))` opens showing Thu Sep 19, while `model.value` is still Sep 20.
- `min_date` and `max_date` go through the same function, so the selectable range also moves a day early. With `min_date=date(2019, 9, 1)`, Aug 31 can be picked, and the real `max_date` cannot.
- UTC+ users are affected too when the `datetime` has a late time of day. `datetime(2019, 9, 20, 23)` becomes Sep 21 in Paris and was Sep 20 before. This can push a `max_date=datetime.utcnow()` limit a day late.

Suggested fix: choose the date fields by input type, and drop the offset arithmetic and the ISO string round trip.

```ts
_to_local_date(value: string | number): Date {
  const date = new Date(value)
  // Python sends ms at UTC midnight; _on_select stores toDateString(), which parses as local time
  return typeof value == "number"
    ? new Date(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate())
    : new Date(date.getFullYear(), date.getMonth(), date.getDate())
}
```

Pass `this.model.value`, `min_date` and `max_date` directly. The same logic gave the right day for my sample number and string inputs in UTC, Los Angeles, New York, Paris and Tokyo. I have not compiled it in the project.

### 2. Tests do not cover the bug or the regression

`tests/integration/widgets/test_datepicker.py:42-98`: the new tests do not protect the #9129 fix, and they miss the regression above.

- **No time zone is set.** On a UTC machine the base and head functions return the same dates, so these tests should pass with or without the fix. Flipping the sign of the new offset also changes nothing in UTC.
- **The initial date is never checked.** `test_basic` only asserts the label text. The other two tests read the date only after a pick, which is the string path. No test would notice Sep 20 displayed as Sep 19, even on a machine in the US.

Please add these cases:

1. Assert the `.foo input` value is `Fri Sep 20 2019` on load, before any click.
2. Run the initial-value and after-pick checks in at least one zone on each side of UTC, for example `America/Los_Angeles` and `Europe/Paris`. Setting `TZ` for the browser process is one way. A BokehJS unit test of the conversion function run under different `TZ` values would be cheaper.
3. Check that the day before `min_date` is disabled and `max_date` itself is selectable, in the same zones.

### 3. Misleading comment

**Nit:** `bokehjs/src/lib/models/widgets/date_picker.ts:79-81`: the new comment says the result is "agnostic to their local systems's timezone", which is not true for numeric input. It also replaces the only note that values arrive as UTC timestamps, which is the fact this change gets wrong. If you keep a comment, describe the two input formats. The other comments in this file also put a space after `//`, and "systems's" is a typo.

## Five axes

- **Correctness:** Blocked by finding 1. Finding 2 explains why the tests would not show it.
- **Readability:** The function is short, but the offset arithmetic hides that there are two input formats. See findings 1 and 3.
- **Architecture:** The change is in the right place. The underlying problem is that `value` is declared `p.Property<string>` while Python sends numbers. The suggested fix makes that explicit where the value is read.
- **Security:** No concerns.
- **Performance:** No concerns.

**Pre-existing problems:** None reported separately. The one-day error for picked strings in UTC+ zones exists on the base, and this PR fixes it.

## Verification

- **Run:** I extracted `_unlocal_date` from both refs and ran it in Node v24.21.0 under several `TZ` values. I traced the Python serialization by reading the code.
- **Not run:** The project build, the Selenium tests and a browser were unavailable. The displayed-date and min/max effects are therefore inferred from the dates passed to Pikaday, not seen in a browser.
- **Condition inversion:** I did not do the skill's full experiment, because the test suite cannot run here. The sign flip in finding 2 was a check of the extracted function only.
- **Author's evidence:** The author reports that the fix works in their setup, and a maintainer reports it "working great" in PST. Neither says whether the initial date was checked. In PST a picked date displays correctly, so checking only a pick would miss finding 1.

## Merge recommendation

- [ ] Approve
- [x] **Request changes:** fix finding 1 and add the coverage in finding 2 before merging. Finding 3 is optional.
