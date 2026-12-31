# Code review: `main...review-head` (bokeh/bokeh#9232)

I re-ran the central time zone behaviour in node. Under `TZ=America/New_York`, a UTC-midnight value for 20 September displayed as 20 September before the change and 19 September after it. I also confirmed by reading that Bokeh serializes Python `date` values as epoch milliseconds. Nothing was run in a browser.

## Standards

The reviewer covered `bokehjs/src/lib/models/widgets/date_picker.ts` and the new `tests/integration/widgets/test_datepicker.py`. There are no untracked files. Lint and codebase rules that tooling enforces are skipped.

**Outside the standards axis, but check this first**

**`date_picker.ts:82-83` appears to show the previous day to users west of UTC.** This is a correctness bug. The old and new function logic was run in node, outside the browser. For UTC-midnight input (the number `Date.UTC(2019,8,20)` or the string `"2019-09-20"`) under `TZ=America/New_York`, the old code gives 20 September and the new code gives **19 September**. The new code does fix local-midnight strings such as `"Fri Sep 20 2019"` under `Europe/Berlin`. According to `bokeh/util/serialization.py` (`convert_datetime_type`), a Python `datetime` value is sent as UTC-epoch milliseconds, which is the failing kind of input.

### Documented standards

**1. Hard violation: the regression test does not exercise the bug**
- **Where:** `tests/integration/widgets/test_datepicker.py:42-98`
- **Standard:** `.github/CONTRIBUTING.md`, "**DO** include regression tests when fixing bugs."
- **Why it matters:** No test sets or controls the browser time zone. On a UTC machine the old and new `_unlocal_date` give the same result, so the tests would pass without the fix. They also miss the problem above. The commit message calls the file "a shell for the integration test".
- **Fix:** Add a test that runs under both a UTC+ and a UTC- zone and checks the displayed day for a Python-supplied value. A BokehJS unit test in `bokehjs/test` is another option (`testing.rst`, "JavaScript Unit Tests").

**2. Hard violation (minor): comment style**
- **Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:79-81`
- **Standard:** `.github/CONTRIBUTING.md`, "**DO** match the existing coding style."
- **Why it matters:** The new comments are written `//Get`, with no space. `bokehjs/src/lib` overwhelmingly uses `// ` (about 1033 lines against 34), including elsewhere in this file. There is also a typo, "systems's". The rewrite drops the old explanation that Pikaday reads the date's local-time representation, which is the reason the conversion exists.
- **Fix:** Use `// `, fix the typo, and keep the Pikaday rationale.

**3. Judgement call: local variable naming**
- **Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:82`, `timeOffsetInMS`
- **Standard:** the same "match the existing coding style" rule.
- **Why it matters:** `snake_case` locals dominate `bokehjs/src/lib`. This file is mixed, since `adjustPosition` uses camelCase, so the point is weak.
- **Fix:** Rename to something like `offset_ms`.

**Not checkable from the repository:** `CONTRIBUTING.md` and the PR template require an associated issue, and none of the commit messages cites one. A release document entry does not look necessary for a bug fix.

### Baseline smells (all judgement calls)

**4. Possible Primitive Obsession**
- **Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-87`
- **Hunk:** `date.setTime(date.getTime() - timeOffsetInMS)` followed by `date.toISOString().substr(0, 10)`, `split('-')` and `new Date(Number(tup[0]), ...)`
- **Why it matters:** The calendar date takes a detour through a shifted timestamp and a string. The method also changes its `date` argument in place while returning a new `Date`. No current caller is harmed, because each passes a fresh object.
- **Fix:** The new logic is equivalent to `new Date(date.getFullYear(), date.getMonth(), date.getDate())`. That simplifies it but keeps the west-of-UTC behaviour above, so settle the correct semantics first.

**5. Possible Duplicated Code**
- **Where:** `tests/integration/widgets/test_datepicker.py:43, 53, 78` (the same `DatePicker(...)` arguments three times) and `:58-62, 86-90` (the same open-and-pick-day-16 steps twice)
- **Why it matters:** A change to the fixture dates or selectors has to be made in several places. Sibling widget tests also repeat setup, so this is low priority.
- **Fix:** Add a small widget factory and a `pick_day(page, 16)` helper.

No other baseline smells were found. The test file's header, boilerplate, absolute imports, markers and class layout match the sibling widget tests.

## Spec

The change fixes the reported UTC+ selection bug but breaks initial render and `min_date`/`max_date` for users west of UTC. It should not merge as is.

**How this was checked**
- **Ran:** the head `_unlocal_date` body, extracted from the source and compared with a re-implementation of the base version, under Node 24 across 18 `TZ` zones, plus a daily 1850–2100 sweep in 10 zones.
- **Read only:** Pikaday isn't in the checkout (it's a git dependency), and Python Bokeh won't import (`six` is missing). So serialization, widget display and the Selenium tests were not executed.

### Implemented but wrong

**C1. Critical: every UTC− user now sees the previous day**

**Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-83`, fed by lines 68, 70 and 71.

**Spec:** "the displayed value corresponds to the selected day - 1 day"; PR title "wrong date for users in UTC+ timezones" (the fix must hold in every timezone).

**Cause:** the code assumes the input is local midnight, which is only true of `toDateString()` strings and the JS default. Python `date` values arrive as milliseconds at **UTC** midnight (read in `json_encoder.py` and `serialization.py`). Shifting those by the offset moves them into the previous day.

**Failure (ran):** in `America/New_York`, `value=date(2019,7,30)` displays 29 July; base showed 30 July.
- `min_date` and `max_date` shift the same way, so the day before the minimum becomes selectable and the maximum day is blocked (the widget effect is inferred).
- It hits initial load, page reload and any value set from a Python callback.
- It fails on all 91,676 days swept in New York, Havana, Santiago and São Paulo.
- Los Angeles, St John's, Marquesas and Pago Pago also fail; the Azores fail in winter only.
- ISO `"2019-07-30"` strings, for example set from CustomJS, also show the 29th.

**Fix:** branch on the input type instead of shifting every value. This version passed every case above and the full sweep:
```ts
_unlocal_date(v: number | string): Date {
  if (typeof v == "string") {
    const m = v.match(/^(\d{4})-(\d{2})-(\d{2})$/)
    if (m) return new Date(+m[1], +m[2]-1, +m[3])
  }
  const d = new Date(v)
  return typeof v == "number"
    ? new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate())
    : new Date(d.getFullYear(), d.getMonth(), d.getDate())
}
```
Callers would pass the raw value, not `new Date(...)`. The comment at line 81, "agnostic to their local systems's timezone", is currently untrue.

**C2. Medium: values with a time of day now roll forward in UTC+**

**Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-83`.

**Spec:** "the displayed value updates correctly" (the display should match the given date).

**Failure (ran):** `2019-07-30T20:00Z` displays as 31 July in Kolkata, Kathmandu, Adelaide, Sydney, Auckland and Kiritimati; base showed 30 July. The new tests pass exactly this kind of value, `max_date=datetime.utcnow()`, so the maximum can become tomorrow. The C1 fix covers it.

**C3. Low: dates before standard time zones can still be a day early**

**Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-83`.

**Failure (ran):** selected dates still display one day early for old dates, for example before March 1911 in Paris and before 1906 in Kolkata. This is probably because those offsets include seconds that `getTimezoneOffset()` drops (inferred). Base was also wrong here, and the C1 fix covers it.

### Missing or partial

**A1. High: the tests would not reliably detect the reported bug**

**Where:** `tests/integration/widgets/test_datepicker.py:42-98`.

**Spec:** "[ ] tests added / passed"; "the underlying value responds well but the displayed value corresponds to the selected day - 1 day".
- No test sets the browser timezone. In UTC, base and head return the same results for date inputs, so on a UTC CI machine the tests can't tell them apart.
- Line 68 is the only check of the displayed value. By reading, it would catch the original bug only if the browser happens to run in UTC+.
- Lines 65 and 96-98 check the underlying value, which the issue says was already correct.
- No test checks the displayed value on initial load, or `min_date`/`max_date`, so C1 passes unnoticed. The selection test would still pass in UTC− because a clicked value is a local string.
- `test_basic` only checks the title label.

**Fix:** run the browser under explicit UTC− and UTC+ zones (e.g. `TZ=America/New_York` and `TZ=Europe/Paris`). Assert the input shows `Fri Sep 20 2019` on load and the chosen day after selection, and check the min/max boundaries. A BokehJS unit test of the conversion would be cheaper.

### Scope creep

None found. The net diff is the conversion change plus the new test file; the `var`→`const` and `.idea/vcs.xml` commits leave no extra net change.

---

**Summary:** Standards has 5 findings (plus the out-of-axis bug note), the worst being that the new tests don't control the time zone and so don't protect the fix (#1); Spec has 4 findings, the worst being that users west of UTC now see the previous day for Python-supplied `value`, `min_date` and `max_date` (C1).
