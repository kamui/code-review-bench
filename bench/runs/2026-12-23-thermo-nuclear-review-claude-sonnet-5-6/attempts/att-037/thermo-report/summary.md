# Thermo-nuclear review: `ccb4bcb4c..36549bca3` (DatePicker time zone fix)

One actionable finding. The change fixes the reported problem for dates picked in the browser, but it breaks dates supplied from Python for users west of UTC. I would not merge it as it stands.

## [P1] Python-supplied dates now display one day early for users in negative UTC offsets

**File:** `bokehjs/src/lib/models/widgets/date_picker.ts`, lines 78-87 (the new shift is on lines 82-83)

`_unlocal_date` receives two different encodings of a date, and the new offset shift is correct for only one of them.

- **Strings picked in the browser.** `_on_select` stores `date.toDateString()`, such as `"Mon Sep 16 2019"`. `new Date(...)` parses this as local midnight, so shifting by the offset before `toISOString()` is correct. This is the bug in #9129, and it is fixed.
- **Numbers sent from Python.** `value`, `min_date` and `max_date` are `Date` properties. The JSON encoder turns a `date` into milliseconds at UTC midnight (`convert_datetime_type` in `bokeh/util/serialization.py`). The old code read the right calendar day from this with `toISOString()`. The new code first subtracts `getTimezoneOffset()`, which is positive west of UTC, so the instant moves into the previous UTC day.

I ran the old and new function bodies under node with `TZ` set. For `date(2019, 9, 20)` in `America/Los_Angeles` or `America/New_York`, the old code gives Sep 20 and the new code gives Sep 19. In a sweep of every day of 2019, the numeric path was wrong on all 365 days in Honolulu, Los Angeles, São Paulo, Santiago and Havana, and on 155 days in the Azores. UTC, London, Paris, Beirut, Kolkata and Auckland had no errors for date-only values.

What breaks for those users:

- On first load, and after any server-side assignment to `date_picker.value`, the picker shows the day before the model value. Python still holds the 20th while the user sees the 19th.
- `min_date=date(2019, 9, 1)` lets the user pick Aug 31, which is outside the allowed range.
- `max_date=date(2019, 9, 30)` stops at Sep 29, so the last allowed day cannot be picked.

The same shift also affects users east of UTC when Python passes a `datetime` with a time of day, which the property accepts. In `Australia/Sydney`, `datetime(2019, 9, 20, 20, 0)` showed Sep 20 before and shows Sep 21 now. A `max_date=datetime.utcnow()`, as used in the new tests, can therefore allow tomorrow.

**Suggested direction:** convert according to the encoding. Read numeric timestamps with the UTC getters (`getUTCFullYear`, `getUTCMonth`, `getUTCDate`), and read `toDateString()` strings with the local ones, which `new Date(str)` already does. A sketch of this gave the right day for both encodings, date-only, in all twelve zones I swept. It does not cover ISO strings set from CustomJS, which parse as UTC and would need the UTC getters too.

**Why the new tests do not catch it:** `tests/integration/widgets/test_datepicker.py` (lines 52-98) only checks the value after a click, which takes the string path. Its `d0` assertion reads the value Python already holds, not what the browser displays. Nothing checks the initially displayed date or the min/max limits. On a UTC test runner the old and new conversions also give identical results, so the test needs a non-UTC browser time zone and an assertion on the input's value before any click.

## Other areas checked

I found no security issues, developer setup changes or feature-gate concerns in this diff. `git diff --check` is clean. The in-place `setTime` mutation is harmless today because every caller passes a freshly constructed `Date`.

## Verification limits

I did not run the project build, the Selenium tests or a browser. The behaviour above comes from reading the code and running copies of the conversion logic in node. I did not execute the Python serialization; I traced it in the source.
