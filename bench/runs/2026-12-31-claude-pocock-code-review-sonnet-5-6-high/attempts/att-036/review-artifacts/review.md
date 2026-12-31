## Standards

Two documented-standard breaches, two smells and two observations. Observation A is a behavioural regression and matters most.

### Documented-standard breaches

**1. The new tests don't reliably guard the bug being fixed**
- **Where:** `tests/integration/widgets/test_datepicker.py:42-98`
- **Rule:** `.github/CONTRIBUTING.md`, "**DO** include regression tests when fixing bugs." `testing.rst`, "Writing Tests", also expects relevant tests.
- **Why it matters:** The bug only shows in UTC+ zones, and no test sets a timezone. In node with `TZ=UTC`, the old and new conversion give the same results, so on a UTC host these tests would pass without the fix. They also never assert the date shown on first load.
- **Fix:** Run the browser under a set timezone, covering one UTC+ zone and one UTC- zone. Assert the input's initial value as well as the value after selection. A BokehJS unit test of `_unlocal_date` in `bokehjs/test` could also work, but it needs a controlled timezone too.
- **Not verified:** Selenium was not run.

**2. The new lines don't match the existing style**
- **Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:79-83`
- **Rule:** `.github/CONTRIBUTING.md`, "**DO** match the existing coding style." Neither tslint nor eslint enforces these points.
- **Comment spacing (clear breach):** The comments are written `//Get` with no space. In `bokehjs/src/lib`, 1156 comment lines use `// ` and 34 lines start `//` followed directly by a letter.
- **Naming (judgement call):** `timeOffsetInMS` is camelCase. `const`/`let` names in `bokehjs/src/lib` are mostly snake_case (832 snake_case matches against 37 camelCase), so `time_offset_ms` would fit.
- **Comment text:** "systems's" is a typo. "Agnostic to their local systems's timezone" is also untrue (see A). The old comment explained why the conversion exists (Pikaday uses local time); keep that and state which input forms are expected.

### Baseline smells (judgement calls)

**3. Possible Primitive Obsession: a date is round-tripped through a string**
- **Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-87`
- **Hunk:** `date.setTime(date.getTime() - timeOffsetInMS)` … `date.toISOString().substr(0, 10)` … `datestr.split('-')`
- **Why it matters:** The whole body is equivalent to `new Date(date.getFullYear(), date.getMonth(), date.getDate())`. In node, there were 0 mismatches at 15-minute steps over 2018–2019 in six timezones.
- **Fix:** Use the direct form for inputs that really mean local time. Swapping it in for every input would keep bug A.

**4. Possible Duplicated Code in the tests**
- **Where:** `tests/integration/widgets/test_datepicker.py:43, 53, 78` repeat the same `DatePicker(title=..., value=..., min_date=..., max_date=..., css_classes=["foo"])` call. Lines `58-62` and `86-90` repeat "click the input, then click day 16".
- **Fix:** Add a small `_make_datepicker()` helper and a `_select_day(driver, day)` helper.

### Observations

**A. The fix moves the wrong-day bug to UTC- users**
- **Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-83`, reached from the calls at lines 68, 70 and 71.
- **Cause:** A Python `date` or `datetime` value such as `datetime(2019, 9, 20)` is sent as milliseconds at UTC midnight (`bokeh/util/serialization.py`, `convert_datetime_type`). Reading its local calendar day in a UTC- zone gives the previous day.
- **Verified in node:**

| Input | Zone | Old | New |
|---|---|---|---|
| UTC-midnight ms for 20 Sep | America/New_York, America/Sao_Paulo | 20 Sep | **19 Sep** |
| ISO string `"2019-09-20"` | same two zones | 20 Sep | **19 Sep** |
| `"Mon Sep 16 2019"` | Europe/Paris, Asia/Kolkata, Pacific/Auckland | 15 Sep (the original bug) | 16 Sep (fixed) |

- **Effect:** The initial value, `min_date` and `max_date` would each be a day early for those users.
- **Fix:** Treat the two input forms differently. Use the UTC parts (`getUTCFullYear` and so on) for timestamps and ISO date strings, and the local parts for `toDateString()` strings.
- **Not verified:** This was not checked in a browser.

**B. `_unlocal_date` now changes its argument**
- **Where:** `bokehjs/src/lib/models/widgets/date_picker.ts:83` (`date.setTime(...)`)
- **Impact:** No bug today. All three callers (lines 68, 70 and 71) pass a new `new Date(...)`. A later caller that reuses its `Date` would be shifted without knowing.
- **Fix:** Don't modify `date`. The direct form in finding 3 does this.

There is nothing to report about the PR template or release notes: this is a bug fix, so no release entry is required.

## Spec

The reported bug (issue #9129, date shown one day early after selecting it) is fixed for UTC+ users. However, the same change introduces the same off-by-one for users in negative UTC offsets, so it should not merge as is.

### (a) Missing or partial requirements

- **Spec:** "the displayed value corresponds to the selected day - 1 day … The displayed value updates correctly only if you select the 30th July a 2nd time."
- **Selection path:** this is fixed. The reviewer ran the logic on every day from 2015 to 2026 with `"Mon Sep 16 2019"`-style strings in the 14 zones tested, including DST, +14 and −12, with no wrong dates. The base code shows Sep 15 in Europe/Berlin, Asia/Tokyo and others.
- The requirement that the displayed date is correct is only partly met, because of finding 1 below.

### (b) Scope creep

None. The net diff is the date fix, its comment and a new test file.

### (c) Implemented but wrong

**1. High: initial and server-set values show one day early in UTC− zones** (`bokehjs/src/lib/models/widgets/date_picker.ts:82-83`, reached from line 68)
- **Spec:** "the displayed DatePicker value is not updating correctly … the displayed value corresponds to the selected day - 1 day."
- **Cause:** `value` arrives in two forms:
  - From the browser after a selection, it is a `toDateString()` string, parsed as **local** midnight.
  - From Python, it is a number of milliseconds at **UTC** midnight. This comes from reading `json_encoder.py` and `serialization.py`; Python was not run.
- The new offset shift is right for the string and wrong for the number.
- **Failure (executed):** in America/New_York, `DatePicker(value=date(2019, 9, 20))` shows **Thu Sep 19**. The base code showed Sep 20. Los_Angeles and Pago_Pago give the same result.
- **Scope:** every date from 2015 to 2026 is wrong in New_York, Santiago, Havana, Sao_Paulo and GMT−12, and the winter dates are wrong in the Azores. A later `dp.value = ...` from the server takes the same path (inferred).
- **ISO strings:** a string like `"2019-09-20"` set from JavaScript also shows Sep 19 in New_York (executed).

**2. High: `min_date` and `max_date` shift a day earlier in UTC− zones** (`bokehjs/src/lib/models/widgets/date_picker.ts:70-71, 82-83`)
- **Spec:** same "- 1 day" line. These bounds were correct before this change.
- **Cause:** they are always Python-originated numbers.
- **Failure (executed for the conversion, inferred for Pikaday's behaviour):** `min_date=date(2019,9,1)` becomes Aug 31, so a date below the minimum can be selected and sent to the server. `max_date=date.today()` becomes yesterday, so today cannot be selected.

**3. Medium: values with a time of day can move a day later in UTC+ zones** (`bokehjs/src/lib/models/widgets/date_picker.ts:82-83`)
- **Spec:** "if you click on 30th July 2019, the displayed value is 29th July 2019". The requirement is that the displayed day matches the given day.
- **Failure (executed):** `2019-09-20T20:00Z` shows **Sat Sep 21** in Kolkata, Tokyo and Kiritimati; the base code showed Sep 20. This affects `max_date=datetime.utcnow()`, which the new tests use, and any `value=datetime(...)` late enough in the day. The `Date` property accepts `datetime` values.

**Suggested fix for 1–3:** pick the calendar fields according to how the value was encoded, and don't shift timestamps:

```ts
_unlocal_date(value: any): Date {
  const d = new Date(value)
  if (typeof value === "number" || /^\d{4}-\d{2}-\d{2}$/.test(value))
    return new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate())
  return new Date(d.getFullYear(), d.getMonth(), d.getDate())
}
```

Pass `this.model.value`, `min_date` and `max_date` in directly, without wrapping them in `new Date(...)`. The reviewer ran this logic for numbers, numbers with a time of day, `toDateString` strings and ISO date strings over 2015–2026 in 8 zones, with no wrong results. It keeps the callback value format unchanged. It has not been type-checked or built.

### Tests

The Selenium tests were not run; these points come from reading them, plus a node run of the date conversion.

- **The initial display is never checked** (`tests/integration/widgets/test_datepicker.py:52-70, 72-98`). No assertion reads the input before a date is clicked, so finding 1 passes the suite in any time zone.

- **The reported bug is only caught in a UTC+ browser** (`tests/integration/widgets/test_datepicker.py:68`). The `.bk-input` assertion fails on the base code in Europe/Berlin but passes on it in UTC and New_York. `.travis.yml` sets no `TZ`, so CI probably would not detect a regression (inferred).

- **The server round-trip test can't detect this bug** (`tests/integration/widgets/test_datepicker.py:94-98`). It checks only the underlying value, which the issue says was already right: "the underlying value responds well".

**Suggested fix for the tests:** run the browser under both a UTC+ and a UTC− zone. Also assert the input text right after page load, e.g. `'Fri Sep 20 2019'`, and check that the `min_date` day is enabled and the day before it is disabled.

As written, the helpers and assertions look consistent with `bokeh/_testing`, so the tests are expected to pass. This could not be confirmed for Pikaday's markup or input formatting, as the library isn't installed.

---

I re-ran the old and new conversion in node. In America/New_York, a UTC-midnight value for 20 Sep now shows 19 Sep, and a `min_date` of 1 Sep shows 31 Aug. In Europe/Paris and Asia/Tokyo, the selected-date bug is fixed. In Asia/Tokyo, a 20:00Z value on 20 Sep now shows 21 Sep.

**Summary:** Standards has 6 findings; the worst is A, the wrong-day bug moving to UTC− users. Spec has 6 findings (3 implementation, 3 test gaps); the worst is 1, initial and server-set values showing one day early in UTC− zones.
