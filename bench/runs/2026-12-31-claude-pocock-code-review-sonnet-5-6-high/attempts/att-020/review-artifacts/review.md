**Review of `main...review-head`** (5 commits, 2 files). Spec source: issue #9129 and the PR's title and body. I reproduced the west-of-UTC regression in Node; the build, the Selenium tests and a browser were not run, and Pikaday's source is not in the clone.

## Standards

**1. No effective regression test for the timezone bug (hard violation).** `tests/integration/widgets/test_datepicker.py:42-98`
- **Standard:** `.github/CONTRIBUTING.md`: "**DO** include regression tests when fixing bugs."
- **Problem:** no test sets a timezone, so all three run in whatever zone the host and browser use. Under UTC the old and new `_unlocal_date` give the same result, so a UTC runner can't catch the bug or its return.
- **Missing assertion:** no test checks the date shown on first load. `test_basic` only checks the title label and console errors.
- **Fix:** run the browser under pinned UTC+ and UTC- zones. Assert the `.bk-input` value right after load, and again after a selection re-renders the widget.

**2. Style doesn't match the surrounding code (hard violation, minor).** `date_picker.ts:79-83`
- **Standard:** `.github/CONTRIBUTING.md`: "**DO** match the existing coding style."
- **Comments:** written `//Get`, with no space, while `bokehjs/src/lib` mostly uses `// `.
- **Naming:** `timeOffsetInMS` is camelCase, while local `const`s in `bokehjs/src/lib` are mostly snake_case (by a rough grep). `adjustPosition` in this same file also uses camelCase, so this point is weak.
- **Typo:** line 81 says "systems's".
- **Fix:** use `// ` comments, rename to `time_offset_ms` and fix the typo.

**3. Possible Duplicated Code (judgement call).** `test_datepicker.py:43`, `:53`, `:78`
- The same construction appears three times: `DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])`
- The sequence that opens the picker and clicks day 16 appears at both `:58-62` and `:86-90`.
- **Fix:** add `make_date_picker()` and `pick_day(driver, day)` helpers.

**4. Outside the standards axis: the fix breaks dates for users west of UTC.** `date_picker.ts:79-83`
- The comment says the result is independent of the user's timezone. It isn't when `value`, `min_date` or `max_date` arrive as UTC-midnight milliseconds, which is how Python dates are sent.
- For 20 Sep 2019 as a number in `America/New_York`, the old code gives 20 Sep and the new code gives **19 Sep**. For the string `"Fri Sep 20 2019"` in `Europe/Berlin`, the old code gives 19 Sep and the new code gives 20 Sep.
- **Possible fix:** use UTC getters for numbers and local getters for `toDateString()` strings.
- **Side note:** `_unlocal_date` now mutates its argument through `date.setTime`. This is harmless with today's callers, which all pass a fresh `Date`.

## Spec

The reported case is fixed: a date picked in the calendar no longer shows as the day before east of UTC. The same change introduces that off-by-one for dates coming from Python in timezones behind UTC.

No unrequested behaviour was found.

**1. Critical: Python-supplied values show one day early west of UTC.** `date_picker.ts:68`, `:78-89`
- **Spec:** "the displayed value corresponds to the selected day - 1 day".
- **Cause:** after the new shift, `_unlocal_date` returns the browser-local calendar date of its input. That is right for the `"Fri Sep 20 2019"` strings `_on_select` writes. It is wrong for Python dates, which `convert_datetime_type` (`bokeh/util/serialization.py`) sends as milliseconds at **UTC** midnight.
- **Scenario:** `DatePicker(value=date(2019, 9, 20))` in `America/New_York` displays **Sep 19**; `main` displays Sep 20.
- **Also affected:** Python or server-callback updates, reloaded sessions, ISO `"2019-09-20"` strings set from CustomJS, and a `None` value (1969-12-31 instead of 1970-01-01).
- **Extent:** in the reviewer's simulation, every day tested was wrong in `America/New_York`, and 161 of 418 IANA zones had at least one wrong day.
- **Fix:** read numbers and date-only ISO strings with UTC getters, and other strings with local getters. No time shifting is needed. Callers on lines 68, 70 and 71 would pass the raw value instead of `new Date(...)`:
  ```ts
  _unlocal_date(value: any): Date {
    const d = new Date(value)
    const utc = typeof value == "number" || /^\d{4}-\d{2}-\d{2}$/.test(value)
    return utc ? new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate())
               : new Date(d.getFullYear(), d.getMonth(), d.getDate())
  }
  ```
  A plain-JavaScript copy of this conversion returned Sep 20 for a numeric date, a 23:00 timestamp, an ISO string and a `toDateString()` string in six zones from UTC-11 to UTC+14. It has not been built or run in the widget.

**2. High: `min_date` and `max_date` move a day early west of UTC.** `date_picker.ts:70-71`
- **Spec:** "the underlying value responds well but the displayed value corresponds to the selected day - 1 day" (the same wrong-day defect, on the limits).
- **Scenario:** `min_date=date(2019,9,1)`, `max_date=date(2019,9,30)` in `America/Los_Angeles` gives limits of Aug 31 to Sep 29. Sep 30 cannot be picked. Aug 31 can, so Python receives a value below `min_date`.
- **Fix:** same as finding 1.

**3. Medium: `datetime` values with a time of day can now show one day late east of UTC.** `date_picker.ts:82-83`
- **Spec:** "The displayed value updates correctly only if…" (the display should match the value).
- **Scenario:** `value=datetime(2019,9,20,23,0)` in `Europe/Paris` displays **Sep 21**; `main` displays Sep 20. `max_date=datetime.utcnow()`, as used in the new tests, can likewise allow tomorrow.
- **Why it's reachable:** the Python `Date` property accepts `datetime` objects unchanged, and they are serialized with their time.
- **Fix:** same as finding 1.

**4. Medium: the new tests don't verify the requirement.** `tests/integration/widgets/test_datepicker.py:42-98`
- **Spec:** "the displayed DatePicker value is not updating correctly after changing it manually".
- `test_basic` checks only the label and console errors, never the displayed date. It would pass with finding 1 present.
- `test_js_on_change_executes` does check the input after a selection, but it would fail on `main` only if the browser is east of UTC.
- `test_server_on_change_round_trip` checks only the values Python receives, which were never wrong. It passes with or without the fix.
- **Fix:** assert the input's value on initial render (`'Fri Sep 20 2019'`) and after a Python-side update. Run under both a negative and a positive offset, such as `America/New_York` and `Asia/Kolkata`, and include the `min_date`/`max_date` boundary days.

---

**Summary:** Standards: 3 findings (worst: no effective regression test) plus 1 off-axis note that overlaps Spec finding 1. Spec: 4 findings (worst: Python-supplied dates show one day early west of UTC).
