# Code review: `main...review-head` (bokeh/bokeh#9232)

The change fixes the reported click bug for UTC+ users, but it makes every date sent from Python display one day early for users west of UTC.

The old and new `_unlocal_date` logic was run in Node under several `TZ` values. The Selenium tests, a browser, the BokehJS build and Pikaday itself were not run, so statements about the new tests come from reading them.

## Standards

One hard violation, one minor style breach and four judgement calls.

### Documented standards

**1. `tests/integration/widgets/test_datepicker.py:42-98`: hard violation, no reliable regression test for the bug being fixed**

- **Standard:** `.github/CONTRIBUTING.md`: "**DO** include regression tests when fixing bugs."
- **Hunk:**
  ```python
  assert results['value'] == 'Mon Sep 16 2019'

  el = page.driver.find_element_by_css_selector('.bk-input')
  assert el.get_attribute('value') == 'Mon Sep 16 2019'
  ```
- **The original bug is only caught on some machines.** The bug depends on the timezone, but nothing in the test file, `tests/integration`, `bokeh/_testing`, `scripts/` or `.travis.yml` sets one. After a click on the 16th, a UTC machine shows Sep 16 with both the old and the new code, so the test passes with or without the fix. Only a UTC+ browser shows Sep 15 with the old code.
- **No test checks the initially displayed date.** `test_basic` only checks the label. With the new code, a New York browser shows the initial `datetime(2019, 9, 20)` as Sep 19, and nothing here would fail.
- **Fix:** Assert that the initial `.foo input` value is `'Fri Sep 20 2019'`. Run the display and select checks with the browser timezone pinned to one UTC+ and one UTC- zone. A BokehJS unit test of `_unlocal_date` under different `TZ` values would be cheaper.

**2. `bokehjs/src/lib/models/widgets/date_picker.ts:79-82`: minor breach of a documented standard, style**

- **Standard:** `.github/CONTRIBUTING.md`: "**DO** match the existing coding style." The lint configs cover neither point below.
- **Hunk:**
  ```ts
  //Get the UTC offset (in minutes) of date (will be based on the timezone of the user's system).
  ...
  const timeOffsetInMS = date.getTimezoneOffset() * 60000
  ```
- **Comment spacing:** there is no space after `//`. Comments in `bokehjs/src/lib/models` overwhelmingly have one, as do the others in this file.
- **Naming:** the local is camelCase, while multi-word locals in the same tree are overwhelmingly snake_case (about 420 to 19). This point is weaker, because the Pikaday override at the top of this file also uses camelCase.
- **Fix:** use `// Get ...` and `offset_ms`.

**3. `tests/integration/widgets/test_datepicker.py:92-98`: judgement call, console-error check omitted without a note**

- **Standard:** the same "match the existing coding style" rule.
- **Hunk:** the test ends at `assert d1.timetuple()[:3] == (2019, 9, 16)`.
- **Why it matters:** there are 27 other `bokeh_server_page` tests in this directory and 25 copies of the note `# XXX (bev) disabled until https://github.com/bokeh/bokeh/issues/7970 is resolved` beside a disabled console-error assertion. Without the note, this test will be missed when #7970 is resolved.
- **Fix:** add the same commented-out assertion and note.

### Baseline smells (all judgement calls)

**4. `bokehjs/src/lib/models/widgets/date_picker.ts:78-88`: judgement call, possible Primitive Obsession**

- **Hunk:**
  ```ts
  date.setTime(date.getTime() - timeOffsetInMS)

  const datestr = date.toISOString().substr(0, 10)
  const tup = datestr.split('-')
  return new Date(Number(tup[0]), Number(tup[1])-1, Number(tup[2]))
  ```
- **Why it matters:** `value` stands for a calendar date but arrives in two forms: UTC milliseconds from Python, or a local `toDateString()` string from `_on_select`. The new code applies one local-time conversion to both. The `p.Any` typing predates this diff.
- **The added code is also roundabout.** It gives the same result as `new Date(date.getFullYear(), date.getMonth(), date.getDate())`. It also mutates its argument, which is harmless today because every caller passes a fresh `Date`.
- **Fix:** parse the raw value in one helper. Use UTC parts for numbers and local parts for `toDateString()` strings. ISO date strings such as `"2019-09-20"` parse as UTC, so they need the UTC branch.

**5. `bokehjs/src/lib/models/widgets/date_picker.ts:78-81`: judgement call, possible Mysterious Name with a misleading comment**

- **Hunk:** `_unlocal_date` and `//This way it can be used to recreate the user specified date, agnostic to their local systems's timezone.`
- **Why it matters:** the function now returns the *local* calendar date, the opposite of its name. The "agnostic" claim is false for numeric values in UTC- zones. The diff also deleted the comment explaining why the function exists (dates arrive as UTC timestamps, Pikaday uses local time). "systems's" is a typo.
- **Fix:** rename it to match the corrected behaviour, and restore the explanation of why it is needed.

**6. `tests/integration/widgets/test_datepicker.py:43, 53, 78`: judgement call, possible Duplicated Code**

- **Hunk (repeated three times):** `DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])`
- **Why it matters:** the "click the input, then click day 16" steps are also repeated, at lines 58-62 and 86-90. Any change to the setup needs three edits. `max_date=datetime.utcnow()` also makes the setup depend on the clock, though no test uses it.
- **Fix:** add small module-level helpers and use a fixed `max_date`.

## Spec

Spec source: issue bokeh/bokeh#9129. The reported click scenario is fixed for UTC+ users, and what reaches Python on selection is unchanged. No scope creep was found.

**1. `bokehjs/src/lib/models/widgets/date_picker.ts:78-88` (called at 68, 70, 71): (c) implementation looks wrong, high severity, regression for users west of UTC**

- **Spec:** "the displayed value corresponds to the selected day - 1 day", and the example `DatePicker(value=datetime.date.today())`.
- **What the code does:** `_unlocal_date` receives two different encodings and now treats both as local time.
  - Dates from Python arrive as a number, UTC-midnight milliseconds (`bokeh/util/serialization.py:183-184`).
  - Dates picked in the browser are `toDateString()` strings, which parse as local midnight (line 95).
  - The old code was right for the number and wrong for the string in UTC+. The new code is right for the string and wrong for the number in UTC-.
- **Evidence:**

  | TZ | Input | Before | After |
  |---|---|---|---|
  | Europe/Berlin | picked `'Tue Jul 30 2019'` | Jul 29 (the issue) | Jul 30 |
  | America/New_York | `date(2019,7,30)` as ms | Jul 30 | **Jul 29** |
  | America/Los_Angeles | `date(2019,7,30)` as ms | Jul 30 | **Jul 29** |
  | America/New_York | ISO `'2019-07-30'` set from JS | Jul 30 | **Jul 29** |

- **Why it matters:**
  - In the Americas, the issue's own example shows yesterday on page load, before any click. The Python `value` is still correct, so display and model disagree, which is the reported symptom.
  - The same happens whenever Python sets `value`.
  - `min_date` and `max_date` also shift back a day. The day before the minimum becomes selectable and the real maximum day does not.
- **Fix:** pass the raw model value rather than `new Date(...)`, and branch on the encoding:
  ```ts
  const d = new Date(v)
  return typeof v == "number"
    ? new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate())
    : new Date(d.getFullYear(), d.getMonth(), d.getDate())
  ```
  ISO `YYYY-MM-DD` strings set from JS parse as UTC, so they need the UTC branch too. Restore a comment saying that Python values are UTC timestamps.

**2. `tests/integration/widgets/test_datepicker.py:40-98`: (a) partial, medium severity, tests do not establish that the issue is fixed**

- **Spec:** "if you click on 30th July 2019, the displayed value is 29th July 2019"; the PR title says "for users in UTC+ timezones".
- **What the tests do:** no test controls or states a timezone.
  - The display assertion at line 68 is the right check, but it only catches the original bug on a UTC+ machine. In UTC or UTC-, the old code also gives `Mon Sep 16 2019`, so the test passes without the fix.
  - No test checks the displayed value before a click. In New York the initial `2019-09-20` renders as `Thu Sep 19 2019`, and nothing here would fail.
- **Why it matters:** on a UTC machine the suite neither proves #9129 is fixed nor catches Spec finding 1.
- **Fix:** assert that the initial `.bk-input` value is `Fri Sep 20 2019`. Run the display checks with the browser in one UTC+ and one UTC- zone, or unit-test `_unlocal_date` in BokehJS under several `TZ` values.

**3. `bokehjs/src/lib/models/widgets/date_picker.ts:82-83`: (c) implementation looks wrong, low severity, datetimes can display the next day in UTC+**

- **Spec:** "the underlying value responds well but the displayed value corresponds to the selected day - 1 day". The displayed value should match the underlying value.
- **What the code does:** a `datetime` with a time of day can now show the *next* day in UTC+. In Asia/Tokyo, `datetime(2019,7,30,18,0)` gave Jul 30 before and gives **Jul 31** now.
- **Why it matters:** `Date` is documented as "but not DateTime", but its validator accepts `datetime`. The new tests themselves pass `max_date=datetime.utcnow()`, so a Tokyo browser would allow one day too many when the UTC time is 15:00 or later.
- **Fix:** covered by the fix for Spec finding 1.

## Summary

Standards: 6 findings, the worst being the lack of a regression test that reliably catches the timezone bug. Spec: 3 findings, the worst being that Python-supplied dates now display one day early for users west of UTC.
